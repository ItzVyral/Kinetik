//! Easings analytiques nommés.
//!
//! Implémente `docs/after-effects/03-graph-editor-easing.md` §3, avec les formules **exactes**
//! de `reference/night-dancer-motion.js` (objet `E`), qui font foi pour les timings de référence.

use kinetik_core::EasingFn;

const C1: f64 = 1.701_58;
const C1_STRONG: f64 = 2.4;

pub fn out_back(u: f64, c1: f64) -> f64 {
    let c3 = c1 + 1.0;
    1.0 + c3 * (u - 1.0).powi(3) + c1 * (u - 1.0).powi(2)
}

fn out_quart(u: f64) -> f64 {
    1.0 - (1.0 - u).powi(4)
}

fn in_out_pow(u: f64, n: i32) -> f64 {
    if u < 0.5 {
        2f64.powi(n - 1) * u.powi(n)
    } else {
        1.0 - (-2.0 * u + 2.0).powi(n) / 2.0
    }
}

/// Évalue un easing nommé. `u` est borné à [0, 1] ; les extrémités valent **exactement** 0 et 1
/// (la sortie peut dépasser 1 entre les deux : `OutBack`, `OutElastic`).
pub fn ease(f: EasingFn, u: f64) -> f64 {
    if u.is_nan() || u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    match f {
        EasingFn::Linear => u,
        EasingFn::InCubic => u * u * u,
        EasingFn::OutCubic => 1.0 - (1.0 - u).powi(3),
        EasingFn::InOutCubic => in_out_pow(u, 3),
        EasingFn::OutQuart => out_quart(u),
        EasingFn::InOutQuart => in_out_pow(u, 4),
        EasingFn::OutQuint => 1.0 - (1.0 - u).powi(5),
        EasingFn::InOutQuint => in_out_pow(u, 5),
        EasingFn::InExpo => 2f64.powf(10.0 * u - 10.0),
        EasingFn::OutExpo => 1.0 - 2f64.powf(-10.0 * u),
        EasingFn::InOutExpo => {
            if u < 0.5 {
                2f64.powf(20.0 * u - 10.0) / 2.0
            } else {
                (2.0 - 2f64.powf(-20.0 * u + 10.0)) / 2.0
            }
        }
        EasingFn::OutBack => out_back(u, C1),
        EasingFn::OutBackStrong => out_back(u, C1_STRONG),
        EasingFn::OutElastic => {
            2f64.powf(-9.0 * u) * ((u * 8.0 - 0.75) * (2.0 * std::f64::consts::PI) / 3.0).sin()
                + 1.0
        }
        EasingFn::Snap => out_quart(u.powf(1.35)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Valeurs de référence aux points u = 0, .25, .5, .75, 1, calculées en exécutant l'objet `E`
    /// de `reference/night-dancer-motion.js` sous Node (sauf extrémités, forcées à 0 et 1).
    const REFERENCE: [(EasingFn, [f64; 5]); 15] = [
        (EasingFn::Linear, [0.0, 0.25, 0.5, 0.75, 1.0]),
        (EasingFn::InCubic, [0.0, 0.015625, 0.125, 0.421875, 1.0]),
        (EasingFn::OutCubic, [0.0, 0.578125, 0.875, 0.984375, 1.0]),
        (EasingFn::InOutCubic, [0.0, 0.0625, 0.5, 0.9375, 1.0]),
        (
            EasingFn::OutQuart,
            [0.0, 0.68359375, 0.9375, 0.99609375, 1.0],
        ),
        (EasingFn::InOutQuart, [0.0, 0.03125, 0.5, 0.96875, 1.0]),
        (
            EasingFn::OutQuint,
            [0.0, 0.7626953125, 0.96875, 0.9990234375, 1.0],
        ),
        (EasingFn::InOutQuint, [0.0, 0.015625, 0.5, 0.984375, 1.0]),
        (
            EasingFn::InExpo,
            [0.0, 0.005524271728019903, 0.03125, 0.1767766952966369, 1.0],
        ),
        (
            EasingFn::OutExpo,
            [0.0, 0.8232233047033631, 0.96875, 0.99447572827198, 1.0],
        ),
        (EasingFn::InOutExpo, [0.0, 0.015625, 0.5, 0.984375, 1.0]),
        (
            EasingFn::OutBack,
            [0.0, 0.8174096875000002, 1.0876975, 1.0641365625, 1.0],
        ),
        (
            EasingFn::OutBackStrong,
            [0.0, 0.9156249999999999, 1.1749999999999998, 1.096875, 1.0],
        ),
        (
            EasingFn::OutElastic,
            [
                0.0,
                1.1051120519067144,
                1.0220970869120796,
                0.9907093194140413,
                1.0,
            ],
        ),
        (
            EasingFn::Snap,
            [
                0.0,
                0.48749153118622,
                0.8636108966643006,
                0.9892710909103095,
                1.0,
            ],
        ),
    ];

    fn check(f: EasingFn) {
        let (_, expected) = REFERENCE.iter().find(|(g, _)| *g == f).unwrap();
        for (i, u) in [0.0, 0.25, 0.5, 0.75, 1.0].into_iter().enumerate() {
            let got = ease(f, u);
            assert!(
                (got - expected[i]).abs() < 1e-12,
                "{f:?}({u}) = {got}, attendu {}",
                expected[i]
            );
        }
    }

    #[test]
    fn reference_table_is_complete() {
        assert_eq!(REFERENCE.len(), EasingFn::ALL.len());
        for f in EasingFn::ALL {
            assert!(REFERENCE.iter().any(|(g, _)| *g == f), "{f:?} absent");
        }
    }

    #[test]
    fn reference_linear() {
        check(EasingFn::Linear);
    }

    #[test]
    fn reference_in_cubic() {
        check(EasingFn::InCubic);
    }

    #[test]
    fn reference_out_cubic() {
        check(EasingFn::OutCubic);
    }

    #[test]
    fn reference_in_out_cubic() {
        check(EasingFn::InOutCubic);
    }

    #[test]
    fn reference_out_quart() {
        check(EasingFn::OutQuart);
    }

    #[test]
    fn reference_in_out_quart() {
        check(EasingFn::InOutQuart);
    }

    #[test]
    fn reference_out_quint() {
        check(EasingFn::OutQuint);
    }

    #[test]
    fn reference_in_out_quint() {
        check(EasingFn::InOutQuint);
    }

    #[test]
    fn reference_in_expo() {
        check(EasingFn::InExpo);
    }

    #[test]
    fn reference_out_expo() {
        check(EasingFn::OutExpo);
    }

    #[test]
    fn reference_in_out_expo() {
        check(EasingFn::InOutExpo);
    }

    #[test]
    fn reference_out_back() {
        check(EasingFn::OutBack);
    }

    #[test]
    fn reference_out_back_strong() {
        check(EasingFn::OutBackStrong);
    }

    #[test]
    fn reference_out_elastic() {
        check(EasingFn::OutElastic);
    }

    #[test]
    fn reference_snap() {
        check(EasingFn::Snap);
    }

    #[test]
    fn endpoints_are_exact_and_input_is_clamped() {
        for f in EasingFn::ALL {
            assert_eq!(ease(f, 0.0), 0.0, "{f:?}");
            assert_eq!(ease(f, 1.0), 1.0, "{f:?}");
            assert_eq!(ease(f, -3.0), 0.0, "{f:?}");
            assert_eq!(ease(f, 7.0), 1.0, "{f:?}");
            assert_eq!(ease(f, f64::NAN), 0.0, "{f:?}");
        }
    }

    #[test]
    fn monotonic_easings_stay_in_unit_range() {
        let overshooting = [
            EasingFn::OutBack,
            EasingFn::OutBackStrong,
            EasingFn::OutElastic,
        ];
        for f in EasingFn::ALL
            .into_iter()
            .filter(|f| !overshooting.contains(f))
        {
            let mut prev = 0.0;
            for i in 0..=1000 {
                let v = ease(f, f64::from(i) / 1000.0);
                assert!(
                    (0.0..=1.0).contains(&v) && v >= prev,
                    "{f:?} non monotone en {i}"
                );
                prev = v;
            }
        }
    }

    #[test]
    fn out_back_overshoot_peaks() {
        // Pic de outBack : u* = 1 - 2c1/(3c3) ; valeur connue ≈ 1,1 (10 % de dépassement).
        let peak = (0..=10_000)
            .map(|i| ease(EasingFn::OutBack, f64::from(i) / 1e4))
            .fold(0.0, f64::max);
        assert!((peak - 1.0996).abs() < 1e-3, "{peak}");
        let strong = (0..=10_000)
            .map(|i| ease(EasingFn::OutBackStrong, f64::from(i) / 1e4))
            .fold(0.0, f64::max);
        assert!(strong > peak);
    }
}
