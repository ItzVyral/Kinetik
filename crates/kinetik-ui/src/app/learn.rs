//! Pour débuter sans connaître After Effects : guide pas à pas (panneau Apprendre) et
//! « Mots sur le tempo », qui pose un texte mot par mot sur les temps de la musique, dans le
//! style de NIGHT DANCER.

use super::{Action, State};
use crate::edit::{self, PRESETS, Split, WordsOnBeats};
use eframe::egui::{self, Color32, RichText};
use kinetik_core::{Color, LayerKind};
use std::path::PathBuf;

/// Formulaire de « Mots sur le tempo ».
#[derive(Debug, Clone)]
pub struct WordsForm {
    pub text: String,
    pub split: Split,
    pub step_beats: f64,
    /// Indice dans [`PRESETS`] (`None` : sans animation).
    pub preset: Option<usize>,
    pub size: f64,
    pub color: [u8; 3],
    pub accent: bool,
    pub accent_color: [u8; 3],
    /// Template (identifiant) : polices, couleurs et animations du template.
    pub template: Option<&'static str>,
    /// Avec un template : la composition prend aussi sa couleur de fond.
    pub template_bg: bool,
}

impl Default for WordsForm {
    fn default() -> Self {
        Self {
            text: String::new(),
            split: Split::Word,
            step_beats: 1.0,
            preset: PRESETS.iter().position(|(_, id)| *id == "KineticHit"),
            size: 160.0,
            color: [0x11, 0x11, 0x13],
            accent: true,
            accent_color: [0xFF, 0x73, 0x00],
            template: None,
            template_bg: true,
        }
    }
}

/// Exemples livrés (`examples/` du dépôt, ou `/usr/share/kinetik/examples`).
fn examples_dir() -> Option<PathBuf> {
    kinetik_text::fonts::bundled_font_dirs()
        .into_iter()
        .filter_map(|d| {
            let up = d.parent()?;
            [up.join("examples"), up.parent()?.join("examples")]
                .into_iter()
                .find(|e| e.join("night-dancer.kinetik").is_file())
        })
        .next()
}

fn step_title(ui: &mut egui::Ui, n: u32, title: &str, done: bool) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let (mark, color) = if done {
            ("✔", Color32::from_rgb(120, 220, 120))
        } else {
            ("○", Color32::GRAY)
        };
        ui.label(RichText::new(mark).color(color).size(16.0));
        ui.label(RichText::new(format!("{n}. {title}")).strong().size(14.0));
    });
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(Color32::from_gray(170)));
}

