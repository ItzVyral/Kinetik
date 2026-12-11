//! Bibliothèque de clips : les médias vidéo et image du projet en vignettes, aperçu qui défile
//! au survol, moniteur source avec points d'entrée et de sortie (I, O), glisser vers la
//! timeline ou le viewer.

use super::State;
use crate::edit;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Clip glissé depuis la bibliothèque (identifiant d'asset).
#[derive(Debug, Clone)]
pub struct DraggedClip(pub String);

/// Résultat attendu d'un découpage en plans (rempli par son fil).
pub type ShotsSlot = Arc<Mutex<Option<Result<Vec<(f64, f64)>, String>>>>;

/// État du panneau.
#[derive(Debug, Clone, Default)]
pub struct LibraryState {
    /// Clip affiché dans le moniteur source.
    pub selected: Option<String>,
    /// Instant du média sous la tête de lecture du moniteur (s).
    pub scrub: f64,
    /// Le pointeur est sur le panneau (I et O posent alors les points du clip).
    pub hovered: bool,
    /// Découpage en plans en cours : clip et résultat attendu.
    pub shots: Option<(String, ShotsSlot)>,
}

const CARD_W: f32 = 168.0;

/// Clip de la bibliothèque : identifiant, chemin, durée, points I/O.
type Clip = (String, Option<PathBuf>, Option<f64>, Option<(f64, f64)>);

/// Médias vidéo et image du projet.
fn clips(s: &State) -> Vec<Clip> {
    s.doc
        .project
        .assets
        .iter()
        .filter(|(_, a)| a.size.is_some())
        .map(|(id, a)| (id.clone(), s.media_path(id), a.duration, a.marks))
        .collect()
}

fn timecode(t: f64) -> String {
    let t = t.max(0.0);
    format!("{}:{:05.2}", (t / 60.0).floor() as u64, t % 60.0)
}

/// Pose le point d'entrée (`out` faux) ou de sortie du clip affiché, à l'instant du moniteur.
pub fn set_mark(s: &mut State, out: bool) {
    let Some(id) = s.library.selected.clone() else {
        return;
    };
    let t = s.library.scrub;
    let Some(dur) = s.doc.project.assets.get(&id).and_then(|a| a.duration) else {
        return;
    };
    let (a, b) = s
        .doc
        .project
        .assets
        .get(&id)
        .and_then(|a| a.marks)
        .unwrap_or((0.0, dur));
    let marks = if out {
        (a.min(t), t.max(a))
    } else {
        (t.min(b), b.max(t))
    };
    s.doc.edit_project("Points du clip", |p| {
        if let Some(asset) = p.assets.get_mut(&id) {
            asset.marks = Some(marks);
        }
    });
}

/// Ajoute le clip `id` à la comp active à l'instant `t` (ses points I/O).
pub fn place(s: &mut State, id: &str, t: f64) {
    let comp_id = s.doc.comp_id.clone();
    let t = s.frame_time(t.max(0.0));
    let mut done = false;
    s.doc.edit_project("Ajouter un clip", |p| {
        done = edit::place_clip(p, &comp_id, id, None, t).is_some();
    });
    if done {
        s.doc.selection.only_layer(0);
        s.set_status(format!(
            "Clip ajouté à {}",
            crate::ruler::timecode(t, s.fps())
        ));
    }
}

/// Importe des fichiers dans la bibliothèque (sans calque).
fn import(s: &mut State) {
    let Some(paths) = rfd::FileDialog::new()
        .add_filter(
            "Vidéos et images",
            &[
                "mp4", "mov", "webm", "mkv", "avi", "m4v", "gif", "png", "jpg", "jpeg", "webp",
            ],
        )
        .pick_files()
    else {
        return;
    };
    let dir = s
        .doc
        .path
        .as_ref()
        .and_then(|d| d.parent())
        .map(std::path::Path::to_owned);
    for p in paths {
        match kinetik_render::footage::probe(&p) {
            Ok(info) => {
                let media = edit::MediaFacts {
                    size: (info.width, info.height),
                    duration: info.fps.zip(info.frames).map(|(fps, n)| n as f64 / fps),
                };
                let mut id = String::new();
                s.doc.edit_project("Importer dans la bibliothèque", |proj| {
                    id = edit::add_media(proj, &p, dir.as_deref(), media);
                });
                s.library.selected = Some(id);
                s.library.scrub = 0.0;
            }
            Err(e) => s.set_status(format!("Import impossible : {e}")),
        }
    }
}

/// Montage automatique des clips vidéo de la bibliothèque sur la musique de la comp active.
pub fn auto_montage(s: &mut State) {
    let ids: Vec<String> = clips(s)
        .into_iter()
        .filter(|c| c.2.is_some())
        .map(|c| c.0)
        .collect();
    let comp_id = s.doc.comp_id.clone();
    let without_hits = s.doc.comp().is_some_and(|c| c.hits.is_empty());
    let mut made = None;
    s.doc.edit_project("Montage auto", |p| {
        made = crate::montage::auto_montage(p, &comp_id, &ids);
    });
    if let Some(id) = made {
        s.open_comp(&id);
        s.set_status(if without_hits {
            "Montage auto prêt (plans de 4 temps : détectez les frappes pour qu'il suive l'énergie)"
        } else {
            "Montage auto prêt : coupes sur les temps, sur la grosse caisse quand ça s'emballe"
        });
    }
}

/// Fin du découpage en plans : un clip par plan (même fichier, points d'entrée et de sortie).
pub fn poll_shots(s: &mut State) {
    let Some((id, slot)) = s.library.shots.as_ref() else {
        return;
    };
    let Some(result) = slot.lock().ok().and_then(|mut o| o.take()) else {
        return;
    };
    let id = id.clone();
    s.library.shots = None;
    match result {
        Ok(shots) if shots.len() > 1 => {
            let n = shots.len();
            s.doc.edit_project("Découper en plans", |p| {
                let Some(base) = p.assets.get(&id).cloned() else {
                    return;
                };
                let stem = std::path::Path::new(&base.path)
                    .file_stem()
                    .map_or_else(|| id.clone(), |x| x.to_string_lossy().into_owned());
                for (k, (a, b)) in shots.iter().enumerate() {
                    let mut asset = base.clone();
                    asset.marks = Some((*a, *b));
                    asset.label = Some(format!("{stem} — plan {}", k + 1));
                    p.assets.insert(format!("{id}_plan{:03}", k + 1), asset);
                }
            });
            s.set_status(format!("{n} plans ajoutés à la bibliothèque"));
        }
        Ok(_) => s.set_status("Un seul plan détecté"),
        Err(e) => s.set_status(format!("Découpage en plans : {e}")),
    }
}

/// Panneau Bibliothèque.
pub fn panel(ui: &mut egui::Ui, s: &mut State) {
    s.library.hovered = ui.rect_contains_pointer(ui.max_rect());
    let list = clips(s);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Bibliothèque").strong());
        if ui.button("Importer…").clicked() {
            import(s);
        }
        let videos = list.iter().filter(|c| c.2.is_some()).count();
        let music = s
            .doc
            .comp()
            .is_some_and(|c| c.audio.is_some() && c.tempo.is_some());
        if ui
            .add_enabled(videos > 0, egui::Button::new("Edit anime…"))
            .on_hover_text("Musique et clips déposés : un edit complet dans le style choisi")
            .clicked()
        {
            s.anime_edit = Some(crate::anime_edit::Style::Energetic);
        }
        if ui
            .add_enabled(videos > 0 && music, egui::Button::new("Montage auto"))
            .on_hover_text(
                "Monte les clips de la bibliothèque sur la musique : coupes sur les temps, plus \
                 rapides quand la musique s'emballe (frappes détectées), dans une nouvelle comp",
            )
            .on_disabled_hover_text("Il faut des clips vidéo et une musique avec son tempo")
            .clicked()
        {
            auto_montage(s);
        }
    });
    if list.is_empty() {
        ui.label(
            RichText::new(
                "Importez des clips ici (sans les ajouter à la comp), survolez-les pour les \
                 parcourir, posez les points I et O, puis glissez-les dans la timeline.",
            )
            .small()
            .color(Color32::GRAY),
        );
        return;
    }
    // Moniteur source du clip choisi.
    if let Some(id) = s.library.selected.clone()
        && let Some((_, path, dur, marks)) = list.iter().find(|c| c.0 == id).cloned()
    {
        monitor(ui, s, &id, path, dur, marks);
        ui.separator();
    }
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (id, path, dur, marks) in list {
                card(ui, s, &id, path, dur, marks);
            }
        });
    });
}

