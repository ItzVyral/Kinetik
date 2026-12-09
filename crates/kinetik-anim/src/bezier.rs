//! Bézier temporelle d'After Effects.
//!
//! Implémente `docs/after-effects/03-graph-editor-easing.md` §2 : conversion influence/vitesse →
//! cubique, puis résolution de `x(u) = t` par Newton-Raphson (8 itérations) avec repli par
//! dichotomie, et `v = y(u)`.
//!
//! On travaille en coordonnées **normalisées** : `x = (t - t0) / dt`, `y = (v - v0) / span`.
//! La cubique d'AE `P0..P3` en (temps, valeur) n'est qu'une transformation affine de la cubique
//! normalisée, donc le résultat est identique (vérifié par test contre la formule d'AE directe).

/// Cubique normalisée de `(0, 0)` à `(1, 1)`, façon CSS `cubic-bezier(x1, y1, x2, y2)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// Coefficients polynomiaux de `B(u) = a·u³ + b·u² + c·u` pour des points de contrôle `p1`, `p2`.
fn coeffs(p1: f64, p2: f64) -> (f64, f64, f64) {
    let c = 3.0 * p1;
    let b = 3.0 * (p2 - p1) - c;
    let a = 1.0 - c - b;
    (a, b, c)
}

fn poly(u: f64, (a, b, c): (f64, f64, f64)) -> f64 {
    ((a * u + b) * u + c) * u
}

fn poly_deriv(u: f64, (a, b, c): (f64, f64, f64)) -> f64 {
    (3.0 * a * u + 2.0 * b) * u + c
}

const NEWTON_ITERATIONS: usize = 8;
const EPSILON: f64 = 1e-12;

impl CubicBezier {
    pub const LINEAR: CubicBezier = CubicBezier::new(0.0, 0.0, 1.0, 1.0);

    /// Les abscisses `x1`, `x2` sont bornées à [0, 1] pour garantir une fonction du temps
    /// (monotone en `x`) ; les ordonnées sont libres (dépassements).
    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self {
            x1: x1.clamp(0.0, 1.0),
            y1,
            x2: x2.clamp(0.0, 1.0),
            y2,
        }
    }

    /// Paramètre `u` tel que `x(u) = x` (Newton, puis dichotomie si Newton ne converge pas).
    pub fn solve_u(&self, x: f64) -> f64 {
        let x = x.clamp(0.0, 1.0);
        let cx = coeffs(self.x1, self.x2);

        let mut u = x;
        for _ in 0..NEWTON_ITERATIONS {
            let err = poly(u, cx) - x;
            if err.abs() < EPSILON {
                return u;
            }
            let d = poly_deriv(u, cx);
            if d.abs() < 1e-9 {
                break; // tangente horizontale : Newton diverge, on passe à la dichotomie
            }
            u -= err / d;
            if !(0.0..=1.0).contains(&u) {
                break;
            }
        }

        // Repli : x(u) est monotone croissante sur [0, 1] car x1, x2 ∈ [0, 1].
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..100 {
            let mid = 0.5 * (lo + hi);
            if poly(mid, cx) < x {
                lo = mid;
            } else {
                hi = mid;
            }
            if hi - lo < EPSILON {
                break;
            }
        }
        0.5 * (lo + hi)
    }

    /// Progression `y` à l'abscisse `x ∈ [0, 1]`.
    pub fn eval(&self, x: f64) -> f64 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        poly(self.solve_u(x), coeffs(self.y1, self.y2))
    }

    /// Pente `dy/dx` à l'abscisse `x` (sert au Speed Graph).
    pub fn slope(&self, x: f64) -> f64 {
        let u = self.solve_u(x);
        let dx = poly_deriv(u, coeffs(self.x1, self.x2));
        let dy = poly_deriv(u, coeffs(self.y1, self.y2));
        if dx.abs() < 1e-12 { 0.0 } else { dy / dx }
    }
}

/// Une poignée de keyframe vue depuis le segment : soit linéaire, soit `(influence %, vitesse)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Handle {
    Linear,
    Bezier { influence: f64, speed: f64 },
}

