//! Fusion d'images d'un métrage ralenti (`docs/after-effects/06-motion-blur-rendu.md` §5) :
//! mélange (Frame Mix) et interpolation par flux optique (Pixel Motion).
//!
//! Le flux est estimé sur des images réduites en niveaux de gris (≈ 960 px de large) par
//! appariement de blocs hiérarchique : pyramide d'images, recherche autour de l'estimation du
//! niveau plus grossier, raffinement sous-pixel parabolique, filtre médian. La synthèse à
//! l'instant `α` projette les deux flux vers cet instant (Baker et al.), puis échantillonne
//! les deux images le long du trajet obtenu ; chaque image n'est retenue que si son pixel suit
//! ce trajet, ce qui écarte les zones découvertes ou masquées. Les fondus se font en lumière
//! linéaire. Tout est une fonction pure des deux images.

use std::sync::{Arc, OnceLock};
use vello::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

/// Largeur visée des images de calcul du flux.
const GRAY_W: f32 = 960.0;
/// Rayon de recherche par niveau de pyramide (px du niveau), et au niveau le plus grossier.
const SEARCH: i32 = 3;
const COARSE_SEARCH: i32 = 8;
/// Côté des blocs comparés et pas de la grille des blocs.
const BLOCK: isize = 8;
const STRIDE: usize = 4;
/// Pénalité d'écart à l'estimation du niveau grossier (par px) : les aplats, fréquents dans
/// l'anime, gardent le mouvement de leur voisinage.
const LAMBDA: f32 = 4.0;
/// Écart de trajectoire toléré (px des images de calcul).
const SIGMA: f32 = 3.0;
/// Deux images sont le même dessin sous cet écart absolu moyen (niveaux 0–255).
pub const SAME_DRAWING: f32 = 1.0;

/// Image en niveaux de gris (0–255), réduite pour le calcul du flux.
#[derive(Debug, Clone)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
}

impl Gray {
    /// Réduction d'une image RGBA (moyenne par blocs entiers, ≈ [`GRAY_W`] px de large).
    pub fn from_image(img: &ImageData) -> Self {
        let (w, h) = (img.width as usize, img.height as usize);
        let k = ((w as f32 / GRAY_W).round() as usize).max(1);
        Self::from_rgba(img.data.data(), w, h, k)
    }

    /// Réduction d'une image RGBA `w`×`h` par blocs de `k`×`k` px.
    pub fn from_rgba(data: &[u8], w: usize, h: usize, k: usize) -> Self {
        let (gw, gh) = ((w / k).max(1), (h / k).max(1));
        let mut px = vec![0.0; gw * gh];
        for y in 0..gh {
            for x in 0..gw {
                let (mut s, mut n) = (0.0, 0.0);
                for sy in (y * k..(y + 1) * k).take_while(|&sy| sy < h) {
                    for sx in (x * k..(x + 1) * k).take_while(|&sx| sx < w) {
                        let i = (sy * w + sx) * 4;
                        if let Some(p) = data.get(i..i + 3) {
                            s += 0.299 * f32::from(p[0])
                                + 0.587 * f32::from(p[1])
                                + 0.114 * f32::from(p[2]);
                            n += 1.0;
                        }
                    }
                }
                px[y * gw + x] = if n > 0.0 { s / n } else { 0.0 };
            }
        }
        Self { w: gw, h: gh, px }
    }

    fn get(&self, x: isize, y: isize) -> f32 {
        let x = x.clamp(0, self.w as isize - 1) as usize;
        let y = y.clamp(0, self.h as isize - 1) as usize;
        self.px[y * self.w + x]
    }

    /// Moitié de la taille (moyenne 2×2).
    fn half(&self) -> Self {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let mut px = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                let (x2, y2) = (2 * x as isize, 2 * y as isize);
                px[y * w + x] = 0.25
                    * (self.get(x2, y2)
                        + self.get(x2 + 1, y2)
                        + self.get(x2, y2 + 1)
                        + self.get(x2 + 1, y2 + 1));
            }
        }
        Self { w, h, px }
    }
}

