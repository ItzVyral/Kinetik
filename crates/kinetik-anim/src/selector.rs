//! Range Selector d'After Effects : influence (0–1, signée par Amount) de chaque caractère
//! (`docs/after-effects/02-texte-et-animators.md` §3), et générateur pseudo-aléatoire
//! déterministe partagé avec les presets.

use crate::text::CharInfo;
use crate::value_at;
use kinetik_core::{
    BasedOn, RangeSelector, Selector, SelectorMode, SelectorShape, SelectorUnits, Tempo,
};

/// Générateur `rng(seed)` de la référence (variante de mulberry32), bit à bit identique :
/// `reference/night-dancer-motion.js`.
#[derive(Debug, Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: i64) -> Self {
        // `seed |= 0` en JS : réduction modulo 2³² vers un entier 32 bits.
        Self(seed as u32)
    }

    /// Nombre dans [0, 1).
    pub fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    /// Premier tirage de `rng(seed)` : `rng(seed)()` en JS.
    pub fn once(seed: i64) -> f64 {
        Self::new(seed).next_f64()
    }

    /// Permutation de `0..n` (Fisher–Yates).
    pub fn permutation(&mut self, n: usize) -> Vec<usize> {
        let mut p: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = ((self.next_f64() * (i + 1) as f64) as usize).min(i);
            p.swap(i, j);
        }
        p
    }
}

/// Unité de sélection de chaque caractère (`None` : jamais sélectionné) et nombre d'unités.
fn units(chars: &[CharInfo], based_on: BasedOn) -> (Vec<Option<usize>>, usize) {
    match based_on {
        BasedOn::Characters => ((0..chars.len()).map(Some).collect(), chars.len()),
        BasedOn::CharactersExcludingSpaces => {
            let mut n = 0;
            let u = chars
                .iter()
                .map(|c| {
                    (!c.is_space).then(|| {
                        n += 1;
                        n - 1
                    })
                })
                .collect();
            (u, n)
        }
        BasedOn::Words => {
            let n = chars
                .iter()
                .filter(|c| !c.is_space)
                .map(|c| c.word + 1)
                .max()
                .unwrap_or(0);
            (
                chars
                    .iter()
                    .map(|c| (!c.is_space).then_some(c.word))
                    .collect(),
                n,
            )
        }
        BasedOn::Lines => {
            let n = chars.iter().map(|c| c.line + 1).max().unwrap_or(0);
            (chars.iter().map(|c| Some(c.line)).collect(), n)
        }
    }
}

/// Ease High / Ease Low : courbe de Hermite f(0)=0, f(1)=1 de pentes `1 − low` en 0 et
/// `1 − high` en 1 (−1–1). Les deux à 100 % donnent `smoothstep`, à 0 la droite identité ;
/// négatifs, la courbe se raidit aux extrémités. Monotone pour toutes les valeurs permises.
pub fn ease_high_low(v: f64, high: f64, low: f64) -> f64 {
    let (m0, m1) = (1.0 - low.clamp(-1.0, 1.0), 1.0 - high.clamp(-1.0, 1.0));
    let v = v.clamp(0.0, 1.0);
    m0 * v + (3.0 - 2.0 * m0 - m1) * v * v + (m0 + m1 - 2.0) * v * v * v
}

/// Forme d'une unité `[a, b]` (fractions du texte) dans la plage `[s, e]`, avant Amount.
pub fn shape_value(shape: SelectorShape, smoothness: f64, a: f64, b: f64, s: f64, e: f64) -> f64 {
    let c = (a + b) / 2.0;
    if shape == SelectorShape::Square {
        // Smoothness 100 % : part de l'unité couverte par la plage ; 0 % : tout ou rien
        // selon son centre.
        let cover = ((b.min(e) - a.max(s)).max(0.0) / (b - a).max(f64::EPSILON)).clamp(0.0, 1.0);
        let hard = if c >= s && c < e { 1.0 } else { 0.0 };
        let k = smoothness.clamp(0.0, 1.0);
        return hard + (cover - hard) * k;
    }
    let w = e - s;
    let u = if w > 0.0 {
        (c - s) / w
    } else if c >= s {
        f64::INFINITY
    } else {
        f64::NEG_INFINITY
    };
    match shape {
        // Les rampes se prolongent hors de la plage (sélection pleine après la fin pour
        // Ramp Up, avant le début pour Ramp Down), comme dans AE.
        SelectorShape::RampUp => u.clamp(0.0, 1.0),
        SelectorShape::RampDown => 1.0 - u.clamp(0.0, 1.0),
        _ if !(0.0..=1.0).contains(&u) => 0.0,
        SelectorShape::Triangle => 1.0 - (2.0 * u - 1.0).abs(),
        SelectorShape::Round => (1.0 - (2.0 * u - 1.0).powi(2)).max(0.0).sqrt(),
        SelectorShape::Smooth => u * u * (3.0 - 2.0 * u),
        SelectorShape::Square => 0.0,
    }
}