/// Construit la cubique normalisée d'un segment AE.
///
/// - `dt` : durée du segment (s), `span` : écart de valeur (cf. `Animatable::span`) ;
/// - `out` : poignée sortante de `K0`, `inn` : poignée entrante de `K1`.
///
/// Formules (doc 03 §2), en normalisé :
/// `P1 = (inf_out, spd_out·dt·inf_out / span)`, `P2 = (1 − inf_in, 1 − spd_in·dt·inf_in / span)`.
/// Une poignée linéaire vaut `influence = 1/3` avec la vitesse moyenne `span / dt` : un segment
/// linéaire des deux côtés est donc exactement une droite.
pub fn ae_segment_curve(dt: f64, span: f64, out: Handle, inn: Handle) -> CubicBezier {
    let side = |h: Handle| -> (f64, f64) {
        match h {
            Handle::Linear => (1.0 / 3.0, 1.0 / 3.0),
            Handle::Bezier { influence, speed } => {
                let inf = (influence / 100.0).clamp(0.001, 1.0);
                let rise = if span.abs() < 1e-12 || dt <= 0.0 {
                    0.0
                } else {
                    speed * dt * inf / span
                };
                (inf, rise)
            }
        }
    };
    let (x1, y1) = side(out);
    let (inf_in, rise_in) = side(inn);
    CubicBezier::new(x1, y1, 1.0 - inf_in, 1.0 - rise_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    /// Valeurs de référence calculées par dichotomie à 200 itérations (Python, indépendant).
    fn check(c: CubicBezier, expected: [f64; 3], tol: f64) {
        for (x, e) in [0.25, 0.5, 0.75].into_iter().zip(expected) {
            let y = c.eval(x);
            assert!(close(y, e, tol), "{c:?} en {x} : {y}, attendu {e}");
        }
    }

    #[test]
    fn linear_is_identity() {
        for i in 0..=20 {
            let x = f64::from(i) / 20.0;
            assert!(close(CubicBezier::LINEAR.eval(x), x, 1e-12));
        }
    }

    #[test]
    fn easy_ease_33_reference() {
        // Easy Ease AE (33 %) = cubic-bezier(0.333, 0, 0.667, 1) (doc 03 §2).
        check(
            CubicBezier::new(1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0),
            [0.15625, 0.5, 0.84375],
            1e-12,
        );
    }

    #[test]
    fn easy_ease_80_reference() {
        // Easy Ease « pro » (80 %) = cubic-bezier(0.8, 0, 0.2, 1) (doc 03 §2).
        let c = CubicBezier::new(0.8, 0.0, 0.2, 1.0);
        check(c, [0.04764380306087652, 0.5, 0.9523561969391234], 1e-10);
    }

    #[test]
    fn snap_and_strong_in_reference() {
        let snap = CubicBezier::new(0.16, 1.0, 0.3, 1.0);
        check(
            snap,
            [0.8256223011579443, 0.9717791052635714, 0.9976770670744137],
            1e-10,
        );
        let strong_in = CubicBezier::new(0.7, 0.0, 0.84, 0.0);
        check(
            strong_in,
            [
                0.002322932925586324,
                0.028220894736428696,
                0.17437769884205576,
            ],
            1e-10,
        );
    }

    #[test]
    fn css_ease_reference() {
        let ease = CubicBezier::new(0.25, 0.1, 0.25, 1.0);
        check(
            ease,
            [0.40851059135539586, 0.802403387584857, 0.9604589783489741],
            1e-10,
        );
    }

    #[test]
    fn degenerate_curve_falls_back_to_bisection() {
        // x1 = 1, x2 = 0 : tangente horizontale en u = 0,5, Newton échoue.
        let c = CubicBezier::new(1.0, 0.0, 0.0, 1.0);
        assert!(close(c.eval(0.25), 0.029724605511925177, 1e-9));
        assert!(close(c.eval(0.75), 0.9702753944880748, 1e-9));
        assert!(close(c.eval(0.5), 0.5, 1e-4)); // point plat : précision limitée par la géométrie
    }

    #[test]
    fn symmetric_curves_are_point_symmetric() {
        let c = CubicBezier::new(0.6, 0.0, 0.4, 1.0);
        for i in 1..10 {
            let x = f64::from(i) / 10.0;
            assert!(close(c.eval(x) + c.eval(1.0 - x), 1.0, 1e-10));
        }
    }

    #[test]
    fn x_controls_are_clamped() {
        let c = CubicBezier::new(-0.5, 0.0, 1.7, 1.0);
        assert_eq!((c.x1, c.x2), (0.0, 1.0));
    }

    #[test]
    fn slope_of_linear_and_easy_ease() {
        assert!(close(CubicBezier::LINEAR.slope(0.3), 1.0, 1e-9));
        let e = CubicBezier::new(1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0);
        assert!(close(e.slope(0.0), 0.0, 1e-9)); // vitesse nulle aux keyframes
        assert!(close(e.slope(0.5), 1.5, 1e-9)); // smoothstep : pente max 1,5
    }

    #[test]
    fn ae_linear_handles_give_a_straight_line() {
        let c = ae_segment_curve(2.0, 50.0, Handle::Linear, Handle::Linear);
        for i in 0..=10 {
            let x = f64::from(i) / 10.0;
            assert!(close(c.eval(x), x, 1e-12));
        }
    }

    #[test]
    fn ae_easy_ease_handles_match_named_curve() {
        let h = Handle::Bezier {
            influence: 100.0 / 3.0,
            speed: 0.0,
        };
        let c = ae_segment_curve(1.7, -30.0, h, h);
        let e = CubicBezier::new(1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0);
        for i in 0..=10 {
            let x = f64::from(i) / 10.0;
            assert!(close(c.eval(x), e.eval(x), 1e-12));
        }
    }

    #[test]
    fn ae_segment_matches_value_space_formula() {
        // K0 (t = 2, v = 10) → K1 (t = 4, v = 110), sortie inf 50 % / 120 u/s,
        // entrée inf 25 % / −40 u/s. Référence : cubique AE en (temps, valeur), doc 03 §2.
        let (t0, v0, dt, span) = (2.0, 10.0, 2.0, 100.0);
        let c = ae_segment_curve(
            dt,
            span,
            Handle::Bezier {
                influence: 50.0,
                speed: 120.0,
            },
            Handle::Bezier {
                influence: 25.0,
                speed: -40.0,
            },
        );
        let expected = [64.26229717059167, 103.26770581750853, 119.75852350125862];
        for (t, e) in [2.5, 3.0, 3.5].into_iter().zip(expected) {
            let v = v0 + span * c.eval((t - t0) / dt);
            assert!(close(v, e, 1e-8), "t = {t} : {v}, attendu {e}");
        }
    }
}
