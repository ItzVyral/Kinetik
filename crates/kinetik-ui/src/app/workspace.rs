//! Espaces de travail d'AE (Par défaut, Animation, Apprendre, Minimal, plus Montage) et panneaux Aperçu et
//! Info (`08-interface-et-raccourcis.md` §1).

use super::{State, Tab};
use eframe::egui::{self, Color32, RichText};
use egui_dock::{DockState, NodeIndex};

/// Espaces de travail proposés dans la barre d'outils.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    Default,
    Animation,
    Learn,
    Minimal,
    Cutting,
}

impl Workspace {
    pub const ALL: [Workspace; 5] = [
        Workspace::Default,
        Workspace::Animation,
        Workspace::Cutting,
        Workspace::Learn,
        Workspace::Minimal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Workspace::Default => "Par défaut",
            Workspace::Animation => "Animation",
            Workspace::Learn => "Apprendre",
            Workspace::Minimal => "Minimal",
            Workspace::Cutting => "Montage",
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Workspace::Default => "Projet, Composition, Aperçu, Effets & presets, Timeline",
            Workspace::Animation => "Grande timeline et propriétés, pour régler les keyframes",
            Workspace::Learn => "Guide pas à pas pour débuter, presets en grand",
            Workspace::Minimal => "Composition et timeline seulement",
            Workspace::Cutting => {
                "Bibliothèque de clips et montage multipiste (ripple, roll, slip…)"
            }
        }
    }

    /// Disposition des panneaux.
    pub fn layout(self) -> DockState<Tab> {
        let mut dock = DockState::new(vec![Tab::Viewer]);
        let surface = dock.main_surface_mut();
        match self {
            Workspace::Default => {
                let [top, _] =
                    surface.split_below(NodeIndex::root(), 0.60, vec![Tab::Timeline, Tab::Cutting]);
                let [viewer, left] = surface.split_left(top, 0.19, vec![Tab::Project, Tab::Info]);
                surface.split_below(left, 0.42, vec![Tab::Library]);
                let [_, right] = surface.split_right(viewer, 0.74, vec![Tab::Preview]);
                surface.split_below(
                    right,
                    0.22,
                    vec![Tab::Presets, Tab::Properties, Tab::History],
                );
            }
            Workspace::Animation => {
                let [top, _] =
                    surface.split_below(NodeIndex::root(), 0.45, vec![Tab::Timeline, Tab::Cutting]);
                let [_, right] =
                    surface.split_right(top, 0.62, vec![Tab::Properties, Tab::History]);
                surface.split_below(right, 0.7, vec![Tab::Preview]);
            }
            Workspace::Learn => {
                let [top, _] =
                    surface.split_below(NodeIndex::root(), 0.62, vec![Tab::Timeline, Tab::Cutting]);
                let [viewer, _] = surface.split_left(top, 0.24, vec![Tab::Learn]);
                surface.split_right(viewer, 0.70, vec![Tab::Presets, Tab::Properties]);
            }
            Workspace::Minimal => {
                surface.split_below(NodeIndex::root(), 0.62, vec![Tab::Timeline, Tab::Cutting]);
            }
            Workspace::Cutting => {
                let [top, _] =
                    surface.split_below(NodeIndex::root(), 0.55, vec![Tab::Cutting, Tab::Timeline]);
                let [viewer, _] = surface.split_left(top, 0.28, vec![Tab::Library, Tab::Project]);
                surface.split_right(viewer, 0.75, vec![Tab::Properties, Tab::Preview]);
            }
        }
        dock
    }
}

/// Boutons des espaces de travail (à droite de la barre d'outils, comme AE).
pub fn workspaces(ui: &mut egui::Ui, dock: &mut DockState<Tab>) {
    // Disposés de droite à gauche.
    for w in Workspace::ALL.iter().rev() {
        if ui
            .add(egui::Button::new(w.label()).frame(false))
            .on_hover_text(w.tip())
            .clicked()
        {
            *dock = w.layout();
        }
    }
    ui.label(RichText::new("Espace de travail :").color(Color32::GRAY));
}