/// Influence d'un Range Selector pour chaque caractère, à l'instant `t`.
pub fn range_influence(
    sel: &RangeSelector,
    chars: &[CharInfo],
    t: f64,
    tempo: Option<&Tempo>,
) -> Vec<f64> {
    let (unit_of, n) = units(chars, sel.based_on);
    if n == 0 {
        return vec![0.0; chars.len()];
    }
    let nf = n as f64;
    let scale = match sel.units {
        SelectorUnits::Percentage => 100.0,
        SelectorUnits::Index => nf,
    };
    let offset = value_at(&sel.offset, t, tempo);
    let s = (value_at(&sel.start, t, tempo) + offset) / scale;
    let e = (value_at(&sel.end, t, tempo) + offset) / scale;
    let (s, e) = if s <= e { (s, e) } else { (e, s) };
    let amount = value_at(&sel.amount, t, tempo) / 100.0;
    let smooth = value_at(&sel.smoothness, t, tempo) / 100.0;
    let high = value_at(&sel.ease_high, t, tempo) / 100.0;
    let low = value_at(&sel.ease_low, t, tempo) / 100.0;
    let order = if sel.randomize {
        Rng::new(i64::from(sel.seed)).permutation(n)
    } else {
        (0..n).collect()
    };
    unit_of
        .iter()
        .map(|u| match u.and_then(|u| order.get(u)) {
            Some(&k) => {
                let v = shape_value(sel.shape, smooth, k as f64 / nf, (k + 1) as f64 / nf, s, e);
                amount * ease_high_low(v, high, low)
            }
            None => 0.0,
        })
        .collect()
}