/// Panneau Apprendre : les étapes d'une animation de typo cinétique, cochées au fil du projet.
pub fn panel(ui: &mut egui::Ui, s: &mut State) {
    ui.label(RichText::new("Typo cinétique en 6 étapes").heading());
    hint(
        ui,
        "Pas besoin de connaître After Effects : suivez les étapes, chaque bouton fait le travail. \
         Clic droit sur un calque ou dans le viewer pour plus d'actions.",
    );
    let comp = s.doc.comp();
    let has_music = comp.and_then(|c| c.audio.as_ref()).is_some();
    let has_tempo = comp.and_then(|c| c.tempo).is_some();
    let texts: Vec<usize> = comp
        .map(|c| {
            c.layers
                .iter()
                .enumerate()
                .filter(|(_, l)| matches!(l.kind, LayerKind::Text(_)))
                .map(|(i, _)| i)
                .collect()
        })
        .unwrap_or_default();
    let animated = comp.is_some_and(|c| {
        c.layers
            .iter()
            .any(|l| matches!(&l.kind, LayerKind::Text(t) if !t.animators.is_empty()))
    });
    let pulsing = comp.is_some_and(|c| c.layers.iter().any(|l| !l.expressions.is_empty()));

    if let Some(dir) = examples_dir()
        && ui
            .button("🎬 Ouvrir l'exemple NIGHT DANCER")
            .on_hover_text("Un projet complet à explorer et modifier")
            .clicked()
    {
        s.open_path(&dir.join("night-dancer.kinetik"));
    }

    step_title(ui, 1, "Ajouter la musique", has_music);
    hint(
        ui,
        "MP3, WAV, FLAC, M4A… La forme d'onde s'affiche dans la timeline.",
    );
    if ui.button("🎵 Importer une musique…").clicked() {
        s.request(Action::ImportAudio);
    }

    step_title(ui, 2, "Trouver le tempo", has_tempo);
    hint(
        ui,
        "Kinetik écoute la musique et place la grille des temps : tout ce que vous créez s'y \
         aimante.",
    );
    if ui
        .add_enabled(has_music, egui::Button::new("Détecter le tempo"))
        .clicked()
    {
        s.request(Action::DetectTempo);
    }

    step_title(ui, 3, "Écrire le texte sur le rythme", !texts.is_empty());
    hint(
        ui,
        "Tapez vos paroles : chaque mot apparaît sur un temps, à partir de la tête de lecture.",
    );
    ui.horizontal_wrapped(|ui| {
        if ui.button("Mots sur le tempo…").clicked() {
            s.words = Some(WordsForm::default());
        }
        if ui
            .button("✨ Montage complet…")
            .on_hover_text(
                "Assistant paroles → animation : tout un clip dans un style (Ctrl+Maj+L)",
            )
            .clicked()
        {
            s.request(Action::Assistant);
        }
    });

    step_title(ui, 4, "Choisir un style d'animation", animated);
    hint(
        ui,
        "Cliquez un style pour l'appliquer à tous les textes (panneau Effets & presets : \
         survol = aperçu en boucle).",
    );
    ui.horizontal_wrapped(|ui| {
        for (label, ident) in PRESETS {
            if ui
                .add_enabled(!texts.is_empty(), egui::Button::new(label).small())
                .clicked()
            {
                apply_to_texts(s, &texts, ident);
            }
        }
    });

    step_title(ui, 5, "Faire vibrer sur le beat", pulsing);
    hint(
        ui,
        "Sélectionnez un calque : il grossit à chaque temps, ou suit les basses.",
    );
    ui.horizontal_wrapped(|ui| {
        let any = !s.doc.selection.layers.is_empty();
        if ui
            .add_enabled(any, egui::Button::new("💓 Pulser sur le temps"))
            .clicked()
        {
            s.request(Action::PulseBeat);
        }
        if ui
            .add_enabled(
                any && has_music,
                egui::Button::new("🔊 Pulser sur les basses"),
            )
            .clicked()
        {
            s.request(Action::PulseBass);
        }
        if ui
            .add_enabled(
                has_music,
                egui::Button::new("Secousse caméra sur les temps"),
            )
            .on_hover_text("Toute la scène tremble sur chaque temps (ou les calques sélectionnés)")
            .clicked()
        {
            s.request(Action::BeatShake);
        }
    });

    step_title(ui, 6, "Exporter", false);
    hint(
        ui,
        "MP4 pour les réseaux, vertical 1080×1920 pour TikTok/Reels, GIF, ProRes transparent…",
    );
    if ui
        .button("📤 Ajouter à la file de rendu (Ctrl+M)")
        .clicked()
    {
        s.request(Action::Export);
    }

    ui.add_space(10.0);
    ui.separator();
    ui.label(RichText::new("Raccourcis essentiels").strong());
    egui::Grid::new("raccourcis").num_columns(2).show(ui, |ui| {
        for (k, what) in [
            ("Espace", "lecture / pause"),
            ("B / N", "début / fin de la zone lue"),
            ("J / K", "keyframe précédente / suivante"),
            ("U", "voir ce qui est animé"),
            ("F9", "adoucir les keyframes (Easy Ease)"),
            ("Ctrl+Z", "annuler"),
            ("Ctrl+P", "chercher une commande"),
        ] {
            ui.monospace(k);
            ui.label(what);
            ui.end_row();
        }
    });
}

/// Applique un preset à plusieurs calques texte, chacun à son propre début.
pub fn apply_to_texts(s: &mut State, layers: &[usize], ident: &str) {
    s.preview = None;
    s.doc.edit("Appliquer un style", |c| {
        let tempo = c.tempo;
        for &i in layers {
            if let Some(l) = c.layers.get_mut(i)
                && let Some(p) = edit::preset(ident, 0.0, tempo.as_ref())
            {
                edit::apply_preset(l, p);
            }
        }
    });
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_srgb8(c[0], c[1], c[2], 255)
}

