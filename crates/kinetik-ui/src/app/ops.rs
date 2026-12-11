//! Opérations sur les calques sélectionnés, partagées par les menus clic droit, les raccourcis
//! et la palette : alignement (centrer, ajuster à la comp, point d'ancrage), commutateurs,
//! interpolation des keyframes, calage sur le tempo.

use super::State;
use super::viewer::{apply, set_transform, to_parent, transform_value};
use crate::edit;
use crate::props::{self, TransformField};
use glam::DVec2;
use kinetik_anim::world_matrices;
use kinetik_core::{Ease, Switches};

impl State {
    /// Boîte (repère calque) et matrice monde des calques sélectionnés à l'instant courant.
    fn selected_boxes(&mut self) -> Vec<(usize, kinetik_render::kurbo::Rect)> {
        let bounds = self.layer_bounds();
        self.doc
            .selection
            .layers
            .iter()
            .filter_map(|&i| Some((i, (*bounds.get(i)?)?)))
            .collect()
    }

    /// Ctrl+Alt+Origine : le point d'ancrage va au centre du contenu, le calque ne bouge pas.
    pub fn center_anchor(&mut self) {
        let boxes = self.selected_boxes();
        let t = self.frame_time(self.time);
        self.doc.edit("Centrer le point d'ancrage", |c| {
            let world = world_matrices(c, t);
            for &(i, b) in &boxes {
                let (Some(m), Some(l)) = (world.get(i), c.layers.get(i)) else {
                    continue;
                };
                let center = DVec2::new(b.center().x, b.center().y);
                // Position (repère parent) de ce point : là où l'ancrage doit se trouver.
                let w = apply(m, center);
                let parent = l
                    .parent
                    .and_then(|p| c.layer_index(p))
                    .and_then(|j| world.get(j));
                let pos = match parent {
                    Some(pm) => apply(&pm.inverse(), w),
                    None => w,
                };
                set_transform(c, i, TransformField::Anchor, t, &[center.x, center.y]);
                set_transform(c, i, TransformField::Position, t, &[pos.x, pos.y]);
            }
        });
    }

    /// Ctrl+Origine : centre du contenu au centre de la composition.
    pub fn center_layers(&mut self) {
        let boxes = self.selected_boxes();
        let t = self.frame_time(self.time);
        self.doc.edit("Centrer dans la composition", |c| {
            let world = world_matrices(c, t);
            let mid = DVec2::new(f64::from(c.size.0), f64::from(c.size.1)) / 2.0;
            for &(i, b) in &boxes {
                let (Some(m), Some(l)) = (world.get(i), c.layers.get(i)) else {
                    continue;
                };
                let d = mid - apply(m, DVec2::new(b.center().x, b.center().y));
                let dp = to_parent(c, &world, l, d);
                let p = transform_value(c, i, TransformField::Position, t);
                if p.len() == 2 {
                    set_transform(
                        c,
                        i,
                        TransformField::Position,
                        t,
                        &[p[0] + dp.x, p[1] + dp.y],
                    );
                }
            }
        });
    }

    /// Ctrl+Alt+F : le contenu remplit la composition (échelle uniforme), puis est centré.
    pub fn fit_to_comp(&mut self) {
        let boxes = self.selected_boxes();
        let t = self.frame_time(self.time);
        self.doc.edit("Ajuster à la composition", |c| {
            let world = world_matrices(c, t);
            let (cw, ch) = (f64::from(c.size.0), f64::from(c.size.1));
            for &(i, b) in &boxes {
                let Some(m) = world.get(i) else { continue };
                let corners = [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)]
                    .map(|(x, y)| apply(m, DVec2::new(x, y)));
                let (mut lo, mut hi) = (corners[0], corners[0]);
                for p in corners {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                let size = hi - lo;
                if size.x < 1e-6 || size.y < 1e-6 {
                    continue;
                }
                let k = (cw / size.x).min(ch / size.y);
                let s = transform_value(c, i, TransformField::Scale, t);
                if s.len() == 2 {
                    set_transform(c, i, TransformField::Scale, t, &[s[0] * k, s[1] * k]);
                }
            }
        });
        self.center_layers();
    }