/// Panneau Aperçu d'AE : transport, boucle, résolution de l'aperçu.
pub fn preview(ui: &mut egui::Ui, s: &mut State) {
    use super::Action;
    ui.horizontal(|ui| {
        let big = |t: &str| RichText::new(t).size(18.0);
        for (label, tip, a) in [
            ("⏮", "Première image (Origine)", Action::GoStart),
            ("⏪", "Image précédente (Pg. préc.)", Action::PrevFrame),
        ] {
            if ui.button(big(label)).on_hover_text(tip).clicked() {
                s.request(a);
            }
        }
        if ui
            .button(big(if s.playing { "⏸" } else { "▶" }))
            .on_hover_text("Lecture / pause (Espace)")
            .clicked()
        {
            s.request(Action::PlayPause);
        }
        for (label, tip, a) in [
            ("⏩", "Image suivante (Pg. suiv.)", Action::NextFrame),
            ("⏭", "Dernière image (Fin)", Action::GoEnd),
        ] {
            if ui.button(big(label)).on_hover_text(tip).clicked() {
                s.request(a);
            }
        }
    });
    ui.separator();
    egui::Grid::new("apercu").num_columns(2).show(ui, |ui| {
        ui.label("Résolution");
        let mut auto = s.resolution.is_none();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut auto, "Auto").changed() {
                s.resolution = if auto {
                    None
                } else {
                    Some(s.effective_resolution())
                };
            }
            for r in kinetik_render::Resolution::ALL {
                let on = s.effective_resolution() == r;
                if ui
                    .selectable_label(on, r.label())
                    .on_hover_text("Moins de pixels : lecture plus fluide")
                    .clicked()
                {
                    s.resolution = Some(r);
                }
            }
        });
        ui.end_row();
        ui.label("Zone lue");
        let (a, b) = s.work_range();
        ui.label(format!(
            "{} → {}{}",
            crate::ruler::timecode(a, s.fps()),
            crate::ruler::timecode(b, s.fps()),
            if s.work_area.is_some() {
                ""
            } else {
                " (toute la comp)"
            }
        ))
        .on_hover_text("B / N : début et fin de la zone de travail");
        ui.end_row();
        ui.label("Pré-rendu");
        ui.label(format!(
            "{} fil(s) en arrière-plan, {} image(s) en cache",
            s.prefetch_workers(),
            s.cached_frames().len()
        ))
        .on_hover_text(
            "Pendant la lecture, les images suivantes sont calculées sur les autres cœurs \
             (barre verte de la timeline).",
        );
        ui.end_row();
        if s.playing {
            ui.label("Cadence");
            ui.label(format!("{:.1} / {:.0} i/s", s.perf.fps(), s.fps().fps()));
            ui.end_row();
        }
    });
}

/// Panneau Info d'AE : temps, image, mesure, calque sélectionné.
pub fn info(ui: &mut egui::Ui, s: &mut State) {
    let fps = s.fps();
    egui::Grid::new("info")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            ui.label("Temps");
            ui.monospace(crate::ruler::timecode(s.time, fps));
            ui.end_row();
            ui.label("Image");
            ui.monospace(format!("{}", fps.time_to_frame(s.time)));
            ui.end_row();
            if let Some(tempo) = s.tempo() {
                ui.label("Mesure");
                ui.monospace(format!(
                    "{}  ({:.2} BPM)",
                    crate::ruler::bar_beat_label(s.time, &tempo),
                    tempo.bpm
                ));
                ui.end_row();
            }
            if let Some(c) = s.doc.comp() {
                ui.label("Composition");
                ui.label(format!(
                    "{} × {}, {:.3} i/s, {:.2} s",
                    c.size.0,
                    c.size.1,
                    c.fps.fps(),
                    c.duration
                ));
                ui.end_row();
                let tempo = c.tempo;
                if let Some(l) = s.selected_layer().and_then(|i| c.layers.get(i)) {
                    ui.label("Calque");
                    ui.label(format!("{} ({})", l.name, super::layer_label(&l.kind)));
                    ui.end_row();
                    ui.label("Entrée / sortie");
                    ui.monospace(format!(
                        "{} → {}",
                        crate::ruler::timecode(l.in_time(tempo.as_ref()), fps),
                        crate::ruler::timecode(l.out_time(tempo.as_ref(), c.duration), fps)
                    ));
                    ui.end_row();
                }
            }
            ui.label("Rendu");
            ui.label(format!("{:.1} ms par image", s.perf.render * 1000.0));
            ui.end_row();
        });
}