/// Fenêtre « Mots sur le tempo ».
pub fn words_window(ctx: &egui::Context, s: &mut State) {
    let Some(mut form) = s.words.take() else {
        return;
    };
    let mut open = true;
    let mut create = false;
    let has_tempo = s.tempo().is_some();
    egui::Window::new("Mots sur le tempo")
        .open(&mut open)
        .default_pos(ctx.content_rect().center() - egui::vec2(210.0, 200.0))
        .resizable(true)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.label("Texte (une ligne par phrase) :");
            ui.add(
                egui::TextEdit::multiline(&mut form.text)
                    .hint_text("NIGHT DANCER\n今夜は踊ろう")
                    .desired_rows(5)
                    .desired_width(f32::INFINITY),
            );
            egui::Grid::new("mots").num_columns(2).show(ui, |ui| {
                ui.label("Découper");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut form.split, Split::Word, "un mot à la fois");
                    ui.radio_value(&mut form.split, Split::Line, "une ligne à la fois");
                });
                ui.end_row();
                ui.label("Rythme");
                ui.horizontal(|ui| {
                    for (b, label) in [
                        (0.5, "½ temps"),
                        (1.0, "1 temps"),
                        (2.0, "2 temps"),
                        (4.0, "1 mesure"),
                    ] {
                        ui.radio_value(&mut form.step_beats, b, label);
                    }
                });
                ui.end_row();
                ui.label("Template");
                let names = kinetik_templates::style::all();
                egui::ComboBox::from_id_salt("template-mots")
                    .selected_text(
                        form.template
                            .and_then(|id| names.iter().find(|st| st.id == id))
                            .map_or("Aucun (réglages ci-dessous)", |st| st.name),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut form.template,
                            None,
                            "Aucun (réglages ci-dessous)",
                        );
                        for st in &names {
                            ui.selectable_value(&mut form.template, Some(st.id), st.name);
                        }
                    })
                    .response
                    .on_hover_text(
                        "Polices, couleurs et animations d'un template : mot héros sur le \
                         premier temps de chaque mesure, mots de soutien entre les deux",
                    );
                ui.end_row();
                if form.template.is_some() {
                    ui.label("");
                    ui.checkbox(&mut form.template_bg, "fond de la composition aussi");
                    ui.end_row();
                }
                ui.label("Style");
                egui::ComboBox::from_id_salt("style-mots")
                    .selected_text(form.preset.map_or("Aucun", |i| PRESETS[i].0))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut form.preset, None, "Aucun");
                        for (i, (label, _)) in PRESETS.iter().enumerate() {
                            ui.selectable_value(&mut form.preset, Some(i), *label);
                        }
                    });
                ui.end_row();
                ui.label("Taille");
                ui.add(egui::Slider::new(&mut form.size, 40.0..=400.0).suffix(" px"));
                ui.end_row();
                ui.label("Couleur");
                ui.color_edit_button_srgb(&mut form.color);
                ui.end_row();
                ui.label("Accent");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut form.accent, "plus grand sur le 1er temps de la mesure");
                    ui.add_enabled_ui(form.accent, |ui| {
                        ui.color_edit_button_srgb(&mut form.accent_color);
                    });
                });
                ui.end_row();
            });
            let n = edit::split_text(&form.text, form.split).len();
            if !has_tempo {
                ui.colored_label(
                    Color32::from_rgb(255, 170, 60),
                    "Pas encore de tempo : 120 BPM par défaut. Importez une musique puis \
                     « Détecter le tempo » pour caler sur votre morceau.",
                );
            }
            ui.label(
                RichText::new("Début : premier temps après la tête de lecture.")
                    .small()
                    .color(Color32::GRAY),
            );
            if ui
                .add_enabled(n > 0, egui::Button::new(format!("Créer {n} calque(s)")))
                .clicked()
            {
                create = true;
            }
        });
    if create {
        let opts = WordsOnBeats {
            text: form.text.clone(),
            split: form.split,
            start: s.time,
            step_beats: form.step_beats,
            preset: form.preset.map(|i| PRESETS[i].1),
            size: form.size,
            color: rgb(form.color),
            accent: form.accent.then(|| rgb(form.accent_color)),
            template: form.template,
        };
        let mut count = 0;
        let bg = form
            .template
            .filter(|_| form.template_bg)
            .and_then(kinetik_templates::style::find)
            .and_then(|st| Color::from_hex(st.bg).ok());
        s.doc.edit("Mots sur le tempo", |c| {
            if let Some(bg) = bg {
                c.bg = bg;
            }
            let layers = edit::words_on_beats(c, &opts);
            count = layers.len();
            for l in layers {
                edit::insert_layer(c, l);
            }
        });
        s.doc.selection.clear();
        for i in 0..count {
            s.doc.selection.layers.insert(i);
        }
        s.set_status(format!(
            "{count} calque(s) posé(s) sur le tempo : Espace pour voir"
        ));
        return;
    }
    if open {
        s.words = Some(form);
    }
}
