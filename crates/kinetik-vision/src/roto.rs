//! Roto Brush (AE : Roto Brush, `docs/product/fonctionnalites-et-parite-ae.md`) : quelques coups
//! de pinceau sur le sujet (premier plan) et éventuellement à côté (arrière-plan) suffisent à
//! le détourer, puis le masque suit le sujet sur les images suivantes.
//!
//! Méthode, image réduite à ≈ 640 px de large :
//! 1. **Segmentation géodésique** : depuis les graines (coups de pinceau ; bord de l'image,
//!    avec un handicap, pour l'arrière-plan supposé), chaque pixel prend l'étiquette de la graine la
//!    plus proche **en suivant l'image** : traverser un trait de contour ou un changement de
//!    couleur coûte cher. Les aplats cernés de l'anime s'y prêtent bien.
//! 2. **Propagation** : le masque précédent est déplacé par le flux optique
//!    ([`kinetik_render::interp::flow`]), érodé pour ne garder que les zones sûres, qui
//!    deviennent les graines de l'image suivante ; la bande incertaine est re-segmentée sur la
//!    nouvelle image, ce qui recolle le masque aux contours. Un coup posé plus loin corrige la
//!    suite. Les images tenues (même dessin) reprennent le masque précédent.
//! 3. **Bords** : masque agrandi à la taille du média puis affiné par un filtre guidé (He et
//!    al., 2010) sur la luminance, qui le colle aux bords réels (équivalent du « Refine Edge »).

use kinetik_core::RotoStroke;
use kinetik_render::interp::{self, Gray};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Largeur visée de l'image de travail.
const WORK_W: f32 = 640.0;
/// Coût d'un écart de couleur (0–1, canal le plus différent) entre deux pixels voisins.
const BETA: f32 = 200.0;
/// Érosion du masque propagé (px de travail) : marge laissée à la re-segmentation.
const ERODE: usize = 3;

const UNKNOWN: u8 = 0;
const FG: u8 = 1;
const BG: u8 = 2;
/// Arrière-plan supposé (bord de l'image), à [`WEAK_OFFSET`] de distance de départ.
const WEAK_BG: u8 = 3;
/// Retard des graines supposées (px de travail) : un sujet qui touche le cadre le garde.
const WEAK_OFFSET: f32 = 60.0;

/// Image de travail : couleurs réduites (0–1).
struct Work {
    w: usize,
    h: usize,
    rgb: Vec<[f32; 3]>,
}

impl Work {
    fn new(rgba: &[u8], w: usize, h: usize, k: usize) -> Self {
        let (ww, wh) = ((w / k).max(1), (h / k).max(1));
        let mut rgb = vec![[0.0; 3]; ww * wh];
        for y in 0..wh {
            for x in 0..ww {
                let mut s = [0.0f32; 3];
                let mut n = 0.0;
                for sy in (y * k..(y + 1) * k).take_while(|&v| v < h) {
                    for sx in (x * k..(x + 1) * k).take_while(|&v| v < w) {
                        let i = (sy * w + sx) * 4;
                        if let Some(p) = rgba.get(i..i + 3) {
                            for c in 0..3 {
                                s[c] += f32::from(p[c]) / 255.0;
                            }
                            n += 1.0;
                        }
                    }
                }
                rgb[y * ww + x] = s.map(|v| if n > 0.0 { v / n } else { 0.0 });
            }
        }
        Self { w: ww, h: wh, rgb }
    }
}

/// Étiquette chaque pixel d'après la graine la plus proche en distance géodésique (coût d'un
/// pas : longueur × (1 + `BETA` × écart de couleur)). `seeds` : `FG`, `BG`, `WEAK_BG` ou
/// `UNKNOWN` ; une graine `WEAK_BG` part avec [`WEAK_OFFSET`] de retard (arrière-plan
/// supposé, que le sujet emporte s'il y est relié sans contour).
fn geodesic(work: &Work, seeds: &[u8]) -> Vec<u8> {
    let (w, h) = (work.w, work.h);
    let mut dist = vec![f32::INFINITY; w * h];
    let mut label: Vec<u8> = seeds
        .iter()
        .map(|&s| if s == WEAK_BG { BG } else { s })
        .collect();
    let mut heap = BinaryHeap::new();
    for (i, &s) in seeds.iter().enumerate() {
        if s != UNKNOWN {
            let d0 = if s == WEAK_BG { WEAK_OFFSET } else { 0.0 };
            dist[i] = d0;
            heap.push(Reverse((d0.to_bits(), i as u32)));
        }
    }
    const STEPS: [(isize, isize, f32); 8] = [
        (-1, 0, 1.0),
        (1, 0, 1.0),
        (0, -1, 1.0),
        (0, 1, 1.0),
        (-1, -1, std::f32::consts::SQRT_2),
        (1, -1, std::f32::consts::SQRT_2),
        (-1, 1, std::f32::consts::SQRT_2),
        (1, 1, std::f32::consts::SQRT_2),
    ];
    while let Some(Reverse((d, i))) = heap.pop() {
        let (d, i) = (f32::from_bits(d), i as usize);
        if d > dist[i] {
            continue;
        }
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        let c = work.rgb[i];
        for (dx, dy, len) in STEPS {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                continue;
            }
            let j = ny as usize * w + nx as usize;
            let o = work.rgb[j];
            let diff = (c[0] - o[0])
                .abs()
                .max((c[1] - o[1]).abs())
                .max((c[2] - o[2]).abs());
            let nd = d + len * (1.0 + BETA * diff);
            if nd < dist[j] {
                dist[j] = nd;
                label[j] = label[i];
                // Distances positives : l'ordre des bits suit l'ordre des valeurs.
                heap.push(Reverse((nd.to_bits(), j as u32)));
            }
        }
    }
    label
}

