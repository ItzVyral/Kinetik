//! File d'attente de rendu (Render Queue d'AE) : Ctrl+M y ajoute la composition active avec un
//! format prédéfini ; « Rendre » traite les éléments un par un en tâche de fond, sur un GPU
//! dédié, avec la musique de la composition. Formats : ceux de `kinetik_export::PRESETS`.

use super::State;
use eframe::egui;
use kinetik_core::Project;
use kinetik_export::{PRESETS, Preset, RenderSummary};
use kinetik_render::Renderer;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// État d'un élément de la file.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemStatus {
    /// En attente du prochain rendu.
    Queued,
    Rendering,
    Done(String),
    Failed(String),
}

/// Élément de la file : une composition, un format, un fichier.
#[derive(Debug, Clone)]
pub struct QueueItem {
    pub comp_id: String,
    pub comp_name: String,
    /// Indice dans [`PRESETS`].
    pub preset: usize,
    pub output: PathBuf,
    pub status: ItemStatus,
}

fn preset_at(i: usize) -> &'static Preset {
    PRESETS.get(i).unwrap_or(&PRESETS[0])
}

/// Rendu en cours.
#[derive(Debug)]
struct Running {
    index: usize,
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    result: Receiver<Result<RenderSummary, String>>,
}

/// File d'attente de rendu.
#[derive(Debug, Default)]
pub struct RenderQueue {
    pub items: Vec<QueueItem>,
    pub open: bool,
    running: Option<Running>,
    /// « Rendre » : enchaîner les éléments en attente.
    active: bool,
}

impl RenderQueue {
    /// Un rendu est en cours.
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Avancement du rendu en cours (0–1).
    pub fn progress(&self) -> Option<f32> {
        let r = self.running.as_ref()?;
        let total = r.total.load(Ordering::Relaxed).max(1);
        Some(r.done.load(Ordering::Relaxed) as f32 / total as f32)
    }
}

/// Nom de fichier sûr d'après un nom de composition.
fn file_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim_matches('-').to_owned();
    if s.is_empty() { "kinetik".into() } else { s }
}

/// Ajoute la composition active (Ctrl+M) avec le format du dernier élément, ou H.264.
pub fn add_active_comp(s: &mut State) {
    let Some(comp) = s.doc.comp() else {
        return;
    };
    let comp_name = comp.name.clone();
    let preset = s.queue.items.last().map_or(0, |i| i.preset);
    let output = preset_at(preset).output_path(&s.project_dir(), &file_stem(&comp_name));
    s.queue.items.push(QueueItem {
        comp_id: s.doc.comp_id.clone(),
        comp_name,
        preset,
        output,
        status: ItemStatus::Queued,
    });
    s.queue.open = true;
}

/// Rend `comp_id` vers `output` au format `preset` ; `done`/`total` suivent l'avancement et
/// `stop` l'interrompt.
fn render(
    project: &Project,
    comp_id: &str,
    dir: &Path,
    output: &Path,
    preset: &Preset,
    (done, total, stop): (&AtomicU64, &AtomicU64, &AtomicBool),
) -> Result<RenderSummary, String> {
    let mut renderer = Renderer::new().map_err(|e| e.to_string())?;
    kinetik_export::render_comp(
        project,
        comp_id,
        &mut renderer,
        output,
        &preset.options(dir),
        &mut |n, t| {
            done.store(n, Ordering::Relaxed);
            total.store(t, Ordering::Relaxed);
            !stop.load(Ordering::Relaxed)
        },
    )
}

/// Rend la composition `comp_id` en H.264 vers `output`, avec sa musique (chemins relatifs à
/// `dir`) ; `progress` reçoit le nombre d'images écrites.
pub fn export_video(
    project: &Project,
    comp_id: &str,
    dir: &Path,
    output: &Path,
    progress: &AtomicU64,
) -> Result<(), String> {
    let total = AtomicU64::new(0);
    let stop = AtomicBool::new(false);
    render(
        project,
        comp_id,
        dir,
        output,
        &PRESETS[0],
        (progress, &total, &stop),
    )
    .map(|_| ())
}

/// Lance le prochain élément en attente, s'il y en a un.
fn start_next(s: &mut State) {
    let Some(index) = s
        .queue
        .items
        .iter()
        .position(|i| i.status == ItemStatus::Queued)
    else {
        s.queue.active = false;
        return;
    };
    let item = &mut s.queue.items[index];
    item.status = ItemStatus::Rendering;
    let (comp_id, output) = (item.comp_id.clone(), item.output.clone());
    let preset = preset_at(item.preset);
    let project = s.doc.project.clone();
    let dir = s.project_dir();
    let done = Arc::new(AtomicU64::new(0));
    let total = Arc::new(AtomicU64::new(1));
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = channel();
    let (d, t, st) = (done.clone(), total.clone(), stop.clone());
    std::thread::spawn(move || {
        let _ = tx.send(render(
            &project,
            &comp_id,
            &dir,
            &output,
            preset,
            (&d, &t, &st),
        ));
    });
    s.queue.running = Some(Running {
        index,
        done,
        total,
        stop,
        result: rx,
    });
}

