//! Transitions calées sur le temps (phase 17) : posées sur une coupe (un calque finit, un autre
//! commence au même instant), elles durent ½ ou 1 temps, à cheval sur la coupe. Les keyframes
//! sont en temps musicaux : la transition reste calée si le BPM change.
//!
//! - Zoom, whip pan, spin : le calque sortant accélère (InExpo) jusqu'à la coupe, l'entrant
//!   arrive en décélérant (OutExpo), avec flou de mouvement. Au whip pan, les deux plans sont
//!   côte à côte et glissent ensemble (le sortant est prolongé d'un demi-temps).
//! - Flash : solide blanc dont l'opacité culmine sur la coupe.
//! - Glitch : calque d'effets (aberration chromatique et déplacement turbulent par à-coups).
//! - Fondu lumineux : le sortant se surexpose jusqu'à la coupe, l'entrant revient de la
//!   surexposition.
//! - Encre, formes : l'entrant apparaît à travers une tache d'encre (ou un carré tournant) qui
//!   grandit, cache alpha au-dessus de lui ; le sortant est prolongé sous lui.

use crate::edit::{self, insert_layer};
use glam::DVec2;
use kinetik_anim::value_at;
use kinetik_core::{
    Composition, Ease, EasingFn, Effect, Keyframe, Layer, LayerKind, MatteMode, Property,
    ShapeGroup, ShapeItem, ShapeLayer, Tempo, TrackMatte,
};

/// Transitions disponibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Zoom,
    WhipPan,
    Spin,
    Flash,
    Glitch,
    LumaFade,
    Ink,
    Shapes,
}

impl Transition {
    pub const ALL: [Transition; 8] = [
        Transition::Zoom,
        Transition::WhipPan,
        Transition::Spin,
        Transition::Flash,
        Transition::Glitch,
        Transition::LumaFade,
        Transition::Ink,
        Transition::Shapes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Transition::Zoom => "Zoom",
            Transition::WhipPan => "Whip pan",
            Transition::Spin => "Spin",
            Transition::Flash => "Flash",
            Transition::Glitch => "Glitch",
            Transition::LumaFade => "Fondu lumineux",
            Transition::Ink => "Encre",
            Transition::Shapes => "Formes",
        }
    }
}

/// Calque qui compte dans un montage (ni audio, ni caméra, ni nul).
fn visual(l: &Layer) -> bool {
    !matches!(
        l.kind,
        LayerKind::Audio(_) | LayerKind::Camera(_) | LayerKind::Null
    )
}

/// Coupe autour du calque `i` : (sortant, entrant, instant). D'abord la fin de `i` (un calque
/// y commence), sinon son début (un calque y finit) ; à une demi-image près, le calque le plus
/// proche dans la pile l'emporte.
pub fn find_cut(comp: &Composition, i: usize) -> Option<(usize, usize, f64)> {
    let tempo = comp.tempo;
    let tempo = tempo.as_ref();
    let tol = 0.5 / comp.fps.fps().max(1.0);
    let l = comp.layers.get(i)?;
    let nearest = |t: f64, starts: bool| {
        comp.layers
            .iter()
            .enumerate()
            .filter(|&(j, o)| {
                j != i && visual(o) && {
                    let at = if starts {
                        o.in_time(tempo)
                    } else {
                        o.out_time(tempo, comp.duration)
                    };
                    (at - t).abs() < tol
                }
            })
            .min_by_key(|&(j, _)| j.abs_diff(i))
            .map(|(j, _)| j)
    };
    let out = l.out_time(tempo, comp.duration);
    if let Some(b) = nearest(out, true) {
        return Some((i, b, out));
    }
    let inn = l.in_time(tempo);
    nearest(inn, false).map(|a| (a, i, inn))
}

/// Keyframe au temps de calque `t` (en beats avec un tempo), courbe de sortie `ease`.
fn key<T>(t: f64, v: T, ease: Option<Ease>, tempo: Option<&Tempo>) -> Keyframe<T> {
    let mut k = Keyframe::at(t, v);
    crate::props::set_key_time(&mut k, t, tempo);
    if let Some(e) = ease {
        k.ease_out = e;
    }
    k
}