/// Pose les coups de pinceau (px du média) sur la grille de travail (`k` px du média par pixel).
fn paint(seeds: &mut [u8], w: usize, h: usize, k: usize, strokes: &[&RotoStroke]) {
    let k = k as f64;
    for s in strokes {
        let r = (s.radius / k).max(0.75);
        let label = if s.foreground { FG } else { BG };
        let pts: Vec<(f64, f64)> = s
            .points
            .iter()
            .map(|&(x, y)| (x / k - 0.5, y / k - 0.5))
            .collect();
        let segs: Vec<((f64, f64), (f64, f64))> = match pts.len() {
            0 => continue,
            1 => vec![(pts[0], pts[0])],
            _ => pts.windows(2).map(|p| (p[0], p[1])).collect(),
        };
        for (a, b) in segs {
            let x0 = (a.0.min(b.0) - r).floor().max(0.0) as usize;
            let x1 = ((a.0.max(b.0) + r).ceil().max(0.0) as usize).min(w.saturating_sub(1));
            let y0 = (a.1.min(b.1) - r).floor().max(0.0) as usize;
            let y1 = ((a.1.max(b.1) + r).ceil().max(0.0) as usize).min(h.saturating_sub(1));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dy * dy;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let (px, py) = (x as f64 - a.0, y as f64 - a.1);
                    let t = if len2 > 0.0 {
                        ((px * dx + py * dy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let (ex, ey) = (px - t * dx, py - t * dy);
                    if ex * ex + ey * ey <= r * r {
                        seeds[y * w + x] = label;
                    }
                }
            }
        }
    }
}

/// Minimum (érosion) sur une fenêtre carrée de rayon `r`, séparable.
fn erode(m: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let mut tmp = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (x.saturating_sub(r), (x + r).min(w - 1));
            tmp[y * w + x] = (a..=b).all(|xx| m[y * w + xx]);
        }
    }
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (y.saturating_sub(r), (y + r).min(h - 1));
            out[y * w + x] = (a..=b).all(|yy| tmp[yy * w + x]);
        }
    }
    out
}

/// Moyenne sur une fenêtre carrée de rayon `r` (sommes glissantes, bords tronqués).
fn box_mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut tmp = vec![0.0f32; w * h];
    for y in 0..h {
        let row = &v[y * w..(y + 1) * w];
        let mut s: f32 = row[..=r.min(w - 1)].iter().sum();
        let mut n = r.min(w - 1) + 1;
        for x in 0..w {
            tmp[y * w + x] = s / n as f32;
            if x + r + 1 < w {
                s += row[x + r + 1];
                n += 1;
            }
            if x >= r {
                s -= row[x - r];
                n -= 1;
            }
        }
    }
    let mut out = vec![0.0f32; w * h];
    for x in 0..w {
        let mut s: f32 = (0..=r.min(h - 1)).map(|y| tmp[y * w + x]).sum();
        let mut n = r.min(h - 1) + 1;
        for y in 0..h {
            out[y * w + x] = s / n as f32;
            if y + r + 1 < h {
                s += tmp[(y + r + 1) * w + x];
                n += 1;
            }
            if y >= r {
                s -= tmp[(y - r) * w + x];
                n -= 1;
            }
        }
    }
    out
}