/// Suivi du rendu en cours (à chaque image de l'interface).
pub fn poll(s: &mut State) {
    let Some(r) = s.queue.running.as_ref() else {
        if s.queue.active {
            start_next(s);
        }
        return;
    };
    let Ok(result) = r.result.try_recv() else {
        return;
    };
    let index = r.index;
    s.queue.running = None;
    let (status, msg) = match result {
        Ok(sum) => {
            let what = if sum.frames == 0 {
                "Lottie".to_owned()
            } else {
                format!("{} images {}×{}", sum.frames, sum.size.0, sum.size.1)
            };
            let warn = if sum.warnings.is_empty() {
                String::new()
            } else {
                format!(" ({} avertissements)", sum.warnings.len())
            };
            (
                ItemStatus::Done(format!("{what}{warn}")),
                format!("Rendu terminé : {what}{warn}"),
            )
        }
        Err(e) => {
            if e == kinetik_export::STOPPED {
                s.queue.active = false;
            }
            (
                ItemStatus::Failed(e.clone()),
                format!("Échec du rendu : {e}"),
            )
        }
    };
    if let Some(item) = s.queue.items.get_mut(index) {
        item.status = status;
    }
    s.set_status(msg);
    if s.queue.active {
        start_next(s);
    }
}

/// Ligne d'un élément ; renvoie vrai si l'élément doit être retiré.
fn item_row(ui: &mut egui::Ui, k: usize, item: &mut QueueItem, progress: Option<f32>) -> bool {
    let editable = item.status != ItemStatus::Rendering;
    ui.label(&item.comp_name);
    ui.add_enabled_ui(editable, |ui| {
        let before = item.preset;
        egui::ComboBox::from_id_salt(("preset", k))
            .width(280.0)
            .selected_text(preset_at(item.preset).name)
            .show_ui(ui, |ui| {
                for (i, p) in PRESETS.iter().enumerate() {
                    ui.selectable_value(&mut item.preset, i, p.name);
                }
            });
        if item.preset != before {
            // Même dossier et même nom ; extension (ou dossier de séquence) du nouveau format.
            if let Some(mut dir) = item.output.parent().map(Path::to_owned) {
                if preset_at(before).ext == "png" {
                    dir.pop();
                }
                item.output = preset_at(item.preset).output_path(&dir, &file_stem(&item.comp_name));
            }
            item.status = ItemStatus::Queued;
        }
    });
    let name = item
        .output
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    if ui
        .add_enabled(editable, egui::Button::new(&name))
        .on_hover_text(item.output.display().to_string())
        .clicked()
    {
        let p = preset_at(item.preset);
        let mut dialog = rfd::FileDialog::new()
            .add_filter(p.name, &[p.ext])
            .set_file_name(&name);
        if let Some(dir) = item.output.parent() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(out) = dialog.save_file() {
            item.output = if out.extension().is_none() {
                out.with_extension(p.ext)
            } else {
                out
            };
            item.status = ItemStatus::Queued;
        }
    }
    match &item.status {
        ItemStatus::Queued => {
            ui.label("En attente");
        }
        ItemStatus::Rendering => {
            ui.add(
                egui::ProgressBar::new(progress.unwrap_or(0.0))
                    .desired_width(140.0)
                    .show_percentage(),
            );
        }
        ItemStatus::Done(m) => {
            ui.label(egui::RichText::new(format!("Terminé : {m}")).weak());
        }
        ItemStatus::Failed(e) => {
            ui.colored_label(egui::Color32::from_rgb(255, 120, 80), e);
        }
    }
    let remove = ui.add_enabled(editable, egui::Button::new("×")).clicked();
    ui.end_row();
    remove
}

/// Fenêtre « File d'attente de rendu ».
pub fn window(ctx: &egui::Context, s: &mut State) {
    if !s.queue.open {
        return;
    }
    let mut open = true;
    let (mut remove, mut render_all, mut stop, mut add) = (None, false, false, false);
    let busy = s.queue.busy();
    let progress = s.queue.progress();
    egui::Window::new("File d'attente de rendu")
        .open(&mut open)
        .default_width(760.0)
        .show(ctx, |ui| {
            if s.queue.items.is_empty() {
                ui.label(egui::RichText::new("Ajoutez la composition active avec Ctrl+M.").weak());
            }
            egui::Grid::new("render-queue")
                .num_columns(5)
                .striped(true)
                .show(ui, |ui| {
                    for (k, item) in s.queue.items.iter_mut().enumerate() {
                        if item_row(ui, k, item, progress) {
                            remove = Some(k);
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Ajouter la composition active").clicked() {
                    add = true;
                }
                let waiting = s.queue.items.iter().any(|i| i.status == ItemStatus::Queued);
                if busy {
                    stop = ui.button("Arrêter").clicked();
                } else {
                    render_all = ui
                        .add_enabled(waiting, egui::Button::new("Rendre"))
                        .clicked();
                }
            });
        });
    if let Some(k) = remove {
        s.queue.items.remove(k);
        if let Some(r) = s.queue.running.as_mut()
            && r.index > k
        {
            r.index -= 1;
        }
    }
    if add {
        add_active_comp(s);
    }
    if stop && let Some(r) = &s.queue.running {
        r.stop.store(true, Ordering::Relaxed);
        s.queue.active = false;
    }
    if render_all {
        s.queue.active = true;
        start_next(s);
    }
    s.queue.open = open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_are_file_safe() {
        assert_eq!(
            file_stem("Editorial Night — paroles"),
            "Editorial-Night---paroles"
        );
        assert_eq!(file_stem("夜/のすべて"), "夜-のすべて");
        assert_eq!(file_stem("///"), "kinetik");
    }
}