/// Moniteur source : grande image, barre de lecture avec la plage I/O, boutons.
fn monitor(
    ui: &mut egui::Ui,
    s: &mut State,
    id: &str,
    path: Option<PathBuf>,
    dur: Option<f64>,
    marks: Option<(f64, f64)>,
) {
    let dur = dur.unwrap_or(0.0);
    let w = ui.available_width().min(520.0);
    let h = w * 9.0 / 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    ui.painter().rect_filled(rect, 2.0, Color32::BLACK);
    if let Some(p) = &path
        && let Some(tex) = s.thumbs.frame(p, s.library.scrub)
    {
        let [tw, th] = tex.resolution();
        let k = (w / tw as f32).min(h / th as f32);
        let r = Rect::from_center_size(rect.center(), Vec2::new(tw as f32 * k, th as f32 * k));
        ui.painter().image(
            tex.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    if dur > 0.0 {
        // Barre de lecture : clic ou glisser pour parcourir, plage I/O en orange.
        let (bar, resp) = ui.allocate_exact_size(Vec2::new(w, 16.0), Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(bar, 2.0, Color32::from_gray(45));
        let x = |t: f64| bar.left() + (t / dur) as f32 * bar.width();
        if let Some((a, b)) = marks {
            p.rect_filled(
                Rect::from_min_max(Pos2::new(x(a), bar.top()), Pos2::new(x(b), bar.bottom())),
                2.0,
                super::theme::ACCENT.gamma_multiply(0.7),
            );
        }
        p.vline(
            x(s.library.scrub),
            bar.y_range(),
            Stroke::new(2.0, Color32::WHITE),
        );
        if let Some(pos) = resp.interact_pointer_pos() {
            s.library.scrub = (f64::from((pos.x - bar.left()) / bar.width()) * dur).clamp(0.0, dur);
        }
        let (a, b) = marks.unwrap_or((0.0, dur));
        ui.horizontal(|ui| {
            ui.monospace(timecode(s.library.scrub));
            if ui.button("Entrée (I)").clicked() {
                set_mark(s, false);
            }
            if ui.button("Sortie (O)").clicked() {
                set_mark(s, true);
            }
            if marks.is_some() && ui.small_button("Effacer").clicked() {
                let id = id.to_owned();
                s.doc.edit_project("Points du clip", |p| {
                    if let Some(asset) = p.assets.get_mut(&id) {
                        asset.marks = None;
                    }
                });
            }
            ui.label(
                RichText::new(format!(
                    "{} → {} ({:.2} s)",
                    timecode(a),
                    timecode(b),
                    b - a
                ))
                .small()
                .color(Color32::GRAY),
            );
        });
    }
    ui.horizontal(|ui| {
        let busy = s.library.shots.is_some();
        if ui
            .add_enabled(!busy && dur > 0.0, egui::Button::new("Découper en plans"))
            .on_hover_text("Détecte les changements de plan : chaque plan devient un clip")
            .clicked()
            && let Some(p) = path.clone()
        {
            let slot = Arc::new(Mutex::new(None));
            let out = Arc::clone(&slot);
            std::thread::spawn(move || {
                let r = kinetik_vision::shots::detect(&p, &mut |_| true);
                if let Ok(mut o) = out.lock() {
                    *o = Some(r);
                }
            });
            s.library.shots = Some((id.to_owned(), slot));
        }
        if busy {
            ui.spinner();
            ui.label(RichText::new("Détection des plans…").small());
        }
    });
    if ui.button("Ajouter à la comp, au temps courant").clicked() {
        let t = s.time;
        place(s, id, t);
    }
}

/// Carte d'un clip : vignette qui défile au survol, nom, durée ; clic = moniteur,
/// glisser = vers la timeline.
fn card(
    ui: &mut egui::Ui,
    s: &mut State,
    id: &str,
    path: Option<PathBuf>,
    dur: Option<f64>,
    marks: Option<(f64, f64)>,
) {
    let size = Vec2::new(CARD_W, CARD_W * 9.0 / 16.0 + 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let img = Rect::from_min_size(rect.min, Vec2::new(CARD_W, CARD_W * 9.0 / 16.0));
    let p = ui.painter();
    p.rect_filled(img, 3.0, Color32::BLACK);
    let dur_v = dur.unwrap_or(0.0);
    // Survol : la position horizontale choisit l'instant du clip (« skimming »).
    let t = match resp.hover_pos() {
        Some(pos) if dur_v > 0.0 => f64::from((pos.x - img.left()) / img.width()) * dur_v,
        _ => marks.map_or(0.0, |m| m.0),
    };
    if let Some(pth) = &path
        && let Some(tex) = s.thumbs.frame(pth, t)
    {
        let [tw, th] = tex.resolution();
        let k = (img.width() / tw as f32).min(img.height() / th as f32);
        let r = Rect::from_center_size(img.center(), Vec2::new(tw as f32 * k, th as f32 * k));
        ui.painter().image(
            tex.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    let p = ui.painter();
    if resp.hovered() && dur_v > 0.0 {
        let x = img.left() + (t / dur_v) as f32 * img.width();
        p.vline(x, img.y_range(), Stroke::new(1.5, super::theme::ACCENT));
    }
    let selected = s.library.selected.as_deref() == Some(id);
    p.rect_stroke(
        img,
        3.0,
        Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected {
                super::theme::ACCENT
            } else {
                Color32::from_gray(70)
            },
        ),
        StrokeKind::Inside,
    );
    let name = s
        .doc
        .project
        .assets
        .get(id)
        .and_then(|a| a.label.clone())
        .or_else(|| {
            path.as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| id.to_owned());
    p.text(
        Pos2::new(rect.left() + 2.0, img.bottom() + 4.0),
        egui::Align2::LEFT_TOP,
        name,
        egui::FontId::proportional(11.5),
        Color32::from_gray(210),
    );
    let info = match (dur, marks) {
        (Some(_), Some((a, b))) => format!("{:.2} s (I/O)", b - a),
        (Some(d), None) => format!("{d:.2} s"),
        _ => "image".into(),
    };
    p.text(
        Pos2::new(rect.left() + 2.0, img.bottom() + 18.0),
        egui::Align2::LEFT_TOP,
        info,
        egui::FontId::monospace(10.0),
        Color32::GRAY,
    );
    if resp.clicked() {
        s.library.selected = Some(id.to_owned());
        s.library.scrub = t;
    }
    if resp.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), DraggedClip(id.to_owned()));
    }
    if resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

/// Fenêtre « Edit anime » : style, état de la musique et des frappes, création.
pub fn anime_window(ctx: &egui::Context, s: &mut State) {
    let Some(mut style) = s.anime_edit else {
        return;
    };
    let mut open = true;
    let mut go = false;
    let mut detect = false;
    let clips: Vec<String> = clips(s)
        .into_iter()
        .filter(|c| c.2.is_some())
        .map(|c| c.0)
        .collect();
    let comp = s.doc.comp();
    let music = comp.is_some_and(|c| c.audio.is_some() && c.tempo.is_some());
    let hits = comp.is_some_and(|c| !c.hits.is_empty());
    egui::Window::new("Edit anime")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .show(ctx, |ui| {
            ui.label("Déposez la musique et vos clips, choisissez un style : Kinetik monte tout.");
            ui.add_space(4.0);
            for st in crate::anime_edit::Style::ALL {
                ui.radio_value(&mut style, st, RichText::new(st.label()).strong());
                ui.label(RichText::new(st.description()).small().color(Color32::GRAY));
                ui.add_space(2.0);
            }
            ui.separator();
            let line = |ui: &mut egui::Ui, ok: bool, text: &str| {
                ui.label(if ok {
                    RichText::new(format!("✔ {text}")).color(Color32::from_rgb(120, 210, 140))
                } else {
                    RichText::new(format!("✖ {text}")).color(Color32::from_rgb(255, 140, 110))
                });
            };
            line(
                ui,
                !clips.is_empty(),
                &format!("{} clip(s) vidéo dans la bibliothèque", clips.len()),
            );
            line(ui, music, "musique attachée à la comp, tempo détecté");
            ui.horizontal(|ui| {
                line(
                    ui,
                    hits,
                    "frappes détectées (coupes et effets sur la grosse caisse)",
                );
                if !hits && music && s.hits_job.is_none() && ui.small_button("Détecter").clicked()
                {
                    detect = true;
                }
                if s.hits_job.is_some() {
                    ui.spinner();
                }
            });
            ui.add_space(4.0);
            go = ui
                .add_enabled(
                    music && !clips.is_empty(),
                    egui::Button::new("Créer l'edit"),
                )
                .clicked();
        });
    s.anime_edit = open.then_some(style);
    if detect {
        s.request(super::Action::DetectHits);
    }
    if go {
        let comp_id = s.doc.comp_id.clone();
        let mut made = None;
        s.doc.edit_project("Edit anime", |p| {
            made = crate::anime_edit::build(p, &comp_id, &clips, style);
        });
        if let Some(id) = made {
            s.open_comp(&id);
            s.anime_edit = None;
            s.set_status(format!(
                "Edit « {} » prêt : lecture (Espace) pour le voir, tout reste modifiable",
                style.label()
            ));
        }
    }
}