/// Masque de travail (0/1) agrandi à la taille du média et affiné par un filtre guidé sur la
/// luminance (`r` : rayon en px du média).
fn refine(labels: &[f32], ww: usize, wh: usize, rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let k = w as f32 / ww as f32;
    let (sx, sy) = (ww as f32 / w as f32, wh as f32 / h as f32);
    // Agrandissement bilinéaire.
    let mut p = vec![0.0f32; w * h];
    for y in 0..h {
        let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (wh - 1) as f32);
        let (y0, ty) = (fy.floor() as usize, fy.fract());
        let y1 = (y0 + 1).min(wh - 1);
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (ww - 1) as f32);
            let (x0, tx) = (fx.floor() as usize, fx.fract());
            let x1 = (x0 + 1).min(ww - 1);
            let a = labels[y0 * ww + x0] * (1.0 - tx) + labels[y0 * ww + x1] * tx;
            let b = labels[y1 * ww + x0] * (1.0 - tx) + labels[y1 * ww + x1] * tx;
            p[y * w + x] = a * (1.0 - ty) + b * ty;
        }
    }
    let guide: Vec<f32> = rgba
        .chunks_exact(4)
        .take(w * h)
        .map(|c| {
            (0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])) / 255.0
        })
        .collect();
    if guide.len() != w * h {
        return p.iter().map(|v| (v * 255.0).round() as u8).collect();
    }
    let r = (2.0 * k).round().max(1.0) as usize;
    let eps = 1e-3;
    let mi = box_mean(&guide, w, h, r);
    let mp = box_mean(&p, w, h, r);
    let ii: Vec<f32> = guide.iter().map(|v| v * v).collect();
    let ip: Vec<f32> = guide.iter().zip(&p).map(|(a, b)| a * b).collect();
    let mii = box_mean(&ii, w, h, r);
    let mip = box_mean(&ip, w, h, r);
    let mut a = vec![0.0f32; w * h];
    let mut b = vec![0.0f32; w * h];
    for i in 0..w * h {
        let var = mii[i] - mi[i] * mi[i];
        let cov = mip[i] - mi[i] * mp[i];
        a[i] = cov / (var + eps);
        b[i] = mp[i] - a[i] * mi[i];
    }
    let ma = box_mean(&a, w, h, r);
    let mb = box_mean(&b, w, h, r);
    (0..w * h)
        .map(|i| {
            let q = (ma[i] * guide[i] + mb[i]).clamp(0.0, 1.0);
            // Bord net mais lissé (anticrénelage).
            let s = ((q - 0.25) / 0.5).clamp(0.0, 1.0);
            (s * s * (3.0 - 2.0 * s) * 255.0).round() as u8
        })
        .collect()
}

/// Détourage d'une suite d'images, image par image.
#[derive(Debug)]
pub struct Roto {
    w: usize,
    h: usize,
    k: usize,
    /// Image réduite, étiquettes de travail (1 = sujet) et masque final de l'image précédente.
    prev: Option<(Gray, Vec<f32>, Vec<u8>)>,
}

