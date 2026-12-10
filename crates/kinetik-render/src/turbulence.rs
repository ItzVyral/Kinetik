//! `feTurbulence` de SVG : algorithme de référence de la spécification Filter Effects
//! (générateur pseudo-aléatoire de Park–Miller, gradients de Perlin, raccord des tuiles), au
//! service du grain de la référence (`fractalNoise`, fréquence 0,9, 2 octaves, tuile 240 px).
//!
//! Le bruit est produit en RVB linéaire (défaut de `color-interpolation-filters`) puis encodé
//! en sRGB pour Vello ; l'alpha est le bruit du 4ᵉ canal, non converti.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use vello::peniko;

const BSIZE: usize = 0x100;
const BM: i64 = 0xff;
const PERLIN_N: f64 = 4096.0;
const RAND_M: i64 = 2_147_483_647;
const RAND_A: i64 = 16_807;
const RAND_Q: i64 = 127_773;
const RAND_R: i64 = 2_836;

fn setup_seed(mut seed: i64) -> i64 {
    if seed <= 0 {
        seed = -(seed % (RAND_M - 1)) + 1;
    }
    seed.min(RAND_M - 1)
}

fn random(seed: i64) -> i64 {
    let r = RAND_A * (seed % RAND_Q) - RAND_R * (seed / RAND_Q);
    if r <= 0 { r + RAND_M } else { r }
}

struct Lattice {
    selector: [usize; BSIZE + BSIZE + 2],
    gradient: [[[f64; 2]; BSIZE + BSIZE + 2]; 4],
}

impl Lattice {
    fn new(seed: i64) -> Self {
        let mut seed = setup_seed(seed);
        let mut selector = [0usize; BSIZE + BSIZE + 2];
        let mut gradient = [[[0.0f64; 2]; BSIZE + BSIZE + 2]; 4];
        for g in &mut gradient {
            for (i, sel) in selector.iter_mut().enumerate().take(BSIZE) {
                *sel = i;
                for v in &mut g[i] {
                    seed = random(seed);
                    *v = ((seed % (2 * BSIZE as i64)) - BSIZE as i64) as f64 / BSIZE as f64;
                }
                let s = (g[i][0] * g[i][0] + g[i][1] * g[i][1]).sqrt();
                // Gradient nul (rarissime) : la spécification divise quand même ; on l'évite.
                if s > 0.0 {
                    g[i][0] /= s;
                    g[i][1] /= s;
                }
            }
        }
        for i in (1..BSIZE).rev() {
            seed = random(seed);
            let j = (seed % BSIZE as i64) as usize;
            selector.swap(i, j);
        }
        for i in 0..BSIZE + 2 {
            selector[BSIZE + i] = selector[i];
            for g in &mut gradient {
                g[BSIZE + i] = g[i];
            }
        }
        Self { selector, gradient }
    }

    fn noise2(&self, channel: usize, vec: [f64; 2], stitch: Option<&Stitch>) -> f64 {
        let s_curve = |t: f64| t * t * (3.0 - 2.0 * t);
        let lerp = |t: f64, a: f64, b: f64| a + t * (b - a);
        let t = vec[0] + PERLIN_N;
        // Indices masqués après l'ajustement de raccord, comme dans la spécification.
        let mut bx0 = t as i64;
        let mut bx1 = bx0 + 1;
        let rx0 = t - (t as i64) as f64;
        let rx1 = rx0 - 1.0;
        let t = vec[1] + PERLIN_N;
        let mut by0 = t as i64;
        let mut by1 = by0 + 1;
        let ry0 = t - (t as i64) as f64;
        let ry1 = ry0 - 1.0;
        if let Some(s) = stitch {
            if bx0 >= s.wrap_x {
                bx0 -= s.width;
            }
            if bx1 >= s.wrap_x {
                bx1 -= s.width;
            }
            if by0 >= s.wrap_y {
                by0 -= s.height;
            }
            if by1 >= s.wrap_y {
                by1 -= s.height;
            }
        }
        let (bx0, bx1, by0, by1) = (
            (bx0 & BM) as usize,
            (bx1 & BM) as usize,
            (by0 & BM) as usize,
            (by1 & BM) as usize,
        );
        let i = self.selector[bx0];
        let j = self.selector[bx1];
        let b00 = self.selector[i + by0];
        let b10 = self.selector[j + by0];
        let b01 = self.selector[i + by1];
        let b11 = self.selector[j + by1];
        let sx = s_curve(rx0);
        let sy = s_curve(ry0);
        let g = &self.gradient[channel];
        let u = rx0 * g[b00][0] + ry0 * g[b00][1];
        let v = rx1 * g[b10][0] + ry0 * g[b10][1];
        let a = lerp(sx, u, v);
        let u = rx0 * g[b01][0] + ry1 * g[b01][1];
        let v = rx1 * g[b11][0] + ry1 * g[b11][1];
        let b = lerp(sx, u, v);
        lerp(sy, a, b)
    }
}

#[derive(Clone, Copy)]
struct Stitch {
    width: i64,
    height: i64,
    wrap_x: i64,
    wrap_y: i64,
}