    /// Transform par défaut (position au centre de la comp, comme un calque neuf).
    pub fn reset_transform(&mut self) {
        let sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        self.doc.edit("Réinitialiser la transformation", |c| {
            let mid = DVec2::new(f64::from(c.size.0), f64::from(c.size.1)) / 2.0;
            for &i in &sel {
                if let Some(l) = c.layers.get_mut(i) {
                    let is_full = matches!(
                        l.kind,
                        kinetik_core::LayerKind::Solid(_)
                            | kinetik_core::LayerKind::Comp(_)
                            | kinetik_core::LayerKind::Adjustment
                    );
                    l.transform = kinetik_core::Transform::default();
                    if !is_full {
                        l.transform.position = kinetik_core::Property::Static(mid);
                    }
                }
            }
        });
    }

    /// Bascule un commutateur sur les calques sélectionnés (allumé si l'un d'eux est éteint).
    pub fn toggle_switch(&mut self, label: &str, get: fn(&mut Switches) -> &mut bool) {
        let sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        let Some(comp) = self.doc.comp() else { return };
        let on = !sel
            .iter()
            .filter_map(|&i| comp.layers.get(i).map(|l| l.switches))
            .all(|mut sw| *get(&mut sw));
        self.doc.edit(label, |c| {
            for &i in &sel {
                if let Some(l) = c.layers.get_mut(i) {
                    *get(&mut l.switches) = on;
                }
            }
        });
    }

    /// Courbes des keyframes sélectionnées : `f(entrée, sortie)` → nouvelles courbes.
    fn map_selected_eases(&mut self, label: &str, f: impl Fn(Ease, Ease) -> (Ease, Ease)) {
        let keys: Vec<_> = self.doc.selection.keys.iter().cloned().collect();
        if keys.is_empty() {
            self.set_status("Sélectionnez des keyframes");
            return;
        }
        self.doc.edit(label, |c| {
            for k in &keys {
                if let Some(p) = c
                    .layers
                    .get_mut(k.layer)
                    .and_then(|l| props::prop_mut(l, &k.prop))
                    && let Some((a, b)) = p.key_eases(k.key)
                {
                    let (a, b) = f(a, b);
                    p.set_eases(k.key, Some(a), Some(b));
                }
            }
        });
    }

    /// Ctrl+Alt+H : sortie en Hold, ou retour au linéaire si elle l'était déjà.
    pub fn toggle_hold(&mut self) {
        self.map_selected_eases("Keyframe maintenue", |a, b| {
            (
                a,
                if b == Ease::Hold {
                    Ease::Linear
                } else {
                    Ease::Hold
                },
            )
        });
    }

    pub fn linear_keys(&mut self) {
        self.map_selected_eases("Interpolation linéaire", |_, _| {
            (Ease::Linear, Ease::Linear)
        });
    }

    /// Séquence les calques sélectionnés (de haut en bas dans la timeline… comme AE, du dernier
    /// sélectionné au premier : le calque du bas commence en premier) sur les temps.
    pub fn sequence_on_beats(&mut self, step_beats: f64) {
        let mut sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        if sel.len() < 2 {
            self.set_status("Sélectionnez au moins deux calques à séquencer");
            return;
        }
        sel.reverse();
        let start = self
            .doc
            .comp()
            .and_then(|c| {
                sel.iter()
                    .filter_map(|&i| c.layers.get(i))
                    .map(|l| l.in_time(c.tempo.as_ref()))
                    .reduce(f64::min)
            })
            .unwrap_or(self.time);
        self.doc.edit("Séquencer sur le tempo", |c| {
            edit::sequence_layers(c, &sel, start, step_beats);
        });
    }

    /// Cale le début des calques sélectionnés sur le temps (beat) le plus proche.
    pub fn snap_to_beat(&mut self) {
        let sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        self.doc.edit("Caler sur le temps", |c| {
            let tempo = c
                .tempo
                .unwrap_or_else(|| kinetik_core::Tempo::new(120.0, 0.0, 4));
            let dur = c.duration;
            let ctempo = c.tempo;
            for &i in &sel {
                if let Some(l) = c.layers.get_mut(i) {
                    let t = l.in_time(ctempo.as_ref());
                    let b = tempo.secs_to_beats(t).round();
                    edit::move_in_to(l, tempo.beats_to_secs(b), ctempo.as_ref(), dur);
                }
            }
        });
    }

