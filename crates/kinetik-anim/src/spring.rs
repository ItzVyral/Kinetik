//! Ressort physique résolu analytiquement (`docs/after-effects/03-graph-editor-easing.md` §3,
//! « Ressorts physiques ») : oscillateur amorti `m·x'' + c·x' + k·x = 0`.
//!
//! La progression part de 0 (écart `x0 = −1` à la cible) et tend vers 1. La durée effective est
//! calculée automatiquement (seuil 0,1 %) ; sur un segment de keyframes, le ressort est **étiré**
//! pour atteindre ce seuil exactement à la keyframe suivante, ce qui garantit la continuité.

use kinetik_core::SpringParams;

/// Seuil de repos : |écart| < 0,1 %.
pub const SETTLE_THRESHOLD: f64 = 1e-3;
/// Durée maximale considérée (ressort non amorti).
pub const MAX_SETTLE_TIME: f64 = 60.0;

#[derive(Debug, Clone, Copy)]
enum Regime {
    /// ζ < 1 : `x = e^{−ζω0 t}(A cos ωd t + B sin ωd t)`.
    Under { decay: f64, wd: f64, a: f64, b: f64 },
    /// ζ = 1 : `x = e^{−ω0 t}(A + B t)`.
    Critical { w0: f64, a: f64, b: f64 },
    /// ζ > 1 : `x = A e^{r1 t} + B e^{r2 t}`.
    Over { r1: f64, r2: f64, a: f64, b: f64 },
}

fn regime(p: &SpringParams) -> Regime {
    let m = p.mass.max(1e-6);
    let k = p.stiffness.max(1e-6);
    let c = p.damping.max(0.0);
    let (x0, v0) = (-1.0, p.velocity);
    let w0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());
    if (zeta - 1.0).abs() < 1e-9 {
        Regime::Critical {
            w0,
            a: x0,
            b: v0 + w0 * x0,
        }
    } else if zeta < 1.0 {
        let wd = w0 * (1.0 - zeta * zeta).sqrt();
        let decay = zeta * w0;
        Regime::Under {
            decay,
            wd,
            a: x0,
            b: (v0 + decay * x0) / wd,
        }
    } else {
        let s = (zeta * zeta - 1.0).sqrt();
        let r1 = -w0 * (zeta - s);
        let r2 = -w0 * (zeta + s);
        let a = (v0 - r2 * x0) / (r1 - r2);
        Regime::Over {
            r1,
            r2,
            a,
            b: x0 - a,
        }
    }
}

/// Écart à la cible `x(t)` (t en secondes physiques, `x(0) = −1`).
pub fn displacement(p: &SpringParams, t: f64) -> f64 {
    let t = t.max(0.0);
    match regime(p) {
        Regime::Under { decay, wd, a, b } => {
            (-decay * t).exp() * (a * (wd * t).cos() + b * (wd * t).sin())
        }
        Regime::Critical { w0, a, b } => (-w0 * t).exp() * (a + b * t),
        Regime::Over { r1, r2, a, b } => a * (r1 * t).exp() + b * (r2 * t).exp(),
    }
}

/// Majorant décroissant de `|x(t)|` (enveloppe), utilisé pour la durée de repos.
fn envelope(p: &SpringParams, t: f64) -> f64 {
    match regime(p) {
        Regime::Under { decay, a, b, .. } => (-decay * t).exp() * a.hypot(b),
        Regime::Critical { w0, a, b } => (-w0 * t).exp() * (a.abs() + b.abs() * t),
        Regime::Over { r1, r2, a, b } => a.abs() * (r1 * t).exp() + b.abs() * (r2 * t).exp(),
    }
}

