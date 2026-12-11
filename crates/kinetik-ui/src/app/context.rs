//! Menus clic droit (menus contextuels d'AE) : calque, keyframes, propriété, composition
//! (viewer et fond de la timeline), règle temporelle, panneau Projet. Chaque entrée passe par
//! une [`Action`] (même libellé et raccourci que dans les menus et la palette) quand il y en a
//! une.

use super::{Action, State, menu_item};
use crate::edit::PRESETS;
use crate::props::{PropId, TransformField};
use eframe::egui::{self, RichText};
use kinetik_core::LayerKind;

/// Sous-menu Effet : ajoute un effet aux calques sélectionnés.
pub fn effect_menu(ui: &mut egui::Ui, s: &mut State) {
    ui.menu_button("Effet", |ui| {
        for (label, src) in crate::edit::EFFECTS {
            if ui.button(label).clicked() {
                s.add_effect(label, src);
                ui.close();
            }
        }
    });
}

/// Sous-menu des nouveaux calques (Calque > Nouveau d'AE).
fn new_layer_menu(ui: &mut egui::Ui, s: &mut State) {
    ui.menu_button("Nouveau", |ui| {
        for a in [
            Action::NewText,
            Action::NewShape,
            Action::NewZigzag,
            Action::NewSolid,
            Action::NewNull,
            Action::NewAdjustment,
        ] {
            menu_item(ui, s, a);
        }
        ui.separator();
        menu_item(ui, s, Action::WordsOnBeats);
        menu_item(ui, s, Action::ImportSvg);
    });
}

fn check_item(ui: &mut egui::Ui, s: &mut State, a: Action, on: bool) {
    let label = if on {
        format!("✔ {}", a.label())
    } else {
        format!("    {}", a.label())
    };
    let b = egui::Button::new(label).shortcut_text(a.shortcut_text());
    if ui.add(b).clicked() {
        s.request(a);
        ui.close();
    }
}

/// Séquencer sur le tempo, avec le pas en temps.
fn sequence_menu(ui: &mut egui::Ui, s: &mut State) {
    ui.menu_button("Séquencer les calques sur le tempo", |ui| {
        for (b, label) in [
            (0.5, "Un calque tous les ½ temps"),
            (1.0, "Un calque par temps"),
            (2.0, "Un calque tous les 2 temps"),
            (4.0, "Un calque par mesure"),
        ] {
            if ui.button(label).clicked() {
                s.sequence_on_beats(b);
                ui.close();
            }
        }
    });
}

