//! Fenêtre de l'assistant « paroles → animation » (phase 9) : coller les paroles, choisir la
//! musique et le template ; le montage est placé sur la grille de temps de la musique.

use super::State;
use crate::doc::Document;
use eframe::egui;
use std::path::PathBuf;

/// Saisie de l'assistant.
#[derive(Debug, Clone)]
pub struct Form {
    pub template: usize,
    pub lyrics: String,
    pub music: Option<PathBuf>,
    pub seconds: f64,
    pub bpm: f64,
    pub title: String,
    pub status: String,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            template: 0,
            lyrics: String::new(),
            music: None,
            seconds: 20.0,
            bpm: 120.0,
            title: String::new(),
            status: String::new(),
        }
    }
}

/// Montage de la saisie : projet, et ligne d'état.
fn build(f: &Form) -> Result<(kinetik_core::Project, String), String> {
    let styles = kinetik_templates::style::all();
    let style = styles
        .get(f.template)
        .cloned()
        .ok_or("template introuvable")?;
    let lines: Vec<String> = f
        .lyrics
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        return Err("Collez au moins une ligne de paroles.".into());
    }
    let mut req = kinetik_templates::Request::new(style, lines, f.bpm);
    req.seconds = f.seconds;
    req.title = (!f.title.trim().is_empty()).then(|| f.title.trim().to_owned());
    let mut status = format!("{:.0} BPM", f.bpm);
    if let Some(m) = &f.music {
        let clip = kinetik_audio::decode_file(m).map_err(|e| format!("{} : {e}", m.display()))?;
        let track = kinetik_audio::TrackAnalysis::new(&clip.mono(), clip.sample_rate);
        let start = track
            .sections
            .iter()
            .filter(|s| s.time + f.seconds <= track.duration)
            .max_by(|a, b| a.energy.total_cmp(&b.energy))
            .map_or_else(|| track.grid.bar_time(1), |s| s.time);
        req.bpm = track.grid.bpm;
        req.music = Some((m.to_string_lossy().into_owned(), start));
        status = format!("{:.2} BPM, à partir de {start:.2} s", track.grid.bpm);
    }
    let mut fonts = kinetik_text::FontDb::new().map_err(|e| e.to_string())?;
    Ok((kinetik_templates::generate(&req, &mut fonts), status))
}

/// Fenêtre de l'assistant (si ouverte).
pub fn window(ctx: &egui::Context, s: &mut State) {
    let Some(mut f) = s.assistant.take() else {
        return;
    };
    let mut open = true;
    let mut generate = false;
    egui::Window::new("Assistant paroles → animation")
        .open(&mut open)
        .default_width(460.0)
        .show(ctx, |ui| {
            let styles = kinetik_templates::style::all();
            egui::ComboBox::from_label("Template")
                .selected_text(styles.get(f.template).map_or("", |s| s.name))
                .show_ui(ui, |ui| {
                    for (i, st) in styles.iter().enumerate() {
                        ui.selectable_value(&mut f.template, i, st.name);
                    }
                });
            ui.label("Paroles (une ligne par phrase) :");
            ui.add(
                egui::TextEdit::multiline(&mut f.lyrics)
                    .desired_rows(5)
                    .desired_width(f32::INFINITY)
                    .hint_text("ねえ、今夜\n聞かせて その声で…"),
            );
            ui.horizontal(|ui| {
                if ui.button("Musique…").clicked()
                    && let Some(p) = rfd::FileDialog::new()
                        .add_filter("Audio", &["mp3", "wav", "flac", "m4a", "aac", "ogg"])
                        .pick_file()
                {
                    f.music = Some(p);
                }
                match &f.music {
                    Some(p) => ui.label(
                        p.file_name()
                            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                    ),
                    None => ui.label(egui::RichText::new("aucune : tempo fixe").weak()),
                };
            });
            if f.music.is_none() {
                ui.add(egui::Slider::new(&mut f.bpm, 60.0..=180.0).text("BPM"));
            }
            ui.add(egui::Slider::new(&mut f.seconds, 8.0..=60.0).text("durée (s)"));
            ui.horizontal(|ui| {
                ui.label("Titre de fin");
                ui.text_edit_singleline(&mut f.title);
            });
            if ui.button("Générer le montage").clicked() {
                generate = true;
            }
            if !f.status.is_empty() {
                ui.label(egui::RichText::new(&f.status).weak());
            }
        });
    if generate {
        match build(&f) {
            Ok((project, status)) => {
                s.doc = Document::new(project, None);
                s.document_loaded();
                s.set_status(format!("Montage généré ({status})"));
                return;
            }
            Err(e) => f.status = e,
        }
    }
    if open {
        s.assistant = Some(f);
    }
}