/// Durée de repos : premier instant où l'enveloppe passe sous [`SETTLE_THRESHOLD`]
/// (au-delà, l'écart reste sous le seuil). Bornée à [`MAX_SETTLE_TIME`].
pub fn settle_time(p: &SpringParams) -> f64 {
    // L'enveloppe est décroissante sauf (critique) sur un court début : on cherche par pas
    // grossiers puis on affine par dichotomie.
    let step = 0.01;
    let mut t = 0.0;
    while t < MAX_SETTLE_TIME && envelope(p, t) >= SETTLE_THRESHOLD {
        t += step;
    }
    if t >= MAX_SETTLE_TIME {
        return MAX_SETTLE_TIME;
    }
    let (mut lo, mut hi) = ((t - step).max(0.0), t);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if envelope(p, mid) >= SETTLE_THRESHOLD {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// Progression du ressort en secondes physiques (`1 + x(t)`).
pub fn value(p: &SpringParams, t: f64) -> f64 {
    1.0 + displacement(p, t)
}

/// Progression sur un segment normalisé `u ∈ [0, 1]` : le ressort est étiré sur sa durée de repos.
/// Extrémités exactes : 0 en `u = 0`, 1 en `u = 1`.
pub fn progress(p: &SpringParams, u: f64) -> f64 {
    if u.is_nan() || u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    value(p, u * settle_time(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spring(k: f64, c: f64, m: f64, v: f64) -> SpringParams {
        SpringParams {
            stiffness: k,
            damping: c,
            mass: m,
            velocity: v,
        }
    }

    /// Intégration RK4 indépendante de `m·x'' = −k·x − c·v`.
    fn rk4(p: &SpringParams, t_end: f64) -> f64 {
        let (k, c, m) = (p.stiffness, p.damping, p.mass);
        let f = |x: f64, v: f64| (v, (-k * x - c * v) / m);
        let (mut x, mut v) = (-1.0, p.velocity);
        let h = 1e-4;
        let n = (t_end / h).round() as usize;
        for _ in 0..n {
            let (k1x, k1v) = f(x, v);
            let (k2x, k2v) = f(x + 0.5 * h * k1x, v + 0.5 * h * k1v);
            let (k3x, k3v) = f(x + 0.5 * h * k2x, v + 0.5 * h * k2v);
            let (k4x, k4v) = f(x + h * k3x, v + h * k3v);
            x += h / 6.0 * (k1x + 2.0 * k2x + 2.0 * k3x + k4x);
            v += h / 6.0 * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
        }
        x
    }

    fn matches_rk4(p: SpringParams) {
        for t in [0.05, 0.2, 0.5, 1.0, 2.0] {
            let (a, n) = (displacement(&p, t), rk4(&p, t));
            assert!(
                (a - n).abs() < 1e-8,
                "{p:?} t = {t} : analytique {a}, RK4 {n}"
            );
        }
    }

    #[test]
    fn underdamped_matches_numeric_integration() {
        matches_rk4(spring(170.0, 16.0, 1.0, 0.0));
        matches_rk4(spring(300.0, 5.0, 2.0, 4.0));
    }

    #[test]
    fn critically_damped_matches_numeric_integration() {
        matches_rk4(spring(100.0, 20.0, 1.0, 0.0)); // ζ = 1
        matches_rk4(spring(100.0, 20.0, 1.0, -3.0));
    }

    #[test]
    fn overdamped_matches_numeric_integration() {
        matches_rk4(spring(100.0, 40.0, 1.0, 0.0));
        matches_rk4(spring(50.0, 60.0, 1.5, 2.0));
    }

    #[test]
    fn settles_below_threshold_after_settle_time() {
        for p in [
            spring(170.0, 16.0, 1.0, 0.0),
            spring(100.0, 20.0, 1.0, 0.0),
            spring(100.0, 40.0, 1.0, 0.0),
        ] {
            let ts = settle_time(&p);
            assert!(ts > 0.0 && ts < MAX_SETTLE_TIME, "{p:?}");
            for i in 0..2000 {
                let t = ts + f64::from(i) * 0.005;
                assert!(
                    displacement(&p, t).abs() < SETTLE_THRESHOLD,
                    "{p:?} t = {t}"
                );
            }
        }
        // Un ressort plus raide se pose plus vite.
        assert!(
            settle_time(&spring(400.0, 24.0, 1.0, 0.0))
                < settle_time(&spring(100.0, 12.0, 1.0, 0.0))
        );
    }

    #[test]
    fn undamped_spring_is_capped() {
        assert_eq!(settle_time(&spring(100.0, 0.0, 1.0, 0.0)), MAX_SETTLE_TIME);
    }

    #[test]
    fn progress_endpoints_and_overshoot() {
        let p = SpringParams::default();
        assert_eq!(progress(&p, 0.0), 0.0);
        assert_eq!(progress(&p, 1.0), 1.0);
        let peak = (1..1000)
            .map(|i| progress(&p, f64::from(i) / 1000.0))
            .fold(0.0, f64::max);
        assert!(peak > 1.05, "le ressort par défaut doit rebondir : {peak}");
        // Continuité à la keyframe suivante : l'écart restant est sous le seuil.
        assert!((progress(&p, 0.999_999) - 1.0).abs() < SETTLE_THRESHOLD);
    }
}
