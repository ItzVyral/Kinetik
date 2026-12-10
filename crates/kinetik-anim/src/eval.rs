//! Évaluation d'une [`Property`] à un instant donné (temps local du calque).
//!
//! Règles (cf. `docs/after-effects/01-concepts-fondamentaux.md` §3 et `03-graph-editor-easing.md`) :
//! - avant la première keyframe : sa valeur ; après la dernière : sa valeur ;
//! - segment `K0 → K1` : `Hold` (sortie de K0 ou entrée de K1) gèle `K0.v` jusqu'à `t1` exclu ;
//!   une courbe globale (`Named`, `CubicBezier`, `Spring`) en sortie de K0, sinon en entrée de K1,
//!   décrit tout le segment ; sinon les poignées `Linear`/`Bezier` forment la Bézier temporelle AE ;
//! - la valeur est `Animatable::lerp(K0.v, K1.v, progression)`.

use crate::bezier::{CubicBezier, Handle, ae_segment_curve};
use crate::{easing, spring};
use kinetik_core::{Animatable, Ease, Keyframe, Property, Tempo};

fn handle(e: &Ease) -> Handle {
    match *e {
        Ease::Bezier { influence, speed } => Handle::Bezier { influence, speed },
        _ => Handle::Linear,
    }
}

fn whole_segment(e: &Ease, x: f64) -> Option<f64> {
    match e {
        Ease::Named(f) => Some(easing::ease(*f, x)),
        Ease::CubicBezier(x1, y1, x2, y2) => Some(CubicBezier::new(*x1, *y1, *x2, *y2).eval(x)),
        Ease::Spring(p) => Some(spring::progress(p, x)),
        _ => None,
    }
}

/// Progression d'un segment à l'abscisse normalisée `x = (t − t0) / dt`, ou `None` si le segment
/// est tenu (Hold).
pub fn segment_progress<T: Animatable>(
    k0: &Keyframe<T>,
    k1: &Keyframe<T>,
    dt: f64,
    x: f64,
) -> Option<f64> {
    if k0.ease_out == Ease::Hold || k1.ease_in == Ease::Hold {
        return None;
    }
    if let Some(p) = whole_segment(&k0.ease_out, x).or_else(|| whole_segment(&k1.ease_in, x)) {
        return Some(p);
    }
    let span = T::span(&k0.v, &k1.v);
    Some(ae_segment_curve(dt, span, handle(&k0.ease_out), handle(&k1.ease_in)).eval(x))
}

/// Valeur des keyframes à l'instant local `t` (s). `keys` doit être trié (cf. `sort_keys`).
/// `None` si `keys` est vide.
pub fn keys_value_at<T: Animatable>(
    keys: &[Keyframe<T>],
    t: f64,
    tempo: Option<&Tempo>,
) -> Option<T> {
    let first = keys.first()?;
    let last = keys.last()?;
    if t <= first.time(tempo) {
        return Some(first.v.clone());
    }
    if t >= last.time(tempo) {
        return Some(last.v.clone());
    }
    // Premier indice dont le temps est > t : le segment est [i − 1, i].
    let i = keys.partition_point(|k| k.time(tempo) <= t);
    let (k0, k1) = (&keys[i - 1], &keys[i]);
    let (t0, t1) = (k0.time(tempo), k1.time(tempo));
    let dt = t1 - t0;
    if dt <= 0.0 {
        return Some(k1.v.clone());
    }
    let x = (t - t0) / dt;
    Some(match segment_progress(k0, k1, dt, x) {
        None => k0.v.clone(),
        Some(u) => T::lerp(&k0.v, &k1.v, u),
    })
}