/// Écart absolu moyen de deux images de même taille (infini sinon).
pub fn mean_abs_diff(a: &Gray, b: &Gray) -> f32 {
    if a.w != b.w || a.h != b.h || a.px.is_empty() {
        return f32::INFINITY;
    }
    a.px.iter()
        .zip(&b.px)
        .map(|(x, y)| (x - y).abs())
        .sum::<f32>()
        / a.px.len() as f32
}

/// Même dessin (image tenue de l'anime).
pub fn same_drawing(a: &Gray, b: &Gray) -> bool {
    mean_abs_diff(a, b) < SAME_DRAWING
}

/// Champ de déplacement dense : `a(x) ≈ b(x + F(x))`, en px de l'image de calcul.
#[derive(Debug, Clone)]
pub struct Flow {
    pub w: usize,
    pub h: usize,
    pub u: Vec<f32>,
    pub v: Vec<f32>,
}

impl Flow {
    fn zero(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            u: vec![0.0; w * h],
            v: vec![0.0; w * h],
        }
    }

    /// Déplacement interpolé (bilinéaire) en `(x, y)`, bords prolongés.
    pub fn sample(&self, x: f32, y: f32) -> (f32, f32) {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let lerp = |f: &[f32]| {
            let a = f[y0 * self.w + x0] * (1.0 - fx) + f[y0 * self.w + x1] * fx;
            let b = f[y1 * self.w + x0] * (1.0 - fx) + f[y1 * self.w + x1] * fx;
            a * (1.0 - fy) + b * fy
        };
        (lerp(&self.u), lerp(&self.v))
    }

    /// Même champ à une autre taille (déplacements remis à l'échelle).
    fn resize(&self, w: usize, h: usize) -> Self {
        let (kx, ky) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        let mut out = Self::zero(w, h);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = self.sample((x as f32 + 0.5) * kx - 0.5, (y as f32 + 0.5) * ky - 0.5);
                out.u[y * w + x] = u / kx;
                out.v[y * w + x] = v / ky;
            }
        }
        out
    }
}

/// Flux optique de `a` vers `b` (mêmes tailles).
pub fn flow(a: &Gray, b: &Gray) -> Flow {
    let mut pa = vec![a.clone()];
    let mut pb = vec![b.clone()];
    while pa.len() < 6 {
        let (Some(la), Some(lb)) = (pa.last(), pb.last()) else {
            break;
        };
        if la.w < 32 || la.h < 32 {
            break;
        }
        let (ha, hb) = (la.half(), lb.half());
        pa.push(ha);
        pb.push(hb);
    }
    let coarsest = &pa[pa.len() - 1];
    let mut f = Flow::zero(coarsest.w, coarsest.h);
    for (level, (ga, gb)) in pa.iter().zip(&pb).enumerate().rev() {
        if f.w != ga.w || f.h != ga.h {
            f = f.resize(ga.w, ga.h);
        }
        // Niveau le plus grossier : recherche large (grands mouvements de l'anime).
        let search = if level + 1 == pa.len() {
            COARSE_SEARCH
        } else {
            SEARCH
        };
        f = refine(ga, gb, &f, search);
    }
    f
}