/// Influence combinée des sélecteurs d'un animator (−1–1). Sans sélecteur, tout le texte est
/// sélectionné à 100 %. Un premier sélecteur en Subtract sélectionne le complément de sa plage.
pub fn selectors_influence(
    selectors: &[Selector],
    chars: &[CharInfo],
    t: f64,
    tempo: Option<&Tempo>,
) -> Vec<f64> {
    let mut acc: Option<Vec<f64>> = None;
    for sel in selectors {
        let Selector::Range(r) = sel;
        let v = range_influence(r, chars, t, tempo);
        acc = Some(match acc {
            None if r.mode == SelectorMode::Subtract => v.iter().map(|v| 1.0 - v).collect(),
            None => v,
            Some(a) => a
                .iter()
                .zip(&v)
                .map(|(&a, &v)| match r.mode {
                    SelectorMode::Add => a + v,
                    SelectorMode::Subtract => a - v,
                    SelectorMode::Intersect => a * v,
                    SelectorMode::Min => a.min(v),
                    SelectorMode::Max => a.max(v),
                    SelectorMode::Difference => (a - v).abs(),
                })
                .collect(),
        });
    }
    acc.map_or_else(
        || vec![1.0; chars.len()],
        |a| a.into_iter().map(|v| v.clamp(-1.0, 1.0)).collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetik_core::Property;

    fn chars(n: usize) -> Vec<CharInfo> {
        vec![CharInfo::default(); n]
    }

    fn close(a: &[f64], b: &[f64]) {
        assert_eq!(a.len(), b.len(), "{a:?} ≠ {b:?}");
        for (x, y) in a.iter().zip(b) {
            assert!((x - y).abs() < 1e-9, "{a:?} ≠ {b:?}");
        }
    }

    fn sel(start: f64, end: f64, shape: SelectorShape) -> RangeSelector {
        RangeSelector {
            start: Property::Static(start),
            end: Property::Static(end),
            shape,
            ..Default::default()
        }
    }

    #[test]
    fn rng_matches_reference_js() {
        // Valeurs de `rng(seed)` calculées avec node sur la fonction de la référence.
        let cases: [(i64, [f64; 3]); 5] = [
            (0, [0.266429208685, 0.000329745701, 0.223272027448]),
            (1, [0.627073940588, 0.002735721180, 0.527447039960]),
            (42, [0.601103751920, 0.448290558998, 0.852465793490]),
            (123456, [0.382333043497, 0.797262907494, 0.996530237375]),
            (-7, [0.433067334117, 0.325395767344, 0.544269500300]),
        ];
        for (seed, want) in cases {
            let mut r = Rng::new(seed);
            for w in want {
                assert!((r.next_f64() - w).abs() < 1e-11, "seed {seed}");
            }
        }
        assert!((Rng::once(42) - 0.601103751920).abs() < 1e-11);
        let mut p = Rng::new(3).permutation(10);
        p.sort_unstable();
        assert_eq!(p, (0..10).collect::<Vec<_>>());
    }

    /// §3 « Calcul de l'influence (Square) » : couverture de chaque unité par la plage.
    #[test]
    fn square_coverage() {
        let c = chars(4);
        close(
            &range_influence(&sel(0.0, 50.0, SelectorShape::Square), &c, 0.0, None),
            &[1.0, 1.0, 0.0, 0.0],
        );
        close(
            &range_influence(&sel(0.0, 37.5, SelectorShape::Square), &c, 0.0, None),
            &[1.0, 0.5, 0.0, 0.0],
        );
        // Start > End : la plage est triée.
        close(
            &range_influence(&sel(37.5, 0.0, SelectorShape::Square), &c, 0.0, None),
            &[1.0, 0.5, 0.0, 0.0],
        );
        // Offset décale la plage.
        let mut s = sel(0.0, 25.0, SelectorShape::Square);
        s.offset = Property::Static(50.0);
        close(&range_influence(&s, &c, 0.0, None), &[0.0, 0.0, 1.0, 0.0]);
        // Smoothness 0 : tout ou rien selon le centre.
        let mut s = sel(0.0, 40.0, SelectorShape::Square);
        s.smoothness = Property::Static(0.0);
        close(&range_influence(&s, &c, 0.0, None), &[1.0, 1.0, 0.0, 0.0]);
        // Amount négatif.
        let mut s = sel(0.0, 50.0, SelectorShape::Square);
        s.amount = Property::Static(-50.0);
        close(&range_influence(&s, &c, 0.0, None), &[-0.5, -0.5, 0.0, 0.0]);
    }

    /// §3 « Shape » : valeurs aux centres 1/8, 3/8, 5/8, 7/8 d'un texte de 4 caractères.
    #[test]
    fn shapes() {
        let c = chars(4);
        let f = |shape| range_influence(&sel(0.0, 100.0, shape), &c, 0.0, None);
        close(&f(SelectorShape::RampUp), &[0.125, 0.375, 0.625, 0.875]);
        close(&f(SelectorShape::RampDown), &[0.875, 0.625, 0.375, 0.125]);
        close(&f(SelectorShape::Triangle), &[0.25, 0.75, 0.75, 0.25]);
        let r = 0.4375f64.sqrt();
        let r2 = 0.9375f64.sqrt();
        close(&f(SelectorShape::Round), &[r, r2, r2, r]);
        close(
            &f(SelectorShape::Smooth),
            &[0.04296875, 0.31640625, 0.68359375, 0.95703125],
        );
        // Les rampes se prolongent hors de la plage ; les autres formes s'annulent.
        let g = |shape| range_influence(&sel(25.0, 75.0, shape), &c, 0.0, None);
        close(&g(SelectorShape::RampUp), &[0.0, 0.25, 0.75, 1.0]);
        close(&g(SelectorShape::RampDown), &[1.0, 0.75, 0.25, 0.0]);
        close(&g(SelectorShape::Triangle), &[0.0, 0.5, 0.5, 0.0]);
    }

    #[test]
    fn ease_high_and_low() {
        assert!((ease_high_low(0.5, 0.0, 0.0) - 0.5).abs() < 1e-12);
        assert!((ease_high_low(0.25, 1.0, 1.0) - 0.15625).abs() < 1e-12);
        // Ease Low 100 % : f(u) = 2u² − u³.
        assert!((ease_high_low(0.5, 0.0, 1.0) - 0.375).abs() < 1e-12);
        assert!((ease_high_low(0.5, 1.0, 0.0) - 0.625).abs() < 1e-12);
        for (h, l) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (0.3, -0.7)] {
            let mut prev = 0.0;
            for i in 1..=100 {
                let v = ease_high_low(f64::from(i) / 100.0, h, l);
                assert!(v >= prev - 1e-12, "non monotone ({h}, {l})");
                prev = v;
            }
            assert!((prev - 1.0).abs() < 1e-12);
        }
        let mut s = sel(0.0, 100.0, SelectorShape::RampUp);
        s.ease_low = Property::Static(100.0);
        close(
            &range_influence(&s, &chars(2), 0.0, None),
            &[ease_high_low(0.25, 0.0, 1.0), ease_high_low(0.75, 0.0, 1.0)],
        );
    }

    #[test]
    fn index_units_and_based_on() {
        let mut s = sel(1.0, 3.0, SelectorShape::Square);
        s.units = SelectorUnits::Index;
        close(
            &range_influence(&s, &chars(4), 0.0, None),
            &[0.0, 1.0, 1.0, 0.0],
        );
        // « ab cd » : sans les espaces, 4 unités ; en mots, 2 unités.
        let sp = |w, space| CharInfo {
            is_space: space,
            word: w,
            line: 0,
        };
        let text = [
            sp(0, false),
            sp(0, false),
            sp(0, true),
            sp(1, false),
            sp(1, false),
        ];
        let mut s = sel(0.0, 50.0, SelectorShape::Square);
        s.based_on = BasedOn::CharactersExcludingSpaces;
        close(
            &range_influence(&s, &text, 0.0, None),
            &[1.0, 1.0, 0.0, 0.0, 0.0],
        );
        s.based_on = BasedOn::Words;
        s.start = Property::Static(50.0);
        s.end = Property::Static(100.0);
        close(
            &range_influence(&s, &text, 0.0, None),
            &[0.0, 0.0, 0.0, 1.0, 1.0],
        );
        let lines = [
            CharInfo {
                line: 0,
                ..Default::default()
            },
            CharInfo {
                line: 1,
                ..Default::default()
            },
        ];
        s.based_on = BasedOn::Lines;
        close(&range_influence(&s, &lines, 0.0, None), &[0.0, 1.0]);
    }

    #[test]
    fn randomize_is_a_deterministic_permutation() {
        let mut s = sel(0.0, 25.0, SelectorShape::Square);
        s.randomize = true;
        s.seed = 7;
        let a = range_influence(&s, &chars(8), 0.0, None);
        assert_eq!(a, range_influence(&s, &chars(8), 0.0, None));
        assert!((a.iter().sum::<f64>() - 2.0).abs() < 1e-12);
        assert_ne!(
            a,
            range_influence(&sel(0.0, 25.0, SelectorShape::Square), &chars(8), 0.0, None)
        );
    }

    #[test]
    fn modes_combine_selectors() {
        let c = chars(4);
        let a = Selector::Range(sel(0.0, 50.0, SelectorShape::Square));
        let with = |mode, start, end| {
            let mut s = sel(start, end, SelectorShape::Square);
            s.mode = mode;
            Selector::Range(s)
        };
        close(&selectors_influence(&[], &c, 0.0, None), &[1.0; 4]);
        close(
            &selectors_influence(
                &[a.clone(), with(SelectorMode::Add, 25.0, 75.0)],
                &c,
                0.0,
                None,
            ),
            &[1.0, 1.0, 1.0, 0.0],
        );
        close(
            &selectors_influence(
                &[a.clone(), with(SelectorMode::Subtract, 25.0, 75.0)],
                &c,
                0.0,
                None,
            ),
            &[1.0, 0.0, -1.0, 0.0],
        );
        close(
            &selectors_influence(
                &[a.clone(), with(SelectorMode::Intersect, 25.0, 75.0)],
                &c,
                0.0,
                None,
            ),
            &[0.0, 1.0, 0.0, 0.0],
        );
        close(
            &selectors_influence(
                &[a.clone(), with(SelectorMode::Min, 25.0, 75.0)],
                &c,
                0.0,
                None,
            ),
            &[0.0, 1.0, 0.0, 0.0],
        );
        close(
            &selectors_influence(
                &[a.clone(), with(SelectorMode::Max, 25.0, 75.0)],
                &c,
                0.0,
                None,
            ),
            &[1.0, 1.0, 1.0, 0.0],
        );
        close(
            &selectors_influence(
                &[a, with(SelectorMode::Difference, 25.0, 75.0)],
                &c,
                0.0,
                None,
            ),
            &[1.0, 0.0, 1.0, 0.0],
        );
        // Un seul sélecteur en Subtract : complément de sa plage.
        close(
            &selectors_influence(&[with(SelectorMode::Subtract, 0.0, 50.0)], &c, 0.0, None),
            &[0.0, 0.0, 1.0, 1.0],
        );
    }
}