    /// Déplie les calques `sel` dans la timeline (sans filtre de propriétés) et choisit leur
    /// remappage temporel pour l'éditeur de graphe.
    fn reveal_time_remap(&mut self, sel: &[usize]) {
        let ids: Vec<_> = self
            .doc
            .comp()
            .map(|c| sel.iter().filter_map(|&i| c.layers.get(i)?.id).collect())
            .unwrap_or_default();
        for id in ids {
            self.timeline.filter.remove(&id);
            self.timeline.expanded.insert(id);
        }
        // La courbe du remappage s'affiche dans l'éditeur de graphe.
        if let Some(&i) = sel.first() {
            self.doc.selection.prop = Some((i, props::PropId::TimeRemap));
        }
    }

    /// Ctrl+Alt+T : active ou retire le remappage temporel des métrages et précomps
    /// sélectionnés.
    pub fn toggle_time_remap(&mut self) {
        let sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        let mut on = 0;
        let mut off = 0;
        self.doc.edit("Remappage temporel", |c| {
            let tempo = c.tempo;
            let dur = c.duration;
            for &i in &sel {
                if let Some(l) = c.layers.get_mut(i) {
                    let had = l.time_remap.is_some();
                    if edit::toggle_time_remap(l, tempo.as_ref(), dur) {
                        on += 1;
                    } else if had {
                        off += 1;
                    }
                }
            }
        });
        if on > 0 {
            self.reveal_time_remap(&sel);
            self.set_status(
                "Remappage temporel activé : déplacez ses keyframes pour changer la vitesse",
            );
        } else if off == 0 {
            self.set_status("Le remappage temporel s'applique aux métrages et aux précomps");
        }
    }

    /// Rampe de vitesse (ralenti puis frappe) sur le temps le plus proche de la tête de
    /// lecture, pour les métrages et précomps sélectionnés.
    pub fn velocity_ramp(&mut self) {
        let sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        let t = self.time;
        let mut done = 0;
        self.doc.edit("Rampe de vitesse", |c| {
            let tempo = c
                .tempo
                .unwrap_or_else(|| kinetik_core::Tempo::new(120.0, 0.0, 4));
            let beat = tempo.beats_to_secs(tempo.secs_to_beats(t).round());
            let dur = c.duration;
            for &i in &sel {
                if let Some(l) = c.layers.get_mut(i)
                    && edit::velocity_ramp(l, beat, &tempo, dur)
                {
                    done += 1;
                }
            }
        });
        if done > 0 {
            self.reveal_time_remap(&sel);
            self.set_status("Rampe de vitesse posée sur le temps");
        } else {
            self.set_status("Sélectionnez un métrage ou une précomp");
        }
    }

    /// Fusion d'images `mode` sur les calques sélectionnés (retirée si tous l'avaient déjà).
    pub fn toggle_frame_blend(&mut self, mode: kinetik_core::FrameBlend) {
        let sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        let Some(comp) = self.doc.comp() else { return };
        let all = sel
            .iter()
            .filter_map(|&i| comp.layers.get(i))
            .all(|l| l.switches.frame_blend == mode);
        let new = if all {
            kinetik_core::FrameBlend::Off
        } else {
            mode
        };
        self.doc.edit("Fusion d'images", |c| {
            for &i in &sel {
                if let Some(l) = c.layers.get_mut(i)
                    && matches!(l.kind, kinetik_core::LayerKind::Footage(_))
                {
                    l.switches.frame_blend = new;
                }
            }
        });
    }

    /// Supprime l'animation (keyframes) d'une propriété : valeur au temps courant gardée.
    pub fn remove_animation(&mut self, i: usize, id: &props::PropId) {
        let t = self.time;
        self.doc.edit("Supprimer l'animation", |c| {
            let tempo = c.tempo;
            if let Some(l) = c.layers.get_mut(i) {
                let local = l.local_time(t, tempo.as_ref());
                if let Some(p) = props::prop_mut(l, id)
                    && p.is_animated()
                {
                    p.toggle_stopwatch(local, tempo.as_ref());
                }
            }
        });
    }
}