/// Paramètres d'une tuile de bruit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub base_frequency: (f64, f64),
    pub octaves: u32,
    pub seed: i64,
    pub fractal: bool,
    /// Taille de l'image ; raccordée (`stitchTiles="stitch"`) si `stitch`.
    pub size: (u32, u32),
    pub stitch: bool,
}

/// Valeur de turbulence du canal `channel` au point `p` (spécification, `turbulence()`).
fn turbulence(lattice: &Lattice, channel: usize, p: [f64; 2], params: &Params) -> f64 {
    let (mut fx, mut fy) = params.base_frequency;
    let mut stitch = None;
    if params.stitch {
        let (tw, th) = (f64::from(params.size.0), f64::from(params.size.1));
        let adjust = |f: f64, size: f64| {
            if f == 0.0 {
                return f;
            }
            let lo = (size * f).floor() / size;
            let hi = (size * f).ceil() / size;
            if f / lo < hi / f { lo } else { hi }
        };
        fx = adjust(fx, tw);
        fy = adjust(fy, th);
        let width = (tw * fx + 0.5) as i64;
        let height = (th * fy + 0.5) as i64;
        stitch = Some(Stitch {
            width,
            height,
            wrap_x: (PERLIN_N as i64) + width,
            wrap_y: (PERLIN_N as i64) + height,
        });
    }
    let mut sum = 0.0;
    let mut vec = [p[0] * fx, p[1] * fy];
    let mut ratio = 1.0;
    for _ in 0..params.octaves {
        let n = lattice.noise2(channel, vec, stitch.as_ref());
        sum += if params.fractal { n } else { n.abs() } / ratio;
        vec = [vec[0] * 2.0, vec[1] * 2.0];
        ratio *= 2.0;
        if let Some(s) = &mut stitch {
            s.width *= 2;
            s.wrap_x = 2 * s.wrap_x - PERLIN_N as i64;
            s.height *= 2;
            s.wrap_y = 2 * s.wrap_y - PERLIN_N as i64;
        }
    }
    sum
}

/// Pixels RGBA8 non prémultipliés (couleur sRGB, alpha linéaire) de la tuile.
pub fn pixels(params: &Params) -> Vec<u8> {
    let lattice = Lattice::new(params.seed);
    let (w, h) = params.size;
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let p = [f64::from(x), f64::from(y)];
            for channel in 0..4 {
                let t = turbulence(&lattice, channel, p, params);
                let v = if params.fractal {
                    (t * 255.0 + 255.0) / 2.0
                } else {
                    t * 255.0
                };
                let v = (v / 255.0).clamp(0.0, 1.0);
                let v = if channel < 3 {
                    f64::from(kinetik_core::color::linear_to_srgb(v as f32))
                } else {
                    v
                };
                out.push((v * 255.0).round() as u8);
            }
        }
    }
    out
}

/// Tuile en image Vello, calculée une fois par jeu de paramètres.
pub fn image(params: &Params) -> peniko::ImageData {
    type Cache = Mutex<HashMap<String, peniko::ImageData>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key = format!("{params:?}");
    let cache = CACHE.get_or_init(Mutex::default);
    if let Ok(c) = cache.lock()
        && let Some(img) = c.get(&key)
    {
        return img.clone();
    }
    let img = peniko::ImageData {
        data: peniko::Blob::new(Arc::new(pixels(params))),
        format: peniko::ImageFormat::Rgba8,
        alpha_type: peniko::ImageAlphaType::Alpha,
        width: params.size.0,
        height: params.size.1,
    };
    if let Ok(mut c) = cache.lock() {
        c.insert(key, img.clone());
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn park_miller_sequence() {
        // Suite minimale standard de Park et Miller (graine 1).
        assert_eq!(random(1), 16_807);
        assert_eq!(random(16_807), 282_475_249);
        assert_eq!(setup_seed(0), 1);
        assert_eq!(setup_seed(-5), 6);
    }

    #[test]
    fn gradients_are_unit_and_selector_is_a_permutation() {
        let l = Lattice::new(0);
        let mut seen = [false; BSIZE];
        for &s in &l.selector[..BSIZE] {
            seen[s] = true;
        }
        assert!(seen.iter().all(|&b| b));
        for g in &l.gradient {
            for v in &g[..BSIZE] {
                assert!(((v[0] * v[0] + v[1] * v[1]).sqrt() - 1.0).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn stitched_tile_wraps_around() {
        let p = Params {
            base_frequency: (0.9, 0.9),
            octaves: 2,
            seed: 0,
            fractal: true,
            size: (24, 24),
            stitch: true,
        };
        let l = Lattice::new(0);
        // Raccord : la valeur au bord droit prolonge celle du bord gauche.
        for y in 0..24 {
            let y = f64::from(y);
            let a = turbulence(&l, 0, [0.0, y], &p);
            let b = turbulence(&l, 0, [24.0, y], &p);
            assert!((a - b).abs() < 1e-9, "{a} {b}");
        }
        let px = pixels(&p);
        assert_eq!(px.len(), 24 * 24 * 4);
        // fractalNoise : centré sur le gris moyen.
        let mean = px.iter().step_by(4).map(|&v| f64::from(v)).sum::<f64>() / (24.0 * 24.0);
        assert!((100.0..220.0).contains(&mean), "{mean}");
    }
}
