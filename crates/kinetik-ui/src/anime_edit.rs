//! Templates d'edit d'anime (phase 21) : musique et clips déposés, montage dans un style
//! choisi. Chaque style part du montage automatique sur le rythme ([`crate::montage`]) puis
//! ajoute transitions, mouvements, particules et étalonnage calés sur la musique :
//!
//! - **Énergique** (AMV) : à chaque mesure, une transition (zoom, whip pan, spin, flash) d'un
//!   demi-temps ; secousse caméra sur les temps ; rampe de vitesse sur les plans longs ;
//!   étalonnage contrasté, saturé, Deep Glow léger.
//! - **Doux** : fondu lumineux d'un temps à chaque mesure, pétales qui tombent, image claire
//!   et pastel avec une lueur douce.
//! - **Glitch** : transition glitch à chaque mesure, aberration chromatique sur chaque caisse
//!   claire, image froide et contrastée.

use crate::{edit, montage, transitions};
use kinetik_core::{
    Composition, Ease, Effect, HitKind, Keyframe, LayerId, LayerKind, Project, Property, Tempo,
};

/// Style d'edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Energetic,
    Soft,
    Glitch,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Energetic, Style::Soft, Style::Glitch];

    pub fn label(self) -> &'static str {
        match self {
            Style::Energetic => "Énergique (AMV)",
            Style::Soft => "Doux",
            Style::Glitch => "Glitch",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Style::Energetic => {
                "Zooms, whip pans et flashs sur chaque mesure, secousses sur les temps, ralentis \
                 calés sur la frappe, image contrastée et lumineuse."
            }
            Style::Soft => {
                "Plans plus longs, fondus lumineux, pétales qui tombent, image claire et pastel."
            }
            Style::Glitch => {
                "Transitions glitch, décalage RVB sur chaque caisse claire, image froide et \
                 contrastée."
            }
        }
    }
}

/// Coupes du montage (identifiants des calques sortants) qui tombent sur un début de mesure.
fn bar_cuts(comp: &Composition) -> Vec<LayerId> {
    let tempo = comp.tempo.unwrap_or_default();
    let per_bar = f64::from(tempo.beats_per_bar.max(1));
    let tol = 0.5 / comp.fps.fps().max(1.0);
    comp.layers
        .iter()
        .enumerate()
        .filter(|(_, l)| matches!(l.kind, LayerKind::Footage(_)))
        .filter_map(|(i, l)| {
            let (_, _, cut) = transitions::find_cut(comp, i)?;
            let beats = tempo.secs_to_beats(cut);
            let on_bar = ((beats / per_bar).round() * per_bar - beats).abs()
                < tol / tempo.beat_duration_at(cut);
            (on_bar && (l.out_time(comp.tempo.as_ref(), comp.duration) - cut).abs() < tol)
                .then_some(l.id)
                .flatten()
        })
        .collect()
}

/// Pose `tr` sur la coupe de fin du calque `id`.
fn transition_at(comp: &mut Composition, id: LayerId, tr: transitions::Transition, beats: f64) {
    if let Some(i) = comp.layer_index(id)
        && let Some(cut) = transitions::find_cut(comp, i)
    {
        transitions::apply(comp, tr, cut, beats);
    }
}

/// Calque d'effets « Étalonnage » en haut de la pile.
fn grade(comp: &mut Composition, effects: Vec<Effect>) {
    let mut adj = edit::adjustment_layer();
    adj.name = "Étalonnage".into();
    adj.effects = effects;
    edit::insert_layer(comp, adj);
}

fn key(t: f64, v: f64, tempo: Option<&Tempo>) -> Keyframe<f64> {
    let mut k = Keyframe::at(t, v);
    crate::props::set_key_time(&mut k, t, tempo);
    k.ease_out = Ease::Hold;
    k
}