/// Remplace la plage des clés `keys` (triées) de `prop` par celles-ci.
fn put_keys<T: Clone>(prop: &mut Property<T>, keys: Vec<Keyframe<T>>, tempo: Option<&Tempo>) {
    let (Some(lo), Some(hi)) = (
        keys.first().map(|k| k.time(tempo)),
        keys.last().map(|k| k.time(tempo)),
    ) else {
        return;
    };
    match prop {
        Property::Static(_) => *prop = Property::Animated(keys),
        Property::Animated(old) => {
            old.retain(|k| {
                let t = k.time(tempo);
                t < lo - 1e-6 || t > hi + 1e-6
            });
            old.extend(keys);
            old.sort_by(|a, b| a.time(tempo).total_cmp(&b.time(tempo)));
        }
    }
}

/// Animation d'une propriété d'un calque entre deux temps de comp `from_t` et `to_t` : valeur
/// au repos à une extrémité (la fin si `rest_at_end`), `moved(repos)` à l'autre, courbe `ease`.
#[allow(clippy::too_many_arguments, reason = "description d'un segment")]
fn segment<T: kinetik_core::Animatable + Default>(
    layer: &Layer,
    prop: fn(&Layer) -> &Property<T>,
    from_t: f64,
    to_t: f64,
    rest_at_end: bool,
    moved: impl Fn(T) -> T,
    ease: EasingFn,
    tempo: Option<&Tempo>,
) -> Vec<Keyframe<T>> {
    let (a, b) = (
        layer.local_time(from_t, tempo),
        layer.local_time(to_t, tempo),
    );
    let rest_local = if rest_at_end { b } else { a };
    let rest = value_at(prop(layer), rest_local, tempo);
    let (va, vb) = if rest_at_end {
        (moved(rest.clone()), rest)
    } else {
        (rest.clone(), moved(rest))
    };
    vec![
        key(a, va, Some(Ease::Named(ease)), tempo),
        key(b, vb, None, tempo),
    ]
}

