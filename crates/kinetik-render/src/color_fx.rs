//! Correction colorimétrique (`docs/after-effects/09-couleur.md`) : les effets canal par canal
//! (niveaux, courbes, exposition, luminosité et contraste) sont compilés en une table de
//! [`LUT_N`] points, appliquée par `pass.wgsl` ; teinte et saturation ont leur propre passe.

/// Points de la table (0, 1/64, …, 1).
pub const LUT_N: usize = 65;

/// Table : pour chaque point, (courbe maître, rouge, vert, bleu). Sortie = maître(canal(x)).
pub type Lut = [[f32; 4]; LUT_N];

/// Table d'une même fonction pour tous les canaux (maître identité).
fn uniform(f: impl Fn(f64) -> f64) -> Lut {
    std::array::from_fn(|i| {
        let x = i as f64 / (LUT_N - 1) as f64;
        let y = f(x).clamp(0.0, 1.0) as f32;
        [x as f32, y, y, y]
    })
}

/// Niveaux (§2), niveaux 0–255.
pub fn levels(
    input_black: f64,
    input_white: f64,
    gamma: f64,
    out_black: f64,
    out_white: f64,
) -> Lut {
    let (ib, iw) = (input_black / 255.0, input_white / 255.0);
    let (ob, ow) = (out_black / 255.0, out_white / 255.0);
    let span = (iw - ib).max(1e-6);
    let g = gamma.max(0.01);
    uniform(|x| {
        let v = ((x - ib) / span).clamp(0.0, 1.0);
        ob + v.powf(1.0 / g) * (ow - ob)
    })
}

/// Interpolation cubique monotone (Fritsch–Carlson) des points `pts` (entrée, sortie), triés
/// par entrée ; constante avant le premier et après le dernier. Sans point : identité.
pub fn monotone_curve(pts: &[(f64, f64)]) -> impl Fn(f64) -> f64 + '_ {
    // Pentes des segments et tangentes aux points.
    let n = pts.len();
    let d: Vec<f64> = pts
        .windows(2)
        .map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0).max(1e-9))
        .collect();
    let mut m: Vec<f64> = (0..n)
        .map(
            |i| match (i.checked_sub(1).and_then(|j| d.get(j)), d.get(i)) {
                (Some(&a), Some(&b)) if a * b > 0.0 => (a + b) / 2.0,
                (Some(_), Some(_)) => 0.0,
                (Some(&a), None) => a,
                (None, Some(&b)) => b,
                (None, None) => 0.0,
            },
        )
        .collect();
    for (k, &dk) in d.iter().enumerate() {
        if dk.abs() < 1e-12 {
            m[k] = 0.0;
            m[k + 1] = 0.0;
        } else {
            let (a, b) = (m[k] / dk, m[k + 1] / dk);
            let s = a * a + b * b;
            if s > 9.0 {
                let t = 3.0 / s.sqrt();
                m[k] = t * a * dk;
                m[k + 1] = t * b * dk;
            }
        }
    }
    move |x: f64| {
        let (Some(first), Some(last)) = (pts.first(), pts.last()) else {
            return x;
        };
        if n == 1 || x <= first.0 {
            return first.1;
        }
        if x >= last.0 {
            return last.1;
        }
        let k = pts.windows(2).position(|w| x <= w[1].0).unwrap_or(n - 2);
        let (p0, p1) = (pts[k], pts[k + 1]);
        let h = (p1.0 - p0.0).max(1e-9);
        let t = (x - p0.0) / h;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * p0.1
            + (t3 - 2.0 * t2 + t) * h * m[k]
            + (-2.0 * t3 + 3.0 * t2) * p1.1
            + (t3 - t2) * h * m[k + 1]
    }
}

/// Courbes (§3).
pub fn curves(
    rgb: &[(f64, f64)],
    red: &[(f64, f64)],
    green: &[(f64, f64)],
    blue: &[(f64, f64)],
) -> Lut {
    let sorted = |p: &[(f64, f64)]| {
        let mut v = p.to_vec();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    };
    let (rgb, red, green, blue) = (sorted(rgb), sorted(red), sorted(green), sorted(blue));
    let (fm, fr, fg, fb) = (
        monotone_curve(&rgb),
        monotone_curve(&red),
        monotone_curve(&green),
        monotone_curve(&blue),
    );
    std::array::from_fn(|i| {
        let x = i as f64 / (LUT_N - 1) as f64;
        [fm(x), fr(x), fg(x), fb(x)].map(|v| v.clamp(0.0, 1.0) as f32)
    })
}