/// Un niveau de la pyramide : appariement des blocs autour de l'estimation `init`.
fn refine(a: &Gray, b: &Gray, init: &Flow, search: i32) -> Flow {
    let nx = a.w.div_ceil(STRIDE);
    let ny = a.h.div_ceil(STRIDE);
    let mut nu = vec![0.0f32; nx * ny];
    let mut nv = vec![0.0f32; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            let cx = ((i * STRIDE + STRIDE / 2).min(a.w - 1)) as isize;
            let cy = ((j * STRIDE + STRIDE / 2).min(a.h - 1)) as isize;
            let (gu, gv) = init.sample(cx as f32, cy as f32);
            let sad = |ox: i32, oy: i32| {
                let mut s = 0.0;
                for py in -BLOCK / 2..BLOCK / 2 {
                    for px in -BLOCK / 2..BLOCK / 2 {
                        let (x, y) = (cx + px, cy + py);
                        s += (a.get(x, y) - b.get(x + ox as isize, y + oy as isize)).abs();
                    }
                }
                s
            };
            let cost = |o: (i32, i32)| {
                sad(o.0, o.1) + LAMBDA * ((o.0 as f32 - gu).abs() + (o.1 as f32 - gv).abs())
            };
            let guess = (gu.round() as i32, gv.round() as i32);
            let (mut best, mut bc) = (guess, cost(guess));
            let c0 = cost((0, 0));
            if c0 < bc {
                (best, bc) = ((0, 0), c0);
            }
            let center = best;
            for oy in -search..=search {
                for ox in -search..=search {
                    let o = (center.0 + ox, center.1 + oy);
                    let c = cost(o);
                    if c < bc {
                        (best, bc) = (o, c);
                    }
                }
            }
            // Sous-pixel : sommet de la parabole des coûts voisins.
            let sub = |m: f32, c: f32, p: f32| {
                let d = m - 2.0 * c + p;
                if d > 1e-3 {
                    (0.5 * (m - p) / d).clamp(-0.5, 0.5)
                } else {
                    0.0
                }
            };
            let dx = sub(cost((best.0 - 1, best.1)), bc, cost((best.0 + 1, best.1)));
            let dy = sub(cost((best.0, best.1 - 1)), bc, cost((best.0, best.1 + 1)));
            nu[j * nx + i] = best.0 as f32 + dx;
            nv[j * nx + i] = best.1 as f32 + dy;
        }
    }
    let nu = median3(&nu, nx, ny);
    let nv = median3(&nv, nx, ny);
    // Champ dense : interpolation bilinéaire de la grille des blocs.
    let grid = Flow {
        w: nx,
        h: ny,
        u: nu,
        v: nv,
    };
    let mut out = Flow::zero(a.w, a.h);
    let half = (STRIDE / 2) as f32;
    for y in 0..a.h {
        for x in 0..a.w {
            let (u, v) = grid.sample(
                (x as f32 - half) / STRIDE as f32,
                (y as f32 - half) / STRIDE as f32,
            );
            out.u[y * a.w + x] = u;
            out.v[y * a.w + x] = v;
        }
    }
    out
}

/// Filtre médian 3×3 d'une grille.
fn median3(f: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0; f.len()];
    for y in 0..h {
        for x in 0..w {
            let mut n = [0.0f32; 9];
            let mut k = 0;
            for dy in -1..=1isize {
                for dx in -1..=1isize {
                    let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                    n[k] = f[yy * w + xx];
                    k += 1;
                }
            }
            n.sort_by(f32::total_cmp);
            out[y * w + x] = n[4];
        }
    }
    out
}

/// sRGB 8 bits → lumière linéaire.
fn decode_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    })
}

const ENCODE_N: usize = 16384;

/// Lumière linéaire → sRGB 8 bits (table assez fine pour un aller-retour exact).
fn encode_lut() -> &'static [u8] {
    static LUT: OnceLock<Vec<u8>> = OnceLock::new();
    LUT.get_or_init(|| {
        (0..ENCODE_N)
            .map(|i| {
                let l = i as f32 / (ENCODE_N - 1) as f32;
                let c = if l <= 0.003_130_8 {
                    l * 12.92
                } else {
                    1.055 * l.powf(1.0 / 2.4) - 0.055
                };
                (c * 255.0).round().clamp(0.0, 255.0) as u8
            })
            .collect()
    })
}

fn encode(l: f32) -> u8 {
    encode_lut()[(l.clamp(0.0, 1.0) * (ENCODE_N - 1) as f32).round() as usize]
}

/// Image RGBA 8 bits lue en lumière linéaire (alpha linéaire tel quel).
struct Linear<'a> {
    data: &'a [u8],
    w: usize,
    h: usize,
}

impl Linear<'_> {
    fn texel(&self, x: usize, y: usize) -> [f32; 4] {
        let lut = decode_lut();
        let i = (y * self.w + x) * 4;
        let p = &self.data[i..i + 4];
        [
            lut[p[0] as usize],
            lut[p[1] as usize],
            lut[p[2] as usize],
            f32::from(p[3]) / 255.0,
        ]
    }

    /// Échantillon bilinéaire, bords prolongés.
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (a, b, c, d) = (
            self.texel(x0, y0),
            self.texel(x1, y0),
            self.texel(x0, y1),
            self.texel(x1, y1),
        );
        std::array::from_fn(|k| {
            (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy
        })
    }
}