/// Pose la transition `tr` sur la coupe (`a` sortant, `b` entrant, à `cut`), sur `beats`
/// temps (½ ou 1 ; 0,5 s par temps sans tempo). Renvoie l'indice du calque à sélectionner.
pub fn apply(
    comp: &mut Composition,
    tr: Transition,
    (a, b, cut): (usize, usize, f64),
    beats: f64,
) -> Option<usize> {
    let tempo = comp.tempo;
    let tp = tempo.as_ref();
    let p = tempo.map_or(0.5, |t| t.beat_duration());
    let half = beats * p / 2.0;
    let (w, h) = (f64::from(comp.size.0), f64::from(comp.size.1));
    let dur = comp.duration;
    let (t0, t1) = (cut - half, cut + half);
    comp.layers.get(a)?;
    comp.layers.get(b)?;
    let motion = matches!(
        tr,
        Transition::Zoom | Transition::WhipPan | Transition::Spin
    );
    if motion {
        comp.motion_blur.enabled = true;
    }
    fn scale(l: &Layer) -> &Property<DVec2> {
        &l.transform.scale
    }
    fn position(l: &Layer) -> &Property<DVec2> {
        &l.transform.position
    }
    fn rotation(l: &Layer) -> &Property<f64> {
        &l.transform.rotation
    }
    match tr {
        Transition::Zoom | Transition::WhipPan | Transition::Spin => {
            let (la, lb) = (comp.layers[a].clone(), comp.layers[b].clone());
            let (out_s, in_s) = match tr {
                Transition::Zoom => (
                    segment(
                        &la,
                        scale,
                        t0,
                        cut,
                        false,
                        |s| s * 4.0,
                        EasingFn::InExpo,
                        tp,
                    ),
                    segment(
                        &lb,
                        scale,
                        cut,
                        t1,
                        true,
                        |s| s * 4.0,
                        EasingFn::OutExpo,
                        tp,
                    ),
                ),
                Transition::Spin => (
                    segment(
                        &la,
                        scale,
                        t0,
                        cut,
                        false,
                        |s| s * 1.6,
                        EasingFn::InExpo,
                        tp,
                    ),
                    segment(
                        &lb,
                        scale,
                        cut,
                        t1,
                        true,
                        |s| s * 1.6,
                        EasingFn::OutExpo,
                        tp,
                    ),
                ),
                _ => (Vec::new(), Vec::new()),
            };
            // Whip pan : les deux plans côte à côte, comme une même image que la caméra
            // balaie ; le sortant, prolongé d'un demi-temps, glisse avec l'entrant.
            let shove = DVec2::new(w / 2.0, 0.0);
            let (out_p, in_p) = if tr == Transition::WhipPan {
                let mut out = segment(
                    &la,
                    position,
                    t0,
                    cut,
                    false,
                    |v| v - shove,
                    EasingFn::InExpo,
                    tp,
                );
                let rest = out.first().map(|k| k.v);
                if let Some(rest) = rest {
                    let end = la.local_time(t1, tp);
                    if let Some(k) = out.last_mut() {
                        k.ease_out = Ease::Named(EasingFn::OutExpo);
                    }
                    out.push(key(end, rest - shove * 2.0, None, tp));
                }
                (
                    out,
                    segment(
                        &lb,
                        position,
                        cut,
                        t1,
                        true,
                        |v| v + shove,
                        EasingFn::OutExpo,
                        tp,
                    ),
                )
            } else {
                (Vec::new(), Vec::new())
            };
            if tr == Transition::WhipPan {
                edit::trim_out(&mut comp.layers[a], t1, tp);
            }
            let (out_r, in_r) = if tr == Transition::Spin {
                (
                    segment(
                        &la,
                        rotation,
                        t0,
                        cut,
                        false,
                        |r| r + 180.0,
                        EasingFn::InExpo,
                        tp,
                    ),
                    segment(
                        &lb,
                        rotation,
                        cut,
                        t1,
                        true,
                        |r| r - 180.0,
                        EasingFn::OutExpo,
                        tp,
                    ),
                )
            } else {
                (Vec::new(), Vec::new())
            };
            for (i, s, pos, r) in [(a, out_s, out_p, out_r), (b, in_s, in_p, in_r)] {
                let l = &mut comp.layers[i];
                l.switches.motion_blur = true;
                put_keys(&mut l.transform.scale, s, tp);
                put_keys(&mut l.transform.position, pos, tp);
                put_keys(&mut l.transform.rotation, r, tp);
            }
            Some(b)
        }
        Transition::Flash => {
            let mut flash = edit::solid_layer(kinetik_core::Color::WHITE);
            flash.name = "Flash".into();
            edit::trim_in(&mut flash, t0, tp);
            edit::trim_out(&mut flash, t1, tp);
            // Solide : temps de calque = temps de comp (début à 0).
            let c = |e| Some(Ease::Named(e));
            put_keys(
                &mut flash.transform.opacity,
                vec![
                    key(t0, 0.0, c(EasingFn::InCubic), tp),
                    key(cut, 100.0, c(EasingFn::OutCubic), tp),
                    key(t1, 0.0, None, tp),
                ],
                tp,
            );
            Some(insert_layer(comp, flash))
        }
        Transition::Glitch => {
            let mut fx = edit::adjustment_layer();
            fx.name = "Glitch".into();
            edit::trim_in(&mut fx, t0, tp);
            edit::trim_out(&mut fx, t1, tp);
            let steps = [t0, cut - half / 2.0, cut, cut + half / 2.0, t1];
            let hold = |vals: [f64; 5]| {
                steps
                    .iter()
                    .zip(vals)
                    .map(|(&t, v)| key(t, v, Some(Ease::Hold), tp))
                    .collect::<Vec<_>>()
            };
            fx.effects.push(Effect::ChromaticAberration {
                amount: Property::Animated(hold([0.0, 18.0, 34.0, 12.0, 0.0])),
                angle: Property::Static(0.0),
                radial: false,
            });
            fx.effects.push(Effect::TurbulentDisplace {
                amount: Property::Animated(hold([0.0, 26.0, 48.0, 16.0, 0.0])),
                size: Property::Static(60.0),
                offset: Property::Static(DVec2::ZERO),
                complexity: Property::Static(2.0),
                evolution: Property::Animated(vec![
                    key(t0, 0.0, None, tp),
                    key(t1, 720.0, None, tp),
                ]),
                seed: 7,
            });
            Some(insert_layer(comp, fx))
        }
        Transition::LumaFade => {
            for (i, from, to, ease) in [
                (a, t0, cut, EasingFn::InCubic),
                (b, cut, t1, EasingFn::OutCubic),
            ] {
                let l = &mut comp.layers[i];
                let (la, lb) = (l.local_time(from, tp), l.local_time(to, tp));
                let (va, vb) = if i == a { (0.0, 3.0) } else { (3.0, 0.0) };
                l.effects.push(Effect::Exposure {
                    exposure: Property::Animated(vec![
                        key(la, va, Some(Ease::Named(ease)), tp),
                        key(lb, vb, None, tp),
                    ]),
                    offset: Property::Static(0.0),
                    gamma: Property::Static(1.0),
                });
            }
            Some(b)
        }
        Transition::Ink | Transition::Shapes => {
            // Le sortant reste visible sous l'entrant pendant la révélation.
            edit::trim_out(&mut comp.layers[a], t1, tp);
            // L'entrant au-dessus du sortant.
            let mut b = b;
            if b > a {
                let l = comp.layers.remove(b);
                comp.layers.insert(a, l);
                b = a;
            }
            let lb = comp.layers[b].clone();
            let diag = w.hypot(h) * 1.1;
            let ink = tr == Transition::Ink;
            let shape = if ink {
                ShapeItem::Ellipse {
                    size: Property::Static(DVec2::splat(diag)),
                    position: Property::Static(DVec2::ZERO),
                    reversed: false,
                }
            } else {
                ShapeItem::Rect {
                    size: Property::Static(DVec2::splat(diag)),
                    position: Property::Static(DVec2::ZERO),
                    roundness: Property::Static(0.0),
                    reversed: false,
                }
            };
            let mut group =
                ShapeGroup::new(vec![shape, ShapeItem::fill(kinetik_core::Color::WHITE)]);
            group.name = Some("Révélation".into());
            let mut matte = Layer::new(
                if ink { "Encre" } else { "Formes" },
                LayerKind::Shape(ShapeLayer {
                    groups: vec![group],
                }),
            );
            matte.id = Some(comp.next_layer_id());
            matte.in_point = lb.in_point;
            matte.in_beats = lb.in_beats;
            matte.out_point = lb.out_point;
            matte.out_beats = lb.out_beats;
            matte.transform.position = Property::Static(DVec2::new(w / 2.0, h / 2.0));
            let c = |e| Some(Ease::Named(e));
            put_keys(
                &mut matte.transform.scale,
                vec![
                    key(cut, DVec2::ZERO, c(EasingFn::OutCubic), tp),
                    key(t1, DVec2::splat(100.0), None, tp),
                ],
                tp,
            );
            if ink {
                matte.effects.push(Effect::TurbulentDisplace {
                    amount: Property::Static(diag * 0.06),
                    size: Property::Static(diag * 0.12),
                    offset: Property::Static(DVec2::ZERO),
                    complexity: Property::Static(3.0),
                    evolution: Property::Static(0.0),
                    seed: 3,
                });
            } else {
                put_keys(
                    &mut matte.transform.rotation,
                    vec![
                        key(cut, 90.0, c(EasingFn::OutCubic), tp),
                        key(t1, 0.0, None, tp),
                    ],
                    tp,
                );
            }
            comp.layers[b].matte = Some(TrackMatte {
                mode: MatteMode::Alpha,
                layer: None,
            });
            comp.layers.insert(b, matte);
            let _ = dur;
            Some(b + 1)
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;
    use kinetik_core::FrameRate;

    /// Deux plans à 120 BPM : « A » de 0 à 2 s, « B » de 2 à 4 s (au-dessus).
    fn two_shots() -> Composition {
        let mut c = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 4.0);
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        let tp = c.tempo;
        let mut a = edit::solid_layer(kinetik_core::Color::BLACK);
        a.name = "A".into();
        edit::trim_out(&mut a, 2.0, tp.as_ref());
        insert_layer(&mut c, a);
        let mut b = edit::solid_layer(kinetik_core::Color::WHITE);
        b.name = "B".into();
        edit::trim_in(&mut b, 2.0, tp.as_ref());
        insert_layer(&mut c, b);
        c
    }

    #[test]
    fn cuts_are_found_from_either_side() {
        let c = two_shots();
        // Indices : 0 = B, 1 = A.
        assert_eq!(find_cut(&c, 1), Some((1, 0, 2.0)));
        assert_eq!(find_cut(&c, 0), Some((1, 0, 2.0)));
    }

    #[test]
    fn zoom_is_on_the_beat_grid() {
        let mut c = two_shots();
        let cut = find_cut(&c, 1).unwrap();
        apply(&mut c, Transition::Zoom, cut, 1.0).unwrap();
        let tp = c.tempo;
        let a = &c.layers[1];
        let Property::Animated(keys) = &a.transform.scale else {
            panic!()
        };
        // Un temps à 120 BPM : ½ temps (0,25 s) avant la coupe, en beats.
        assert_eq!(keys.len(), 2);
        assert!(keys.iter().all(|k| k.t_beats.is_some()));
        assert!((keys[0].time(tp.as_ref()) - 1.75).abs() < 1e-9);
        assert!((keys[1].time(tp.as_ref()) - 2.0).abs() < 1e-9);
        assert_eq!(keys[1].v, DVec2::splat(400.0));
        assert!(a.switches.motion_blur && c.motion_blur.enabled);
        let b = &c.layers[0];
        let Property::Animated(keys) = &b.transform.scale else {
            panic!()
        };
        assert_eq!(keys[0].v, DVec2::splat(400.0));
        assert_eq!(keys[1].v, DVec2::splat(100.0));
        assert!((keys[1].time(tp.as_ref()) - 2.25).abs() < 1e-9);
    }

    #[test]
    fn every_transition_applies() {
        for tr in Transition::ALL {
            let mut c = two_shots();
            let cut = find_cut(&c, 1).unwrap();
            assert!(apply(&mut c, tr, cut, 0.5).is_some(), "{tr:?}");
        }
    }

    #[test]
    fn ink_reveals_the_incoming_shot_through_a_matte() {
        let mut c = two_shots();
        let cut = find_cut(&c, 1).unwrap();
        let sel = apply(&mut c, Transition::Ink, cut, 1.0).unwrap();
        // 0 = cache « Encre », 1 = B (cache alpha au-dessus), 2 = A prolongé.
        assert_eq!(c.layers[0].name, "Encre");
        assert_eq!(sel, 1);
        assert_eq!(c.layers[1].name, "B");
        assert_eq!(c.layers[1].matte.map(|m| m.mode), Some(MatteMode::Alpha));
        let tp = c.tempo;
        assert!((c.layers[2].out_time(tp.as_ref(), 4.0) - 2.25).abs() < 1e-9);
    }
}

/// Projet de démonstration (`cargo test -p kinetik-ui demo_project -- --ignored`) : les clips
/// de `KINETIK_DEMO_CLIPS` (chemins séparés par « : ») mis bout à bout, une coupe par seconde à
/// 120 BPM, chaque coupe avec une transition différente ; écrit dans `KINETIK_DEMO_OUT`.
#[cfg(test)]
mod demo {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    #[ignore = "génère un projet de démonstration"]
    fn demo_project() {
        let (Some(clips), Some(out)) = (
            std::env::var_os("KINETIK_DEMO_CLIPS"),
            std::env::var_os("KINETIK_DEMO_OUT"),
        ) else {
            return;
        };
        let clips: Vec<_> = std::env::split_paths(&clips).collect();
        let n = clips.len();
        let mut p = kinetik_core::Project::default();
        let mut c = Composition::new(
            "Transitions",
            (960, 540),
            kinetik_core::FrameRate::FPS_30,
            n as f64,
        );
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        p.comps.insert("main".into(), c);
        for (k, clip) in clips.iter().enumerate() {
            let media = edit::MediaFacts {
                size: (1920, 1080),
                duration: Some(4.0),
            };
            let id = edit::add_media(&mut p, clip, None, media);
            let i = edit::place_clip(&mut p, "main", &id, Some((1.0, 2.0)), k as f64).unwrap();
            let _ = i;
        }
        let c = p.comps.get_mut("main").unwrap();
        for (k, tr) in Transition::ALL.iter().enumerate().take(n.saturating_sub(1)) {
            // Le plan k finit à k + 1 s.
            let i = c
                .layers
                .iter()
                .position(|l| {
                    (l.out_time(c.tempo.as_ref(), c.duration) - (k as f64 + 1.0)).abs() < 1e-6
                        && matches!(l.kind, LayerKind::Footage(_))
                })
                .unwrap();
            let cut = find_cut(c, i).unwrap();
            apply(c, *tr, cut, 1.0).unwrap();
        }
        let text = ron::ser::to_string_pretty(&p, ron::ser::PrettyConfig::default()).unwrap();
        std::fs::write(out, text).unwrap();
    }
}
