//! Export vidéo depuis l'application (Ctrl+M) : rendu en tâche de fond sur un GPU dédié,
//! H.264 par ffmpeg avec la musique de la composition (coupe, fondu, délai AAC compensé).

use super::State;
use kinetik_core::Project;
use kinetik_export::{AudioTrack, FfmpegEncoder, H264Settings};
use kinetik_render::Renderer;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// Export en cours.
#[derive(Debug)]
pub struct ExportJob {
    pub output: PathBuf,
    pub total: u64,
    done: Arc<AtomicU64>,
    result: Receiver<Result<(), String>>,
}

impl ExportJob {
    /// Demande le fichier de sortie puis lance l'export.
    pub fn start(s: &mut State) -> Option<Self> {
        let total = s.doc.comp()?.frame_count().max(0) as u64;
        let stem = s
            .doc
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map_or_else(|| "kinetik".into(), |n| n.to_string_lossy().into_owned());
        let output = rfd::FileDialog::new()
            .add_filter("Vidéo MP4", &["mp4"])
            .set_file_name(format!("{stem}.mp4"))
            .save_file()?;
        let output = if output.extension().is_none() {
            output.with_extension("mp4")
        } else {
            output
        };
        let project = s.doc.project.clone();
        let comp_id = s.doc.comp_id.clone();
        let dir = s.project_dir();
        let done = Arc::new(AtomicU64::new(0));
        let (tx, rx) = channel();
        let (out, counter) = (output.clone(), done.clone());
        std::thread::spawn(move || {
            let _ = tx.send(export_video(&project, &comp_id, &dir, &out, &counter));
        });
        s.set_status(format!("Export vers {}…", output.display()));
        Some(Self {
            output,
            total,
            done,
            result: rx,
        })
    }

    /// Avancement (0–1).
    pub fn progress(&self) -> f32 {
        self.done.load(Ordering::Relaxed) as f32 / self.total.max(1) as f32
    }

    /// Message de fin, une fois terminé.
    pub fn poll(&mut self) -> Option<String> {
        let r = self.result.try_recv().ok()?;
        Some(match r {
            Ok(()) => format!("Export terminé : {}", self.output.display()),
            Err(e) => format!("Échec de l'export : {e}"),
        })
    }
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
    let comp = project
        .comps
        .get(comp_id)
        .ok_or_else(|| format!("composition « {comp_id} » introuvable"))?;
    let mut renderer = Renderer::new().map_err(|e| e.to_string())?;
    renderer.set_project_dir(dir);
    let (w, h) = comp.size;
    let mut settings = H264Settings::new(w, h, comp.fps);
    if let Some(a) = &comp.audio
        && let Some(asset) = project.assets.get(&a.asset)
    {
        let duration = comp.frame_count() as f64 / comp.fps.fps();
        let mut track = AudioTrack::new(dir.join(&asset.path), a.start_in_file, duration);
        track.fade_in = a.fade_in;
        track.fade_out = a.fade_out;
        settings.audio = Some(track);
    }
    let mut enc = FfmpegEncoder::spawn(output, settings).map_err(|e| e.to_string())?;
    for n in 0..comp.frame_count() {
        let img = renderer
            .render(project, comp_id, comp.fps.frame_to_time(n))
            .map_err(|e| e.to_string())?;
        enc.write_frame(&img).map_err(|e| e.to_string())?;
        progress.store(n as u64 + 1, Ordering::Relaxed);
    }
    enc.finish().map_err(|e| e.to_string())?;
    Ok(())
}
