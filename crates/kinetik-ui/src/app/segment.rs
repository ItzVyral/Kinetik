//! Détourage d'un personnage (clic droit › Détourer le personnage) : `kinetik-cli segment` en
//! sous-processus de priorité minimale (l'interface reste fluide, la machine aussi), puis copie
//! détourée ajoutée au-dessus du clip. Le modèle se télécharge depuis l'application. Le Roto
//! Brush (`kinetik-cli roto`, sans modèle) passe par le même chemin.

use super::State;
use crate::edit;
use eframe::egui::{self, RichText};
use kinetik_core::{LayerId, LayerKind};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Détourage en cours.
#[derive(Debug)]
pub struct Job {
    child: Child,
    /// (images faites, total, dernier message).
    progress: Arc<Mutex<(u64, u64, String)>>,
    comp: String,
    layer: LayerId,
    out: PathBuf,
    media_start: f64,
    /// Téléchargement du modèle (pas de calque à ajouter à la fin).
    download: bool,
}

impl Job {
    pub fn progress(&self) -> (u64, u64) {
        self.progress.lock().map_or((0, 0), |p| (p.0, p.1))
    }

    pub fn is_download(&self) -> bool {
        self.download
    }
}

/// `kinetik-cli` à côté de l'exécutable (installation, AppImage, build), sinon dans le PATH.
pub(super) fn cli() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("kinetik-cli")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("kinetik-cli"))
}

/// Commande de priorité minimale (`nice -n 19`) si `nice` existe.
pub(super) fn low_priority(program: &Path) -> Command {
    let nice = Path::new("/usr/bin/nice");
    if nice.is_file() {
        let mut c = Command::new(nice);
        c.args(["-n", "19"]).arg(program);
        c
    } else {
        Command::new(program)
    }
}

/// Lit la sortie d'erreur d'un sous-processus : « image n/total » met la progression à jour.
fn watch(child: &mut Child, progress: &Arc<Mutex<(u64, u64, String)>>) {
    let Some(mut err) = child.stderr.take() else {
        return;
    };
    let progress = Arc::clone(progress);
    std::thread::spawn(move || {
        let mut buf = [0u8; 512];
        let mut line = String::new();
        while let Ok(n) = err.read(&mut buf) {
            if n == 0 {
                break;
            }
            for c in String::from_utf8_lossy(&buf[..n]).chars() {
                if c == '\r' || c == '\n' {
                    if let Some(rest) = line.trim().strip_prefix("image ")
                        && let Some((a, b)) = rest.split_once('/')
                        && let (Ok(a), Ok(b)) = (a.trim().parse(), b.trim().parse())
                        && let Ok(mut p) = progress.lock()
                    {
                        p.0 = a;
                        p.1 = b;
                    } else if !line.trim().is_empty()
                        && let Ok(mut p) = progress.lock()
                    {
                        p.2 = line.trim().to_owned();
                    }
                    line.clear();
                } else {
                    line.push(c);
                }
            }
        }
    });
}

/// Dossier des masques : `.kinetik-cache/masques` à côté du projet, sinon le cache utilisateur.
pub(super) fn mask_dir(s: &State) -> PathBuf {
    match s.doc.path.as_ref().and_then(|p| p.parent()) {
        Some(d) => d.join(".kinetik-cache").join("masques"),
        None => std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("kinetik")
            .join("masques"),
    }
}