/// Menu d'un calque (nom ou barre dans la timeline, calque sous le curseur dans le viewer).
pub fn layer_menu(ui: &mut egui::Ui, s: &mut State, i: usize) {
    if !s.doc.selection.layers.contains(&i) {
        s.doc.selection.only_layer(i);
    }
    let Some(comp) = s.doc.comp().cloned() else {
        return;
    };
    let Some(layer) = comp.layers.get(i) else {
        return;
    };
    let n = s.doc.selection.layers.len();
    ui.label(
        RichText::new(if n > 1 {
            format!("{n} calques sélectionnés")
        } else {
            format!("{} · {}", layer.name, super::layer_label(&layer.kind))
        })
        .weak(),
    );
    ui.separator();
    for a in [
        Action::Rename,
        Action::Duplicate,
        Action::Split,
        Action::Delete,
    ] {
        menu_item(ui, s, a);
    }
    transition_menu(ui, s, &comp, i);
    ui.separator();

    let texts: Vec<usize> = s
        .doc
        .selection
        .layers
        .iter()
        .copied()
        .filter(|&j| {
            comp.layers
                .get(j)
                .is_some_and(|l| matches!(l.kind, LayerKind::Text(_)))
        })
        .collect();
    if !texts.is_empty() {
        ui.menu_button("Animer le texte", |ui| {
            ui.label(RichText::new("Démarre au début du calque").weak().small());
            for (label, ident) in PRESETS {
                if ui.button(label).clicked() {
                    super::learn::apply_to_texts(s, &texts, ident);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Retirer les animations de texte").clicked() {
                s.doc.edit("Retirer les animations", |c| {
                    for &j in &texts {
                        if let Some(LayerKind::Text(t)) = c.layers.get_mut(j).map(|l| &mut l.kind) {
                            t.animators.clear();
                        }
                    }
                });
                ui.close();
            }
        });
    }
    effect_menu(ui, s);
    if matches!(layer.kind, LayerKind::Footage(_)) {
        let busy = s.segment.is_some();
        if ui
            .add_enabled(!busy, egui::Button::new("Détourer le personnage (IA)…"))
            .on_hover_text(
                "Calcule un masque du personnage sur tout le plan (modèle local, en \
                 arrière-plan) et ajoute une copie détourée au-dessus du clip.",
            )
            .clicked()
        {
            s.request(Action::SegmentLayer);
            ui.close();
        }
    }
    ui.menu_button("Rythme", |ui| {
        menu_item(ui, s, Action::PulseBeat);
        menu_item(ui, s, Action::PulseBass);
        menu_item(ui, s, Action::BeatShake);
        if ui.button("Retirer les expressions").clicked() {
            let sel: Vec<usize> = s.doc.selection.layers.iter().copied().collect();
            s.doc.edit("Retirer les expressions", |c| {
                for &j in &sel {
                    if let Some(l) = c.layers.get_mut(j) {
                        l.expressions.clear();
                    }
                }
            });
            ui.close();
        }
        ui.separator();
        sequence_menu(ui, s);
        menu_item(ui, s, Action::SnapToBeat);
    });
    ui.menu_button("Transformer", |ui| {
        for a in [
            Action::CenterLayer,
            Action::CenterAnchor,
            Action::FitToComp,
            Action::ResetTransform,
        ] {
            menu_item(ui, s, a);
        }
    });
    ui.menu_button("Commutateurs", |ui| {
        let sw = &layer.switches;
        check_item(ui, s, Action::ToggleVisible, sw.visible);
        check_item(ui, s, Action::ToggleSolo, sw.solo);
        check_item(ui, s, Action::ToggleLock, sw.locked);
        check_item(ui, s, Action::ToggleMotionBlur, sw.motion_blur);
        check_item(ui, s, Action::Toggle3D, sw.three_d);
    });
    ui.menu_button("Parent", |ui| {
        let mut change = None;
        if ui
            .selectable_label(layer.parent.is_none(), "Aucun")
            .clicked()
        {
            change = Some(None);
        }
        for (j, other) in comp.layers.iter().enumerate() {
            if j != i
                && let Some(oid) = other.id
                && ui
                    .selectable_label(
                        layer.parent == Some(oid),
                        format!("{} {}", j + 1, other.name),
                    )
                    .clicked()
            {
                change = Some(Some(oid));
            }
        }
        if let Some(p) = change {
            s.doc.edit("Parent", |c| {
                if let Some(l) = c.layers.get_mut(i) {
                    l.parent = p;
                }
            });
            ui.close();
        }
    });
    ui.menu_button("Afficher", |ui| {
        for a in [
            Action::ShowPosition,
            Action::ShowScale,
            Action::ShowRotation,
            Action::ShowOpacity,
            Action::ShowAnchor,
            Action::ShowAnimated,
            Action::ShowEffects,
        ] {
            menu_item(ui, s, a);
        }
    });
    ui.menu_button("Temps", |ui| {
        for a in [
            Action::LayerIn,
            Action::LayerOut,
            Action::MoveInHere,
            Action::MoveOutHere,
            Action::TrimIn,
            Action::TrimOut,
        ] {
            menu_item(ui, s, a);
        }
    });
    ui.separator();
    new_layer_menu(ui, s);
}

/// Menu des keyframes (clic droit sur un ◆).
pub fn key_menu(ui: &mut egui::Ui, s: &mut State) {
    let n = s.doc.selection.keys.len();
    ui.label(RichText::new(format!("{n} keyframe(s)")).weak());
    ui.separator();
    for a in [Action::EasyEase, Action::EaseIn, Action::EaseOut] {
        menu_item(ui, s, a);
    }
    menu_item(ui, s, Action::LinearKeys);
    menu_item(ui, s, Action::HoldKeys);
    ui.separator();
    menu_item(ui, s, Action::Copy);
    menu_item(ui, s, Action::Paste);
    menu_item(ui, s, Action::Delete);
    ui.separator();
    menu_item(ui, s, Action::ToggleGraph);
}

/// Menu d'une propriété (clic droit sur son nom dans la timeline).
pub fn prop_menu(ui: &mut egui::Ui, s: &mut State, i: usize, id: &PropId, animated: bool) {
    ui.label(RichText::new(id.label()).weak());
    ui.separator();
    if ui.button("Ajouter une keyframe ici").clicked() {
        let t = s.time;
        s.doc.edit("Ajouter une keyframe", |c| {
            let tempo = c.tempo;
            if let Some(l) = c.layers.get_mut(i) {
                let local = l.local_time(t, tempo.as_ref());
                if let Some(p) = crate::props::prop_mut(l, id) {
                    p.add_key(local, tempo.as_ref());
                }
            }
        });
        ui.close();
    }
    if animated {
        if ui.button("Sélectionner toutes ses keyframes").clicked() {
            if let Some(n) = s
                .doc
                .comp()
                .and_then(|c| c.layers.get(i))
                .and_then(|l| crate::props::prop(l, id))
                .map(|p| p.key_times(None).len())
            {
                s.doc.selection.keys = (0..n)
                    .map(|k| crate::doc::KeyRef {
                        layer: i,
                        prop: id.clone(),
                        key: k,
                    })
                    .collect();
            }
            ui.close();
        }
        if ui.button("Supprimer l'animation").clicked() {
            s.remove_animation(i, id);
            ui.close();
        }
    }
    if *id == PropId::Transform(TransformField::Scale) {
        ui.separator();
        menu_item(ui, s, Action::PulseBeat);
        menu_item(ui, s, Action::PulseBass);
    }
    ui.separator();
    if ui.button("Afficher dans le graph editor").clicked() {
        s.doc.selection.prop = Some((i, id.clone()));
        s.timeline.graph = true;
        ui.close();
    }
}

/// Menu de la composition (fond du viewer, fond de la timeline).
pub fn comp_menu(ui: &mut egui::Ui, s: &mut State) {
    new_layer_menu(ui, s);
    menu_item(ui, s, Action::Paste);
    menu_item(ui, s, Action::SelectAll);
    ui.separator();
    ui.menu_button("Résolution", |ui| {
        check_item(ui, s, Action::ResAuto, s.resolution.is_none());
        for (a, r) in [
            (Action::ResFull, kinetik_render::Resolution::Full),
            (Action::ResHalf, kinetik_render::Resolution::Half),
            (Action::ResThird, kinetik_render::Resolution::Third),
            (Action::ResQuarter, kinetik_render::Resolution::Quarter),
        ] {
            check_item(ui, s, a, s.resolution == Some(r));
        }
    });
    ui.menu_button("Grossissement", |ui| {
        if ui.button("Ajuster (Maj+/)").clicked() {
            s.viewer.fit();
            ui.close();
        }
        for z in [0.25, 0.5, 1.0, 2.0] {
            if ui.button(format!("{:.0} %", z * 100.0)).clicked() {
                s.viewer.zoom = Some(z);
                s.viewer.pan = egui::Vec2::ZERO;
                ui.close();
            }
        }
    });
    check_item(ui, s, Action::SafeZones, s.safe_zones);
    check_item(ui, s, Action::TransparencyGrid, s.viewer.transparency_grid);
    ui.separator();
    menu_item(ui, s, Action::ImportFile);
    menu_item(ui, s, Action::ImportAudio);
    menu_item(ui, s, Action::DetectTempo);
    menu_item(ui, s, Action::CompSettings);
    menu_item(ui, s, Action::Export);
}

/// Menu de la règle temporelle, au temps `t` sous le curseur.
pub fn ruler_menu(ui: &mut egui::Ui, s: &mut State, t: f64) {
    let t = s.frame_time(t.max(0.0));
    ui.label(
        RichText::new(crate::ruler::timecode(t, s.fps()))
            .weak()
            .monospace(),
    );
    ui.separator();
    if ui.button("Aller ici").clicked() {
        s.seek(t);
        ui.close();
    }
    if ui.button("Ajouter un marqueur ici").clicked() {
        s.seek(t);
        s.request(Action::AddMarker);
        ui.close();
    }
    ui.separator();
    if ui.button("Début de la zone de travail ici").clicked() {
        s.seek(t);
        s.request(Action::WorkStart);
        ui.close();
    }
    if ui.button("Fin de la zone de travail ici").clicked() {
        s.seek(t);
        s.request(Action::WorkEnd);
        ui.close();
    }
    menu_item(ui, s, Action::ClearWorkArea);
    ui.separator();
    check_item(ui, s, Action::Snapping, s.snapping);
    check_item(ui, s, Action::ShowWaveform, s.timeline.show_waveform);
}

/// Menu d'une composition du panneau Projet.
pub fn project_comp_menu(ui: &mut egui::Ui, s: &mut State, id: &str) {
    if ui.button("Ouvrir dans le viewer").clicked() {
        s.open_comp(id);
        ui.close();
    }
    if ui.button("Réglages de la composition… (Ctrl+K)").clicked() {
        s.open_comp(id);
        s.comp_settings = true;
        ui.close();
    }
    if ui.button("Dupliquer la composition").clicked() {
        let new_id = format!("{id}_copie");
        let id = id.to_owned();
        s.doc.edit_project("Dupliquer la composition", |p| {
            if let Some(mut c) = p.comps.get(&id).cloned() {
                c.name = format!("{} copie", c.name);
                let mut nid = new_id.clone();
                let mut k = 2;
                while p.comps.contains_key(&nid) {
                    nid = format!("{new_id}{k}");
                    k += 1;
                }
                p.comps.insert(nid, c);
            }
        });
        ui.close();
    }
    let can_delete = s.doc.project.comps.len() > 1;
    if ui
        .add_enabled(can_delete, egui::Button::new("Supprimer la composition"))
        .clicked()
    {
        let id = id.to_owned();
        s.doc.edit_project("Supprimer la composition", |p| {
            p.comps.remove(&id);
        });
        if s.doc.comp_id == id
            && let Some(first) = s.doc.project.comps.keys().next().cloned()
        {
            s.open_comp(&first);
        }
        ui.close();
    }
    ui.separator();
    project_menu(ui, s);
}

/// Menu du fond du panneau Projet.
pub fn project_menu(ui: &mut egui::Ui, s: &mut State) {
    if ui.button("Nouvelle composition").clicked() {
        s.new_comp();
        ui.close();
    }
    menu_item(ui, s, Action::ImportFile);
    menu_item(ui, s, Action::ImportAudio);
    menu_item(ui, s, Action::ImportSvg);
    menu_item(ui, s, Action::Assistant);
}

/// Fenêtre de renommage (Entrée sur un calque, comme AE).
pub fn rename_window(ctx: &egui::Context, s: &mut State) {
    let Some((i, mut name)) = s.rename.take() else {
        return;
    };
    let mut done = false;
    let mut cancel = false;
    egui::Modal::new(egui::Id::unique("renommer")).show(ctx, |ui| {
        ui.label("Nom du calque");
        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(280.0));
        r.request_focus();
        let (enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        ui.horizontal(|ui| {
            done = ui.button("OK").clicked() || enter;
            cancel = ui.button("Annuler").clicked() || esc;
        });
    });
    if done {
        let name = name.trim().to_owned();
        if !name.is_empty() {
            s.doc.edit("Renommer le calque", |c| {
                if let Some(l) = c.layers.get_mut(i) {
                    l.name = name;
                }
            });
        }
    } else if !cancel {
        s.rename = Some((i, name));
    }
}

/// Sous-menu des transitions calées sur le temps, posées sur la coupe du calque `i` (sa fin,
/// sinon son début).
fn transition_menu(ui: &mut egui::Ui, s: &mut State, comp: &kinetik_core::Composition, i: usize) {
    use crate::transitions::{self, Transition};
    let cut = transitions::find_cut(comp, i);
    ui.add_enabled_ui(cut.is_some(), |ui| {
        ui.menu_button("Transition sur la coupe", |ui| {
            let Some(cut) = cut else { return };
            for tr in Transition::ALL {
                ui.menu_button(tr.label(), |ui| {
                    for (label, beats) in [("½ temps", 0.5), ("1 temps", 1.0)] {
                        if ui.button(label).clicked() {
                            let mut sel = None;
                            s.doc.edit(&format!("Transition {}", tr.label()), |c| {
                                sel = transitions::apply(c, tr, cut, beats);
                            });
                            if let Some(k) = sel {
                                s.doc.selection.only_layer(k);
                            }
                            s.set_status(format!(
                                "Transition {} sur la coupe de {:.2} s",
                                tr.label(),
                                cut.2
                            ));
                            ui.close();
                        }
                    }
                });
            }
        })
        .response
        .on_disabled_hover_text("Aucun calque ne commence là où celui-ci finit");
    });
}