/// Valeur d'une propriété à l'instant local `t` (s). Une propriété animée sans keyframe vaut
/// `T::default()`.
pub fn value_at<T: Animatable + Default>(prop: &Property<T>, t: f64, tempo: Option<&Tempo>) -> T {
    match prop {
        Property::Static(v) => v.clone(),
        Property::Animated(keys) => keys_value_at(keys, t, tempo).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;
    use kinetik_core::{Color, EasingFn, SpringParams};

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    fn anim(keys: Vec<Keyframe<f64>>) -> Property<f64> {
        Property::Animated(keys)
    }

    #[test]
    fn static_and_empty_properties() {
        assert_eq!(value_at(&Property::Static(4.0), 123.0, None), 4.0);
        assert_eq!(value_at(&Property::<f64>::Animated(vec![]), 1.0, None), 0.0);
    }

    #[test]
    fn single_key_is_constant() {
        let p = anim(vec![Keyframe::at(1.0, 7.0)]);
        for t in [-5.0, 1.0, 9.0] {
            assert_eq!(value_at(&p, t, None), 7.0);
        }
    }

    #[test]
    fn linear_interpolation_and_clamping() {
        let p = anim(vec![Keyframe::at(1.0, 0.0), Keyframe::at(3.0, 100.0)]);
        assert_eq!(value_at(&p, 0.0, None), 0.0);
        assert_eq!(value_at(&p, 1.0, None), 0.0);
        assert!(close(value_at(&p, 1.5, None), 25.0, 1e-9));
        assert!(close(value_at(&p, 2.0, None), 50.0, 1e-9));
        assert_eq!(value_at(&p, 3.0, None), 100.0);
        assert_eq!(value_at(&p, 10.0, None), 100.0);
    }

    #[test]
    fn multiple_segments() {
        let p = anim(vec![
            Keyframe::at(0.0, 0.0),
            Keyframe::at(1.0, 10.0),
            Keyframe::at(2.0, -10.0),
        ]);
        assert!(close(value_at(&p, 0.5, None), 5.0, 1e-9));
        assert_eq!(value_at(&p, 1.0, None), 10.0);
        assert!(close(value_at(&p, 1.5, None), 0.0, 1e-9));
    }

    #[test]
    fn hold_property() {
        // Hold en sortie : marche d'escalier (doc 01 §3).
        let p = anim(vec![
            Keyframe::at(0.0, 1.0).ease_out(Ease::Hold),
            Keyframe::at(1.0, 2.0).ease_out(Ease::Hold),
            Keyframe::at(2.0, 3.0),
        ]);
        assert_eq!(value_at(&p, 0.0, None), 1.0);
        assert_eq!(value_at(&p, 0.999, None), 1.0);
        assert_eq!(value_at(&p, 1.0, None), 2.0);
        assert_eq!(value_at(&p, 1.5, None), 2.0);
        assert_eq!(value_at(&p, 2.0, None), 3.0);
        // Hold en entrée de la clé suivante : même effet.
        let q = anim(vec![
            Keyframe::at(0.0, 1.0),
            Keyframe::at(1.0, 2.0).ease_in(Ease::Hold),
        ]);
        assert_eq!(value_at(&q, 0.5, None), 1.0);
    }

    #[test]
    fn easy_ease_33() {
        // Easy Ease F9 (influence 33,33 %, vitesse 0) = cubic-bezier(1/3, 0, 2/3, 1) = smoothstep.
        let p = anim(vec![
            Keyframe::at(0.0, 0.0).ease(Ease::easy_ease()),
            Keyframe::at(2.0, 100.0).ease(Ease::easy_ease()),
        ]);
        assert!(close(value_at(&p, 0.5, None), 15.625, 1e-9));
        assert!(close(value_at(&p, 1.0, None), 50.0, 1e-9));
        assert!(close(value_at(&p, 1.5, None), 84.375, 1e-9));
    }

    #[test]
    fn easy_ease_80() {
        // Easy Ease « pro » (80 %) = cubic-bezier(0.8, 0, 0.2, 1) (doc 03 §2).
        let p = anim(vec![
            Keyframe::at(0.0, 0.0).ease(Ease::easy_ease_pro()),
            Keyframe::at(1.0, 1.0).ease(Ease::easy_ease_pro()),
        ]);
        assert!(close(
            value_at(&p, 0.25, None),
            0.047_643_803_060_876_52,
            1e-10
        ));
        assert!(close(value_at(&p, 0.5, None), 0.5, 1e-10));
        assert!(close(
            value_at(&p, 0.75, None),
            0.952_356_196_939_123_4,
            1e-10
        ));
    }

    #[test]
    fn easy_ease_is_independent_of_value_and_duration() {
        let a = anim(vec![
            Keyframe::at(0.0, 0.0).ease(Ease::easy_ease()),
            Keyframe::at(1.0, 1.0).ease(Ease::easy_ease()),
        ]);
        let b = anim(vec![
            Keyframe::at(10.0, 500.0).ease(Ease::easy_ease()),
            Keyframe::at(14.0, 100.0).ease(Ease::easy_ease()),
        ]);
        for i in 0..=10 {
            let u = f64::from(i) / 10.0;
            let ua = value_at(&a, u, None);
            let ub = (value_at(&b, 10.0 + 4.0 * u, None) - 500.0) / -400.0;
            assert!(close(ua, ub, 1e-9));
        }
    }

    #[test]
    fn bezier_speed_creates_overshoot() {
        // Vitesse non nulle en entrée de K1 : la valeur dépasse avant de revenir (doc 03 §2).
        let p = anim(vec![
            Keyframe::at(2.0, 10.0).ease_out(Ease::Bezier {
                influence: 50.0,
                speed: 120.0,
            }),
            Keyframe::at(4.0, 110.0).ease_in(Ease::Bezier {
                influence: 25.0,
                speed: -40.0,
            }),
        ]);
        assert!(close(value_at(&p, 2.5, None), 64.262_297_170_591_67, 1e-8));
        assert!(close(value_at(&p, 3.5, None), 119.758_523_501_258_62, 1e-8));
    }

    #[test]
    fn named_ease_out_rules_the_segment() {
        let p = anim(vec![
            Keyframe::at(0.0, 0.0).ease_out(Ease::Named(EasingFn::OutExpo)),
            Keyframe::at(1.0, 100.0).ease_in(Ease::Named(EasingFn::InCubic)),
        ]);
        let expected = 100.0 * easing::ease(EasingFn::OutExpo, 0.25);
        assert!(close(value_at(&p, 0.25, None), expected, 1e-9));
    }

    #[test]
    fn named_ease_in_used_when_out_is_a_handle() {
        let p = anim(vec![
            Keyframe::at(0.0, 0.0),
            Keyframe::at(1.0, 100.0).ease_in(Ease::Named(EasingFn::InCubic)),
        ]);
        assert!(close(value_at(&p, 0.5, None), 12.5, 1e-9));
    }

    #[test]
    fn reference_kf_semantics() {
        // `kf` de la référence : chaque clé porte la courbe du segment qui ARRIVE sur elle.
        // [[0, 820], [1.0, 1060, inOutCubic], [2.0, 1170, lin]] (scène A, caméra x).
        let tempo = Tempo::new(117.0, 0.0, 4);
        let p = anim(vec![
            Keyframe::at_beats(0.0, 820.0),
            Keyframe::at_beats(1.0, 1060.0).ease_in(Ease::Named(EasingFn::InOutCubic)),
            Keyframe::at_beats(2.0, 1170.0).ease_in(Ease::Named(EasingFn::Linear)),
        ]);
        let b = 60.0 / 117.0;
        let js = |lt: f64| -> f64 {
            // Traduction directe du kf() de la référence pour lt ∈ [0, 2].
            if lt <= 1.0 {
                820.0 + 240.0 * easing::ease(EasingFn::InOutCubic, lt)
            } else {
                1060.0 + 110.0 * (lt - 1.0)
            }
        };
        for lt in [0.0, 0.3, 0.5, 0.9, 1.0, 1.4, 2.0] {
            assert!(
                close(value_at(&p, lt * b, Some(&tempo)), js(lt), 1e-9),
                "beat {lt}"
            );
        }
    }

    #[test]
    fn css_cubic_bezier_segment() {
        let p = anim(vec![
            Keyframe::at(0.0, 0.0).ease_out(Ease::CubicBezier(0.25, 0.1, 0.25, 1.0)),
            Keyframe::at(1.0, 1.0),
        ]);
        assert!(close(value_at(&p, 0.5, None), 0.802_403_387_584_857, 1e-10));
    }

    #[test]
    fn spring_segment_is_continuous() {
        let p = anim(vec![
            Keyframe::at(0.0, 0.0).ease_out(Ease::Spring(SpringParams::default())),
            Keyframe::at(1.0, 100.0),
        ]);
        assert_eq!(value_at(&p, 0.0, None), 0.0);
        assert_eq!(value_at(&p, 1.0, None), 100.0);
        assert!((value_at(&p, 0.9999, None) - 100.0).abs() < 0.1);
        let peak = (1..100)
            .map(|i| value_at(&p, f64::from(i) / 100.0, None))
            .fold(0.0, f64::max);
        assert!(peak > 100.0, "le ressort doit dépasser la cible");
    }

    #[test]
    fn beats_keys_follow_tempo_changes() {
        let p = anim(vec![
            Keyframe::at_beats(0.0, 0.0),
            Keyframe::at_beats(4.0, 100.0),
        ]);
        let slow = Tempo::new(60.0, 0.0, 4);
        let fast = Tempo::new(120.0, 0.0, 4);
        assert!(close(value_at(&p, 2.0, Some(&slow)), 50.0, 1e-9));
        assert!(close(value_at(&p, 1.0, Some(&fast)), 50.0, 1e-9));
        assert_eq!(value_at(&p, 2.0, Some(&fast)), 100.0);
    }

    #[test]
    fn coincident_keys_jump() {
        let p = anim(vec![
            Keyframe::at(0.0, 0.0),
            Keyframe::at(1.0, 5.0),
            Keyframe::at(1.0, 9.0),
            Keyframe::at(2.0, 9.0),
        ]);
        assert!(close(value_at(&p, 0.5, None), 2.5, 1e-9));
        assert_eq!(value_at(&p, 1.0, None), 9.0);
    }

    #[test]
    fn vector_and_color_properties() {
        let p = Property::Animated(vec![
            Keyframe::at(0.0, DVec2::new(0.0, 0.0)).ease(Ease::easy_ease()),
            Keyframe::at(1.0, DVec2::new(30.0, 40.0)).ease(Ease::easy_ease()),
        ]);
        let v = value_at(&p, 0.5, None);
        assert!(close(v.x, 15.0, 1e-9) && close(v.y, 20.0, 1e-9));

        // Vitesse en unités/s le long du vecteur : 50 u/s sur 50 u en 1 s ≈ linéaire au départ.
        let q = Property::Animated(vec![
            Keyframe::at(0.0, DVec2::ZERO).ease_out(Ease::Bezier {
                influence: 100.0 / 3.0,
                speed: 50.0,
            }),
            Keyframe::at(1.0, DVec2::new(30.0, 40.0)),
        ]);
        let early = value_at(&q, 0.01, None).length();
        assert!(close(early, 0.5, 0.02), "{early}");

        let c = Property::Animated(vec![
            Keyframe::at(0.0, Color::BLACK),
            Keyframe::at(1.0, Color::WHITE),
        ]);
        assert_eq!(value_at(&c, 0.5, None), Color::linear(0.5, 0.5, 0.5, 1.0));
    }
}

/// Instant du contenu (média ou précomp) d'un calque au temps de calque `local_t` : le
/// remappage temporel s'il existe (Time Remap d'AE, valeur en secondes de contenu), sinon le
/// temps de calque lui-même.
pub fn content_time(
    layer: &kinetik_core::Layer,
    local_t: f64,
    tempo: Option<&kinetik_core::Tempo>,
) -> f64 {
    match &layer.time_remap {
        Some(remap) => value_at(remap, local_t, tempo),
        None => local_t,
    }
}

#[cfg(test)]
mod content_time_tests {
    use super::*;
    use kinetik_core::{Keyframe, Layer, LayerKind, Property, Tempo};

    /// Ralenti ×0,5 puis arrêt sur image : le contenu suit la courbe, le calque non.
    #[test]
    fn time_remap_drives_content() {
        let mut l = Layer::new("clip", LayerKind::Footage("c".into()));
        assert_eq!(content_time(&l, 1.25, None), 1.25);
        l.time_remap = Some(Property::Animated(vec![
            Keyframe::at(0.0, 0.0),
            Keyframe::at(2.0, 1.0),
            Keyframe::at(3.0, 1.0),
        ]));
        assert!((content_time(&l, 1.0, None) - 0.5).abs() < 1e-9);
        assert!((content_time(&l, 2.5, None) - 1.0).abs() < 1e-9);
        // Keyframes en temps musicaux : à 120 BPM, le temps 4 tombe à 2 s.
        let tempo = Tempo::new(120.0, 0.0, 4);
        let mut k = Keyframe::at(0.0, 0.0);
        k.t = None;
        k.t_beats = Some(4.0);
        k.v = 3.0;
        l.time_remap = Some(Property::Animated(vec![Keyframe::at(0.0, 0.0), k]));
        assert!((content_time(&l, 1.0, Some(&tempo)) - 1.5).abs() < 1e-9);
    }
}