fn same_size(a: &ImageData, b: &ImageData) -> bool {
    let n = a.width as usize * a.height as usize * 4;
    a.width == b.width && a.height == b.height && a.data.len() >= n && b.data.len() >= n
}

/// Calcule chaque ligne de l'image de sortie en parallèle.
fn par_rows(w: usize, h: usize, f: impl Fn(usize, &mut [u8]) + Sync) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(1, 8);
    let rows_per = h.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (c, chunk) in out.chunks_mut(rows_per * w * 4).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (r, row) in chunk.chunks_mut(w * 4).enumerate() {
                    f(c * rows_per + r, row);
                }
            });
        }
    });
    out
}

fn image(w: u32, h: u32, data: Vec<u8>) -> ImageData {
    ImageData {
        data: Blob::new(Arc::new(data)),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
        width: w,
        height: h,
    }
}

fn write(row: &mut [u8], x: usize, c: [f32; 4]) {
    row[x * 4] = encode(c[0]);
    row[x * 4 + 1] = encode(c[1]);
    row[x * 4 + 2] = encode(c[2]);
    row[x * 4 + 3] = (c[3] * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Frame Mix : `(1 − α)·a + α·b` en lumière linéaire. `None` si les tailles diffèrent.
pub fn mix(a: &ImageData, b: &ImageData, alpha: f32) -> Option<ImageData> {
    if !same_size(a, b) {
        return None;
    }
    let (w, h) = (a.width as usize, a.height as usize);
    let la = Linear {
        data: a.data.data(),
        w,
        h,
    };
    let lb = Linear {
        data: b.data.data(),
        w,
        h,
    };
    let data = par_rows(w, h, |y, row| {
        for x in 0..w {
            let (p, q) = (la.texel(x, y), lb.texel(x, y));
            write(
                row,
                x,
                std::array::from_fn(|k| p[k] + (q[k] - p[k]) * alpha),
            );
        }
    });
    Some(image(a.width, a.height, data))
}

/// Flux à l'instant `t` (px des images de calcul, sens `a` → `b`) : chaque pixel de `a` est
/// projeté en `p + t·F_ab(p)`, chaque pixel de `b` en `p + (1 − t)·F_ba(p)` ; quand plusieurs
/// tombent au même endroit, celui dont l'appariement est le plus fidèle gagne (il est devant).
/// Les trous sont comblés par leurs voisins (Baker et al., « A Database and Evaluation
/// Methodology for Optical Flow », §3.2).
pub fn flow_at(ga: &Gray, gb: &Gray, fab: &Flow, fba: &Flow, t: f32) -> Flow {
    let (w, h) = (fab.w, fab.h);
    let mut out = Flow::zero(w, h);
    let mut best = vec![f32::INFINITY; w * h];
    let mut splat = |x: f32, y: f32, u: f32, v: f32, err: f32| {
        for yy in [y.floor(), y.ceil()] {
            for xx in [x.floor(), x.ceil()] {
                if xx < 0.0 || yy < 0.0 || xx >= w as f32 || yy >= h as f32 {
                    continue;
                }
                let i = yy as usize * w + xx as usize;
                if err < best[i] {
                    best[i] = err;
                    out.u[i] = u;
                    out.v[i] = v;
                }
            }
        }
    };
    let bilinear = |g: &Gray, x: f32, y: f32| {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        (g.get(x0, y0) * (1.0 - fx) + g.get(x0 + 1, y0) * fx) * (1.0 - fy)
            + (g.get(x0, y0 + 1) * (1.0 - fx) + g.get(x0 + 1, y0 + 1) * fx) * fy
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (px, py) = (x as f32, y as f32);
            let (u, v) = (fab.u[i], fab.v[i]);
            let err = (ga.px[i] - bilinear(gb, px + u, py + v)).abs();
            splat(px + t * u, py + t * v, u, v, err);
            let (u, v) = (fba.u[i], fba.v[i]);
            let err = (gb.px[i] - bilinear(ga, px + u, py + v)).abs();
            splat(px + (1.0 - t) * u, py + (1.0 - t) * v, -u, -v, err);
        }
    }
    // Trous : moyenne des voisins remplis, de proche en proche.
    for _ in 0..w.max(h) {
        let holes: Vec<usize> = (0..w * h).filter(|&i| best[i].is_infinite()).collect();
        if holes.is_empty() {
            break;
        }
        let mut filled = Vec::new();
        for &i in &holes {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let (mut su, mut sv, mut n) = (0.0, 0.0, 0.0);
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let (xx, yy) = (x + dx, y + dy);
                if xx < 0 || yy < 0 || xx >= w as isize || yy >= h as isize {
                    continue;
                }
                let j = yy as usize * w + xx as usize;
                if best[j].is_finite() {
                    su += out.u[j];
                    sv += out.v[j];
                    n += 1.0;
                }
            }
            if n > 0.0 {
                filled.push((i, su / n, sv / n));
            }
        }
        if filled.is_empty() {
            break;
        }
        for (i, u, v) in filled {
            out.u[i] = u;
            out.v[i] = v;
            best[i] = 0.0;
        }
    }
    // Les pixels isolés mal projetés (franges des mèches fines) suivent leurs voisins.
    out.u = median3(&out.u, w, h);
    out.v = median3(&out.v, w, h);
    out
}

