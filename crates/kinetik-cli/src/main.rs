//! `kinetik-cli` : rendu headless de projets Kinetik.
//!
//! ```text
//! kinetik-cli render projet.kinetik --frame 2.5 -o image.png
//! kinetik-cli render projet.kinetik -o video.mp4
//! kinetik-cli info projet.kinetik
//! ```

use clap::{Parser, Subcommand};
use kinetik_core::{Composition, Project};
use kinetik_export::{FfmpegEncoder, H264Settings, write_png};
use kinetik_render::Renderer;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

#[derive(Parser, Debug)]
#[command(
    name = "kinetik-cli",
    version,
    about = "Rendu headless de projets Kinetik"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Rend une image (.png) ou une vidéo (.mp4) d'une composition.
    Render {
        /// Projet .kinetik.
        project: PathBuf,
        /// Fichier de sortie : .png (une image) ou .mp4 (toute la composition).
        #[arg(short, long)]
        output: PathBuf,
        /// Composition à rendre (par défaut : la seule du projet, sinon « main »).
        #[arg(short, long)]
        comp: Option<String>,
        /// Instant à rendre, en secondes (sortie .png uniquement).
        #[arg(long, value_name = "SECONDES")]
        frame: Option<f64>,
        /// Qualité H.264 (CRF, 0 = sans perte).
        #[arg(long, default_value_t = 16)]
        crf: u8,
    },
    /// Affiche les compositions d'un projet.
    Info { project: PathBuf },
}

type Result<T> = std::result::Result<T, String>;

fn pick_comp<'a>(project: &'a Project, wanted: Option<&str>) -> Result<(String, &'a Composition)> {
    let id = match wanted {
        Some(id) => id.to_owned(),
        None if project.comps.len() == 1 => {
            project.comps.keys().next().cloned().unwrap_or_default()
        }
        None if project.comps.contains_key("main") => "main".to_owned(),
        None => {
            let ids: Vec<&str> = project.comps.keys().map(String::as_str).collect();
            return Err(format!(
                "plusieurs compositions ({}) : choisir avec --comp",
                ids.join(", ")
            ));
        }
    };
    let comp = project
        .comp(&id)
        .ok_or_else(|| format!("composition introuvable : « {id} »"))?;
    Ok((id, comp))
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn render(
    project_path: &Path,
    output: &Path,
    comp: Option<&str>,
    frame: Option<f64>,
    crf: u8,
) -> Result<()> {
    let project = kinetik_io::load_project(project_path).map_err(|e| e.to_string())?;
    let (id, c) = pick_comp(&project, comp)?;
    let mut renderer = Renderer::new().map_err(|e| e.to_string())?;
    match extension(output).as_str() {
        "png" => {
            let t = frame.unwrap_or(0.0);
            let img = renderer
                .render(&project, &id, t)
                .map_err(|e| e.to_string())?;
            write_png(output, &img).map_err(|e| e.to_string())?;
            eprintln!(
                "{} : « {id} » à t = {t} s ({}×{})",
                output.display(),
                img.width,
                img.height
            );
            Ok(())
        }
        "mp4" => {
            if frame.is_some() {
                return Err("--frame ne s'utilise qu'avec une sortie .png".into());
            }
            let (w, h) = c.size;
            let mut settings = H264Settings::new(w, h, c.fps);
            settings.crf = crf;
            let mut enc = FfmpegEncoder::spawn(output, settings).map_err(|e| e.to_string())?;
            let count = c.frame_count();
            let start = Instant::now();
            for n in 0..count {
                // Temps exact de l'image n (pas d'accumulation d'erreurs).
                let t = c.fps.frame_to_time(n);
                let img = renderer
                    .render(&project, &id, t)
                    .map_err(|e| e.to_string())?;
                enc.write_frame(&img).map_err(|e| e.to_string())?;
                if n % 30 == 29 || n + 1 == count {
                    eprint!("\rimage {}/{count}", n + 1);
                }
            }
            let frames = enc.finish().map_err(|e| e.to_string())?;
            let secs = start.elapsed().as_secs_f64();
            eprintln!(
                "\r{} : {frames} images {w}×{h} à {:.3} img/s en {secs:.1} s ({:.1} img/s, GPU {})",
                output.display(),
                c.fps.fps(),
                frames as f64 / secs.max(1e-9),
                renderer.adapter_name()
            );
            Ok(())
        }
        other => Err(format!(
            "format de sortie non pris en charge : « .{other} » (attendu .png ou .mp4)"
        )),
    }
}

fn info(project_path: &Path) -> Result<()> {
    let project = kinetik_io::load_project(project_path).map_err(|e| e.to_string())?;
    for (id, c) in &project.comps {
        let tempo = c
            .tempo
            .map(|t| format!(", {} BPM", t.bpm))
            .unwrap_or_default();
        println!(
            "{id} : « {} » {}×{} à {:.3} img/s, {} s ({} images), {} calques{tempo}",
            c.name,
            c.size.0,
            c.size.1,
            c.fps.fps(),
            c.duration,
            c.frame_count(),
            c.layers.len()
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match &cli.command {
        Cmd::Render {
            project,
            output,
            comp,
            frame,
            crf,
        } => render(project, output, comp.as_deref(), *frame, *crf),
        Cmd::Info { project } => info(project),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::FAILURE
        }
    }
}