/// Lance le détourage du calque métrage `i` de la comp active.
pub fn start(s: &mut State, i: usize) {
    if s.segment.is_some() {
        s.set_status("Un détourage est déjà en cours");
        return;
    }
    if kinetik_vision::model_path().is_none() {
        s.segment_prompt = true;
        return;
    }
    let Some(comp) = s.doc.comp() else { return };
    let Some(layer) = comp.layers.get(i) else {
        return;
    };
    let LayerKind::Footage(asset) = &layer.kind else {
        s.set_status("Le détourage s'applique à un calque vidéo");
        return;
    };
    let Some(media) = s.doc.project.assets.get(asset).map(|a| {
        let p = PathBuf::from(&a.path);
        if p.is_relative() {
            s.project_dir().join(p)
        } else {
            p
        }
    }) else {
        return;
    };
    let fps = kinetik_vision::video::probe(&media).map_or(24.0, |v| v.fps);
    let tempo = comp.tempo;
    let (a, b) = edit::footage_range(layer, tempo.as_ref(), comp.duration, fps);
    let stem = media
        .file_stem()
        .map_or_else(|| "clip".into(), |s| s.to_string_lossy().into_owned());
    let out = mask_dir(s).join(format!(
        "{stem}-masque-{:.0}-{:.0}.mkv",
        a * 1000.0,
        b * 1000.0
    ));
    let progress = Arc::new(Mutex::new((
        0,
        ((b - a) * fps).round() as u64,
        String::new(),
    )));
    let spawned = low_priority(&cli())
        .arg("segment")
        .arg(&media)
        .arg("-o")
        .arg(&out)
        .args([
            "--start",
            &format!("{a:.6}"),
            "--duration",
            &format!("{:.6}", b - a),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    match spawned {
        Ok(mut child) => {
            watch(&mut child, &progress);
            let Some(id) = layer.id else { return };
            s.segment = Some(Job {
                child,
                progress,
                comp: s.doc.comp_id.clone(),
                layer: id,
                out,
                media_start: a,
                download: false,
            });
            s.set_status("Détourage lancé en arrière-plan (priorité basse)");
        }
        Err(e) => s.set_status(format!("Détourage impossible : {e}")),
    }
}

/// Lance le Roto Brush du calque métrage `i` : ses coups de pinceau sont propagés du premier
/// coup à la fin du calque (`kinetik-cli roto`, sans modèle), puis une copie détourée est
/// ajoutée comme pour le détourage IA.
pub fn start_roto(s: &mut State, i: usize) {
    if s.segment.is_some() {
        s.set_status("Un détourage est déjà en cours");
        return;
    }
    let Some(comp) = s.doc.comp() else { return };
    let Some(layer) = comp.layers.get(i) else {
        return;
    };
    let LayerKind::Footage(asset) = &layer.kind else {
        s.set_status("Le Roto Brush s'applique à un calque vidéo");
        return;
    };
    let Some(first) = layer.roto.iter().map(|r| r.t).min_by(f64::total_cmp) else {
        s.set_status("Roto Brush : peignez d'abord le sujet (outil Alt+W)");
        return;
    };
    let Some(media) = s.media_path(asset) else {
        return;
    };
    let fps = kinetik_vision::video::probe(&media).map_or(24.0, |v| v.fps);
    let (a, b) = edit::footage_range(layer, comp.tempo.as_ref(), comp.duration, fps);
    let a = first.max(a);
    if b <= a {
        s.set_status("Roto Brush : le premier coup est après la fin du calque");
        return;
    }
    let stem = media
        .file_stem()
        .map_or_else(|| "clip".into(), |s| s.to_string_lossy().into_owned());
    let dir = mask_dir(s);
    let tag = format!("{stem}-roto-{:.0}-{:.0}", a * 1000.0, b * 1000.0);
    let out = dir.join(format!("{tag}.mkv"));
    let strokes = dir.join(format!("{tag}.ron"));
    let text = match ron::ser::to_string(&layer.roto) {
        Ok(t) => t,
        Err(e) => {
            s.set_status(format!("Roto Brush : {e}"));
            return;
        }
    };
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&strokes, text)) {
        s.set_status(format!("{} : {e}", dir.display()));
        return;
    }
    let progress = Arc::new(Mutex::new((
        0,
        ((b - a) * fps).round() as u64,
        String::new(),
    )));
    let spawned = low_priority(&cli())
        .arg("roto")
        .arg(&media)
        .arg("--strokes")
        .arg(&strokes)
        .arg("-o")
        .arg(&out)
        .args([
            "--start",
            &format!("{a:.6}"),
            "--duration",
            &format!("{:.6}", b - a),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    match spawned {
        Ok(mut child) => {
            watch(&mut child, &progress);
            let Some(id) = layer.id else { return };
            s.segment = Some(Job {
                child,
                progress,
                comp: s.doc.comp_id.clone(),
                layer: id,
                out,
                media_start: a,
                download: false,
            });
            s.set_status("Roto Brush : propagation en arrière-plan (priorité basse)");
        }
        Err(e) => s.set_status(format!("Roto Brush impossible : {e}")),
    }
}

/// Télécharge le modèle dans le dossier des modèles (curl, en priorité basse).
fn download_model(s: &mut State) {
    let dir = kinetik_vision::model_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        s.set_status(format!("{} : {e}", dir.display()));
        return;
    }
    let path = dir.join(kinetik_vision::MODEL_FILE);
    let part = dir.join(format!("{}.part", kinetik_vision::MODEL_FILE));
    let progress = Arc::new(Mutex::new((0, 176, String::new())));
    let spawned = low_priority(Path::new("curl"))
        .args(["-fsSL", "-o"])
        .arg(&part)
        .arg(kinetik_vision::MODEL_URL)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    match spawned {
        Ok(mut child) => {
            watch(&mut child, &progress);
            s.segment = Some(Job {
                child,
                progress,
                comp: String::new(),
                layer: LayerId(0),
                out: path,
                media_start: 0.0,
                download: true,
            });
            s.set_status("Téléchargement du modèle de détourage (176 Mo)…");
        }
        Err(e) => s.set_status(format!("curl introuvable : {e}")),
    }
}

/// Fin du détourage ou du téléchargement.
pub fn poll(s: &mut State) {
    let Some(job) = s.segment.as_mut() else {
        return;
    };
    if job.download {
        // Progression : taille du fichier partiel (Mo).
        let part = job.out.with_extension("onnx.part");
        let mb = std::fs::metadata(&part).map_or(0, |m| m.len() / 1_000_000);
        if let Ok(mut p) = job.progress.lock() {
            p.0 = mb;
        }
    }
    let status = match job.child.try_wait() {
        Ok(Some(st)) => st,
        Ok(None) => return,
        Err(e) => {
            s.set_status(format!("Détourage : {e}"));
            s.segment = None;
            return;
        }
    };
    let Some(job) = s.segment.take() else { return };
    if job.download {
        let part = job.out.with_extension("onnx.part");
        if status.success() && std::fs::rename(&part, &job.out).is_ok() {
            s.set_status("Modèle installé : clic droit sur un clip › Détourer le personnage");
        } else {
            let _ = std::fs::remove_file(&part);
            s.set_status("Téléchargement du modèle impossible (réseau ?)");
        }
        return;
    }
    if !status.success() {
        let msg = job.progress.lock().map(|p| p.2.clone()).unwrap_or_default();
        s.set_status(format!("Détourage échoué : {msg}"));
        return;
    }
    let Some(i) = s
        .doc
        .project
        .comps
        .get(&job.comp)
        .and_then(|c| c.layer_index(job.layer))
    else {
        s.set_status("Détourage terminé, mais le calque a disparu");
        return;
    };
    let dir = s
        .doc
        .path
        .as_ref()
        .and_then(|p| p.parent())
        .map(Path::to_owned);
    let comp_id = job.comp.clone();
    let mut done = None;
    s.doc.edit_project("Détourer le personnage", |p| {
        done = edit::add_cutout(p, &comp_id, i, &job.out, dir.as_deref(), job.media_start);
    });
    if let Some(k) = done {
        s.doc.comp_id = comp_id;
        s.doc.selection.only_layer(k);
        s.set_status(
            "Détourage prêt : placez un texte entre la copie « détouré » et le clip pour le \
             faire passer derrière le personnage",
        );
    }
}

/// Arrête le détourage en cours.
pub fn cancel(s: &mut State) {
    if let Some(mut job) = s.segment.take() {
        let _ = job.child.kill();
        let _ = job.child.wait();
        if job.download {
            let _ = std::fs::remove_file(job.out.with_extension("onnx.part"));
        }
        s.set_status("Détourage annulé");
    }
}

/// Fenêtre « modèle absent » : explication et téléchargement.
pub fn window(ctx: &egui::Context, s: &mut State) {
    if !s.segment_prompt {
        return;
    }
    let mut open = true;
    let mut go = false;
    egui::Window::new("Détourage de personnages")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.label(
                "Le détourage utilise un modèle d'IA spécialisé dans les personnages d'anime \
                 (ISNet, skytnt/anime-seg, licence Apache-2.0). Il tourne sur votre machine, \
                 sans réseau, une fois téléchargé.",
            );
            ui.label(
                RichText::new(format!(
                    "176 Mo, installé dans {}",
                    kinetik_vision::model_dir().display()
                ))
                .small()
                .weak(),
            );
            ui.horizontal(|ui| {
                go = ui.button("Télécharger le modèle (176 Mo)").clicked();
            });
        });
    if go {
        s.segment_prompt = false;
        download_model(s);
    } else if !open {
        s.segment_prompt = false;
    }
}