impl Roto {
    /// Détourage d'images `w`×`h`.
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            k: ((w as f32 / WORK_W).round() as usize).max(1),
            prev: None,
        }
    }

    /// Masque (0–255, `w`×`h`) de l'image suivante, `strokes` étant les coups peints sur
    /// celle-ci. La première image doit avoir au moins un coup de premier plan.
    pub fn step(&mut self, rgba: &[u8], strokes: &[&RotoStroke]) -> Result<Vec<u8>, String> {
        let (w, h, k) = (self.w, self.h, self.k);
        if rgba.len() < w * h * 4 {
            return Err("image incomplète".into());
        }
        let gray = Gray::from_rgba(rgba, w, h, k);
        let work = Work::new(rgba, w, h, k);
        let (ww, wh) = (work.w, work.h);
        let mut seeds = vec![UNKNOWN; ww * wh];
        match &self.prev {
            Some((pg, _, mask)) if strokes.is_empty() && interp::same_drawing(pg, &gray) => {
                // Même dessin : même masque.
                let mask = mask.clone();
                if let Some(p) = self.prev.as_mut() {
                    p.0 = gray;
                }
                return Ok(mask);
            }
            Some((pg, labels, _)) => {
                // Masque précédent déplacé par le flux (image courante → précédente).
                let f = interp::flow(&gray, pg);
                let mut warped = vec![false; ww * wh];
                for y in 0..wh {
                    for x in 0..ww {
                        let (u, v) = f.sample(x as f32, y as f32);
                        let (px, py) = (
                            (x as f32 + u).round().clamp(0.0, (ww - 1) as f32) as usize,
                            (y as f32 + v).round().clamp(0.0, (wh - 1) as f32) as usize,
                        );
                        warped[y * ww + x] = labels[py * ww + px] > 0.5;
                    }
                }
                let fg = erode(&warped, ww, wh, ERODE);
                let not: Vec<bool> = warped.iter().map(|v| !v).collect();
                let bg = erode(&not, ww, wh, ERODE);
                for i in 0..ww * wh {
                    if fg[i] {
                        seeds[i] = FG;
                    } else if bg[i] {
                        seeds[i] = BG;
                    }
                }
            }
            None => {
                if !strokes.iter().any(|s| s.foreground) {
                    return Err("Roto Brush : peignez d'abord le sujet (premier plan)".into());
                }
                // Arrière-plan supposé : le bord de l'image.
                for x in 0..ww {
                    seeds[x] = WEAK_BG;
                    seeds[(wh - 1) * ww + x] = WEAK_BG;
                }
                for y in 0..wh {
                    seeds[y * ww] = WEAK_BG;
                    seeds[y * ww + ww - 1] = WEAK_BG;
                }
            }
        }
        paint(&mut seeds, ww, wh, k, strokes);
        if !seeds.iter().any(|&s| s == BG || s == WEAK_BG) {
            return Err("Roto Brush : tout est au premier plan".into());
        }
        let labels: Vec<f32> = geodesic(&work, &seeds)
            .iter()
            .map(|&l| if l == FG { 1.0 } else { 0.0 })
            .collect();
        let mask = refine(&labels, ww, wh, rgba, w, h);
        self.prev = Some((gray, labels, mask.clone()));
        Ok(mask)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    /// Image façon anime : fond clair dégradé, disque rose cerné de noir en `(cx, cy)`.
    fn frame(w: usize, h: usize, cx: f64, cy: f64, r: f64) -> Vec<u8> {
        let mut d = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let dist = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                let c: [u8; 3] = if dist < r - 3.0 {
                    [240, 150, 170]
                } else if dist < r {
                    [30, 20, 30]
                } else {
                    [180, 220, 230 - (y * 40 / h) as u8]
                };
                let i = (y * w + x) * 4;
                d[i..i + 3].copy_from_slice(&c);
                d[i + 3] = 255;
            }
        }
        d
    }

    /// Part des pixels bien classés (sujet : intérieur du disque, contour compris).
    fn accuracy(mask: &[u8], w: usize, cx: f64, cy: f64, r: f64) -> f64 {
        let ok = mask
            .iter()
            .enumerate()
            .filter(|(i, m)| {
                let (x, y) = ((i % w) as f64, (i / w) as f64);
                let inside = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() < r;
                (**m > 127) == inside
            })
            .count();
        ok as f64 / mask.len() as f64
    }

    #[test]
    fn a_stroke_selects_the_outlined_subject_and_follows_it() {
        let (w, h) = (480, 270);
        let mut roto = Roto::new(w, h);
        let stroke = RotoStroke {
            t: 0.0,
            foreground: true,
            radius: 6.0,
            points: vec![(150.0, 135.0), (180.0, 140.0)],
        };
        let m0 = roto
            .step(&frame(w, h, 160.0, 135.0, 60.0), &[&stroke])
            .unwrap();
        let a0 = accuracy(&m0, w, 160.0, 135.0, 60.0);
        assert!(a0 > 0.995, "{a0}");
        // Image tenue : même masque.
        assert_eq!(
            roto.step(&frame(w, h, 160.0, 135.0, 60.0), &[]).unwrap(),
            m0
        );
        // Le sujet se déplace : le masque suit, sans nouveau coup.
        let mut acc = 1.0f64;
        for k in 1..=6 {
            let cx = 160.0 + 12.0 * k as f64;
            let cy = 135.0 + 3.0 * k as f64;
            let m = roto.step(&frame(w, h, cx, cy, 60.0), &[]).unwrap();
            acc = acc.min(accuracy(&m, w, cx, cy, 60.0));
        }
        assert!(acc > 0.99, "{acc}");
    }

    #[test]
    fn background_strokes_carve_the_subject() {
        let (w, h) = (480, 270);
        let mut roto = Roto::new(w, h);
        let img = frame(w, h, 240.0, 135.0, 80.0);
        let fg = RotoStroke {
            t: 0.0,
            foreground: true,
            radius: 6.0,
            points: vec![(220.0, 135.0)],
        };
        // Coup d'arrière-plan sur la moitié droite du disque : elle sort du masque.
        let bg = RotoStroke {
            t: 0.0,
            foreground: false,
            radius: 30.0,
            points: vec![(280.0, 100.0), (280.0, 170.0)],
        };
        let m = roto.step(&img, &[&fg, &bg]).unwrap();
        assert!(m[135 * w + 220] > 200);
        assert!(m[135 * w + 285] < 50);
        // Sans coup de premier plan sur la première image : erreur explicite.
        assert!(Roto::new(w, h).step(&img, &[&bg]).is_err());
    }
}