/// Monte `clips` sur la musique de la comp `comp_id` dans le style `style` ; renvoie
/// l'identifiant de la nouvelle comp.
pub fn build(
    project: &mut Project,
    comp_id: &str,
    clips: &[String],
    style: Style,
) -> Option<String> {
    let id = montage::auto_montage(project, comp_id, clips)?;
    let comp = project.comps.get_mut(&id)?;
    comp.name = format!("Edit {}", style.label());
    let tempo = comp.tempo;
    let tp = tempo.as_ref();
    let cuts = bar_cuts(comp);
    match style {
        Style::Energetic => {
            // Rampes de vitesse sur les plans d'au moins deux temps (au temps du milieu).
            let p = tempo.map_or(0.5, |t| t.beat_duration());
            let dur = comp.duration;
            let long: Vec<LayerId> = comp
                .layers
                .iter()
                .filter(|l| {
                    matches!(l.kind, LayerKind::Footage(_))
                        && l.out_time(tp, dur) - l.in_time(tp) >= 2.0 * p - 1e-6
                })
                .filter_map(|l| l.id)
                .collect();
            if let Some(t) = tempo {
                for lid in long.iter().step_by(2) {
                    if let Some(i) = comp.layer_index(*lid) {
                        let l = &mut comp.layers[i];
                        let mid = t.beats_to_secs(
                            ((t.secs_to_beats(l.in_time(tp))
                                + t.secs_to_beats(l.out_time(tp, dur)))
                                / 2.0)
                                .round(),
                        );
                        edit::velocity_ramp(l, mid, &t, dur);
                    }
                }
            }
            let cycle = [
                transitions::Transition::Zoom,
                transitions::Transition::WhipPan,
                transitions::Transition::Flash,
                transitions::Transition::Spin,
            ];
            for (k, lid) in cuts.iter().enumerate() {
                transition_at(comp, *lid, cycle[k % cycle.len()], 0.5);
            }
            let footage: Vec<usize> = (0..comp.layers.len())
                .filter(|&i| matches!(comp.layers[i].kind, LayerKind::Footage(_)))
                .collect();
            edit::beat_shake(comp, &footage);
            grade(
                comp,
                vec![
                    Effect::Curves {
                        rgb: vec![(0.0, 0.02), (0.25, 0.19), (0.75, 0.79), (1.0, 0.97)],
                        red: Vec::new(),
                        green: Vec::new(),
                        blue: vec![(0.0, 0.06), (1.0, 0.98)],
                    },
                    Effect::HueSaturation {
                        hue: Property::Static(0.0),
                        saturation: Property::Static(18.0),
                        lightness: Property::Static(0.0),
                    },
                    // Lueur réservée aux hautes lumières : l'anime a beaucoup de blancs.
                    Effect::DeepGlow {
                        radius: Property::Static(90.0),
                        exposure: Property::Static(-4.0),
                        threshold: Property::Static(97.0),
                        color: Property::Static(kinetik_core::Color::WHITE),
                        tint: Property::Static(0.0),
                    },
                ],
            );
        }
        Style::Soft => {
            for lid in &cuts {
                transition_at(comp, *lid, transitions::Transition::LumaFade, 1.0);
            }
            let petals = edit::particle_layer(comp, "petals", None);
            edit::insert_layer(comp, petals);
            grade(
                comp,
                vec![
                    Effect::Exposure {
                        exposure: Property::Static(0.08),
                        offset: Property::Static(0.0),
                        gamma: Property::Static(1.06),
                    },
                    Effect::HueSaturation {
                        hue: Property::Static(0.0),
                        saturation: Property::Static(-12.0),
                        lightness: Property::Static(4.0),
                    },
                    Effect::Glow {
                        threshold: Property::Static(88.0),
                        radius: Property::Static(40.0),
                        intensity: Property::Static(0.3),
                    },
                ],
            );
        }
        Style::Glitch => {
            for lid in &cuts {
                transition_at(comp, *lid, transitions::Transition::Glitch, 0.5);
            }
            // Décalage RVB sur chaque caisse claire (maintenu 60 ms).
            let mut keys = vec![key(0.0, 0.0, tp)];
            for &h in comp.hit_times(HitKind::Snare) {
                keys.push(key(h, 14.0, tp));
                keys.push(key(h + 0.06, 0.0, tp));
            }
            keys.sort_by(|a, b| a.time(tp).total_cmp(&b.time(tp)));
            keys.dedup_by(|b, a| (b.time(tp) - a.time(tp)).abs() < 1e-6);
            grade(
                comp,
                vec![
                    Effect::ChromaticAberration {
                        amount: if keys.len() > 1 {
                            Property::Animated(keys)
                        } else {
                            Property::Static(3.0)
                        },
                        angle: Property::Static(0.0),
                        radial: false,
                    },
                    Effect::Curves {
                        rgb: vec![(0.0, 0.0), (0.3, 0.2), (0.7, 0.82), (1.0, 1.0)],
                        red: vec![(0.0, 0.0), (1.0, 0.9)],
                        green: Vec::new(),
                        blue: vec![(0.0, 0.1), (1.0, 1.0)],
                    },
                    Effect::HueSaturation {
                        hue: Property::Static(-8.0),
                        saturation: Property::Static(-10.0),
                        lightness: Property::Static(0.0),
                    },
                ],
            );
        }
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;
    use kinetik_core::{FrameRate, HitTrack};

    /// 120 BPM, 8 s, grosse caisse sur chaque temps et caisse claire sur 2 et 4 dès 2 s.
    fn project() -> (Project, Vec<String>) {
        let mut p = Project::default();
        let mut c = Composition::new("c", (960, 540), FrameRate::FPS_30, 8.0);
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        c.hits = vec![
            HitTrack {
                kind: HitKind::Kick,
                times: (4..16).map(|k| f64::from(k) * 0.5).collect(),
            },
            HitTrack {
                kind: HitKind::Snare,
                times: (2..8).map(|k| f64::from(k) + 0.5).collect(),
            },
            HitTrack {
                kind: HitKind::Hat,
                times: (8..32).map(|k| f64::from(k) * 0.25).collect(),
            },
        ];
        p.comps.insert("main".into(), c);
        let media = edit::MediaFacts {
            size: (1920, 1080),
            duration: Some(6.0),
        };
        let clips = ["a", "b", "c"]
            .iter()
            .map(|n| {
                edit::add_media(
                    &mut p,
                    std::path::Path::new(&format!("/clips/{n}.mp4")),
                    None,
                    media,
                )
            })
            .collect();
        (p, clips)
    }

    #[test]
    fn every_style_builds_a_graded_edit() {
        for style in Style::ALL {
            let (mut p, clips) = project();
            let id = build(&mut p, "main", &clips, style).unwrap();
            let c = &p.comps[&id];
            assert_eq!(c.layers[0].name, "Étalonnage", "{style:?}");
            assert!(
                c.layers
                    .iter()
                    .filter(|l| matches!(l.kind, LayerKind::Footage(_)))
                    .count()
                    >= 4
            );
            match style {
                Style::Energetic => {
                    assert!(c.layers.iter().any(|l| l.name == "Secousse caméra"));
                    assert!(c.layers.iter().any(|l| l.time_remap.is_some()));
                }
                Style::Soft => {
                    assert!(
                        c.layers
                            .iter()
                            .any(|l| matches!(l.kind, LayerKind::Particles(_)))
                    );
                }
                Style::Glitch => {
                    assert!(c.layers.iter().any(|l| l.name == "Glitch"));
                    let Effect::ChromaticAberration { amount, .. } = &c.layers[0].effects[0] else {
                        panic!()
                    };
                    assert!(matches!(amount, Property::Animated(k) if k.len() > 6));
                }
            }
        }
    }
}

/// Démonstration (`cargo test -p kinetik-ui anime_demo -- --ignored`) : applique chaque style
/// au projet `KINETIK_DEMO_PROJECT` (comp « main » avec musique et frappes, clips en médias)
/// et l'enregistre dans `KINETIK_DEMO_OUT` (comps « edit_énergique »…).
#[cfg(test)]
mod demo {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    #[ignore = "génère des edits de démonstration"]
    fn anime_demo() {
        let (Some(src), Some(out)) = (
            std::env::var_os("KINETIK_DEMO_PROJECT"),
            std::env::var_os("KINETIK_DEMO_OUT"),
        ) else {
            return;
        };
        let mut p = kinetik_io::load_project(&src).unwrap();
        let clips: Vec<String> = p
            .assets
            .iter()
            .filter(|(_, a)| a.size.is_some())
            .map(|(id, _)| id.clone())
            .collect();
        for style in Style::ALL {
            let id = build(&mut p, "main", &clips, style).unwrap();
            let c = p.comps.remove(&id).unwrap();
            let name = match style {
                Style::Energetic => "edit_energique",
                Style::Soft => "edit_doux",
                Style::Glitch => "edit_glitch",
            };
            p.comps.insert(name.into(), c);
        }
        kinetik_io::save_project(&out, &p).unwrap();
    }
}