/// Pixel Motion : image à l'instant `α` entre `a` (0) et `b` (1), d'après leurs images
/// réduites et les flux `fab` (`a` → `b`) et `fba` (`b` → `a`). Chaque image n'est retenue que
/// si son pixel suit bien la trajectoire de l'instant `α` (sinon il est masqué ou découvert).
/// `None` si les tailles diffèrent.
pub fn interpolate(
    a: &ImageData,
    b: &ImageData,
    (ga, gb): (&Gray, &Gray),
    fab: &Flow,
    fba: &Flow,
    alpha: f32,
) -> Option<ImageData> {
    if !same_size(a, b)
        || fab.w != fba.w
        || fab.h != fba.h
        || fab.w == 0
        || (ga.w, ga.h, gb.w, gb.h) != (fab.w, fab.h, fab.w, fab.h)
    {
        return None;
    }
    let (w, h) = (a.width as usize, a.height as usize);
    let la = Linear {
        data: a.data.data(),
        w,
        h,
    };
    let lb = Linear {
        data: b.data.data(),
        w,
        h,
    };
    let t = alpha;
    let ft = flow_at(ga, gb, fab, fba, t);
    // Échelle image → image de calcul du flux.
    let (sx, sy) = (fab.w as f32 / w as f32, fab.h as f32 / h as f32);
    let k2 = 1.0 / (2.0 * SIGMA * SIGMA);
    let data = par_rows(w, h, |y, row| {
        let gy = (y as f32 + 0.5) * sy - 0.5;
        for x in 0..w {
            let gx = (x as f32 + 0.5) * sx - 0.5;
            let (u, v) = ft.sample(gx, gy);
            let (ax, ay) = (gx - t * u, gy - t * v);
            let (bx, by) = (gx + (1.0 - t) * u, gy + (1.0 - t) * v);
            // Le pixel de `a` (de `b`) suit-il ce trajet ?
            let (au, av) = fab.sample(ax, ay);
            let (bu, bv) = fba.sample(bx, by);
            let ea = ((au - u).powi(2) + (av - v).powi(2)) * k2;
            let eb = ((bu + u).powi(2) + (bv + v).powi(2)) * k2;
            let mut wa = (1.0 - t) * (-ea).exp();
            let mut wb = t * (-eb).exp();
            if wa + wb < 1e-4 {
                (wa, wb) = (1.0 - t, t);
            }
            let k = 1.0 / (wa + wb);
            let pa = if wa > 0.0 {
                la.sample((ax + 0.5) / sx - 0.5, (ay + 0.5) / sy - 0.5)
            } else {
                [0.0; 4]
            };
            let pb = if wb > 0.0 {
                lb.sample((bx + 0.5) / sx - 0.5, (by + 0.5) / sy - 0.5)
            } else {
                [0.0; 4]
            };
            write(
                row,
                x,
                std::array::from_fn(|c| (pa[c] * wa + pb[c] * wb) * k),
            );
        }
    });
    Some(image(a.width, a.height, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bruit déterministe non périodique (0..n), par cellules de `cell` px.
    fn noise(i: usize, j: usize, cell: usize, n: u32) -> u8 {
        let mut h = ((i / cell) as u32).wrapping_mul(0x9E37_79B9)
            ^ ((j / cell) as u32).wrapping_mul(0x85EB_CA6B);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        (h % n) as u8
    }

    /// Image `w`×`h` : fond gris texturé, carré clair texturé de côté `s` en `(x, y)` (sa
    /// texture le suit).
    fn square(w: usize, h: usize, x: usize, y: usize, s: usize) -> ImageData {
        let mut d = vec![0u8; w * h * 4];
        for j in 0..h {
            for i in 0..w {
                let inside = (x..x + s).contains(&i) && (y..y + s).contains(&j);
                let bg = 40 + noise(i, j, 3, 40) + noise(i, j, 9, 30);
                let c = if inside {
                    200 + noise(i - x, j - y, 3, 30) + noise(i - x, j - y, 9, 20)
                } else {
                    bg
                };
                let p = (j * w + i) * 4;
                d[p..p + 4].copy_from_slice(&[c, c, c, 255]);
            }
        }
        image(w as u32, h as u32, d)
    }

    /// Centre de masse des pixels clairs.
    fn bright_center(img: &ImageData) -> (f32, f32) {
        let (w, d) = (img.width as usize, img.data.data());
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        for (i, p) in d.chunks_exact(4).enumerate() {
            if p[0] > 150 {
                sx += (i % w) as f32;
                sy += (i / w) as f32;
                n += 1.0;
            }
        }
        (sx / n, sy / n)
    }

    #[test]
    fn srgb_round_trip_is_exact() {
        for v in 0..=255u8 {
            assert_eq!(encode(decode_lut()[v as usize]), v);
        }
    }

    #[test]
    fn flow_finds_a_translation() {
        let a = square(256, 160, 60, 50, 40);
        let b = square(256, 160, 90, 62, 40);
        let (ga, gb) = (Gray::from_image(&a), Gray::from_image(&b));
        let f = flow(&ga, &gb);
        // Au centre du carré : (+30, +12).
        let (u, v) = f.sample(80.0, 70.0);
        assert!((u - 30.0).abs() < 1.0 && (v - 12.0).abs() < 1.0, "{u} {v}");
        assert!(!same_drawing(&ga, &gb));
        assert!(same_drawing(&ga, &Gray::from_image(&a)));
    }

    #[test]
    fn pixel_motion_puts_the_square_halfway() {
        let a = square(256, 160, 60, 50, 40);
        let b = square(256, 160, 100, 70, 40);
        let (ga, gb) = (Gray::from_image(&a), Gray::from_image(&b));
        let (fab, fba) = (flow(&ga, &gb), flow(&gb, &ga));
        let mid = interpolate(&a, &b, (&ga, &gb), &fab, &fba, 0.5).unwrap();
        let (cx, cy) = bright_center(&mid);
        // Centres : (79.5, 69.5) → (119.5, 89.5) ; à mi-chemin (99.5, 79.5).
        assert!(
            (cx - 99.5).abs() < 1.5 && (cy - 79.5).abs() < 1.5,
            "{cx} {cy}"
        );
        // Un seul carré, pas deux fantômes superposés.
        let n = mid
            .data
            .data()
            .chunks_exact(4)
            .filter(|p| p[0] > 150)
            .count();
        assert!((1400..=1800).contains(&n), "{n}");
        // Aux extrémités : les images d'origine.
        let start = interpolate(&a, &b, (&ga, &gb), &fab, &fba, 0.0).unwrap();
        assert_eq!(start.data.data(), a.data.data());
    }

    #[test]
    fn frame_mix_is_a_linear_light_crossfade() {
        let black = image(2, 1, vec![0, 0, 0, 255, 0, 0, 0, 255]);
        let white = image(2, 1, vec![255, 255, 255, 255, 255, 255, 255, 255]);
        let m = mix(&black, &white, 0.5).unwrap();
        // 50 % de lumière : 188 en sRGB (et non 128).
        assert_eq!(m.data.data()[0], 188);
        assert!(mix(&black, &square(4, 4, 0, 0, 1), 0.5).is_none());
    }
}