/// sRGB encodé → lumière linéaire.
pub fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Lumière linéaire → sRGB encodé.
pub fn linear_to_srgb(l: f64) -> f64 {
    if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

/// Exposition (§4).
pub fn exposure(stops: f64, offset: f64, gamma: f64) -> Lut {
    let k = stops.exp2();
    let g = gamma.max(0.01);
    uniform(|x| {
        let l = (srgb_to_linear(x) * k + offset).max(0.0).powf(1.0 / g);
        linear_to_srgb(l.min(1.0))
    })
}

/// Luminosité et contraste (§5).
pub fn brightness_contrast(brightness: f64, contrast: f64) -> Lut {
    let g = (-brightness.clamp(-150.0, 150.0) / 150.0).exp2();
    let k = (contrast.clamp(-50.0, 100.0) / 50.0).exp2();
    uniform(|x| {
        let b = x.max(0.0).powf(g);
        if b < 0.5 {
            0.5 * (2.0 * b).powf(k)
        } else {
            1.0 - 0.5 * (2.0 * (1.0 - b)).max(0.0).powf(k)
        }
    })
}

/// Application d'une table (référence CPU du shader).
pub fn apply_lut(lut: &Lut, rgb: [f64; 3]) -> [f64; 3] {
    let at = |x: f64, ch: usize| {
        let f = x.clamp(0.0, 1.0) * (LUT_N - 1) as f64;
        let i = (f.floor() as usize).min(LUT_N - 2);
        let t = f - i as f64;
        f64::from(lut[i][ch]) * (1.0 - t) + f64::from(lut[i + 1][ch]) * t
    };
    [0, 1, 2].map(|c| at(at(rgb[c], c + 1), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} ≠ {b}");
    }

    /// 09-couleur.md §2.
    #[test]
    fn levels_reference_values() {
        let id = levels(0.0, 255.0, 1.0, 0.0, 255.0);
        for v in [0.0, 0.2, 0.73, 1.0] {
            close(apply_lut(&id, [v; 3])[0], v, 1e-6);
        }
        let l = levels(50.0, 200.0, 1.0, 0.0, 255.0);
        close(apply_lut(&l, [125.0 / 255.0; 3])[0], 0.5, 2e-3);
        close(apply_lut(&l, [40.0 / 255.0; 3])[0], 0.0, 1e-6);
        let g = levels(0.0, 255.0, 2.0, 0.0, 255.0);
        close(apply_lut(&g, [0.25; 3])[0], 0.5, 5e-3);
        let o = levels(0.0, 255.0, 1.0, 51.0, 204.0);
        close(apply_lut(&o, [0.0; 3])[0], 0.2, 1e-6);
        close(apply_lut(&o, [1.0; 3])[0], 0.8, 1e-6);
    }

    /// 09-couleur.md §3 : passe par les points, sans dépassement, constante aux bouts.
    #[test]
    fn monotone_curves_do_not_overshoot() {
        let pts = [(0.0, 0.0), (0.25, 0.1), (0.5, 0.9), (1.0, 1.0)];
        let f = monotone_curve(&pts);
        for &(x, y) in &pts {
            close(f(x), y, 1e-9);
        }
        let mut prev = f(0.0);
        for i in 1..=1000 {
            let y = f(f64::from(i) / 1000.0);
            assert!(y >= prev - 1e-12 && (0.0..=1.0).contains(&y));
            prev = y;
        }
        let g = monotone_curve(&[(0.2, 0.3), (0.8, 0.6)]);
        close(g(0.0), 0.3, 1e-9);
        close(g(1.0), 0.6, 1e-9);
        // Canal puis maître : rouge inversé puis RVB assombri de moitié.
        let lut = curves(
            &[(0.0, 0.0), (1.0, 0.5)],
            &[(0.0, 1.0), (1.0, 0.0)],
            &[],
            &[],
        );
        let out = apply_lut(&lut, [1.0, 1.0, 0.5]);
        close(out[0], 0.0, 1e-6);
        close(out[1], 0.5, 1e-6);
        close(out[2], 0.25, 1e-6);
    }

    /// 09-couleur.md §4 : +1 stop double la lumière.
    #[test]
    fn exposure_reference_values() {
        let e = exposure(1.0, 0.0, 1.0);
        let half = linear_to_srgb(0.5);
        close(half * 255.0, 187.5, 0.6);
        close(apply_lut(&e, [half; 3])[0], 1.0, 2e-3);
        close(
            apply_lut(&e, [linear_to_srgb(0.2); 3])[0],
            linear_to_srgb(0.4),
            3e-3,
        );
        let id = exposure(0.0, 0.0, 1.0);
        close(apply_lut(&id, [0.37; 3])[0], 0.37, 2e-3);
    }

    /// 09-couleur.md §5.
    #[test]
    fn brightness_contrast_reference_values() {
        let c = brightness_contrast(0.0, 100.0);
        close(apply_lut(&c, [0.5; 3])[0], 0.5, 1e-6);
        close(apply_lut(&c, [0.0; 3])[0], 0.0, 1e-6);
        close(apply_lut(&c, [1.0; 3])[0], 1.0, 1e-6);
        assert!(apply_lut(&c, [0.25; 3])[0] < 0.1);
        let b = brightness_contrast(150.0, 0.0);
        close(apply_lut(&b, [0.25; 3])[0], 0.5, 3e-3);
        let n = brightness_contrast(0.0, 0.0);
        close(apply_lut(&n, [0.61; 3])[0], 0.61, 1e-6);
    }
}
