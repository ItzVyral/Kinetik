//! Rendu d'une composition vers un fichier, commun à `kinetik-cli render` et à la file d'attente
//! de rendu de l'application : le format suit l'extension (`.mp4`, `.mov`, `.webm`, `.gif`,
//! séquence `.png` avec des `#`, `.json` Lottie), et des **formats prédéfinis** règlent taille,
//! codec et transparence (`docs/after-effects/06-motion-blur-rendu.md` §4).

use crate::{
    AudioTrack, Codec, FfmpegEncoder, VideoSettings, sequence_path, write_png, write_png16,
};
use kinetik_core::{Composition, Project};
use kinetik_render::parallel::render_sequence_cached;
use kinetik_render::{Renderer, Resolution, scaled_size};
use std::path::{Path, PathBuf};

/// Message d'un rendu interrompu par l'appelant.
pub const STOPPED: &str = "rendu interrompu";

/// Taille de sortie d'un format prédéfini.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputSize {
    /// Taille de la composition.
    Comp,
    /// Cadre fixe : l'image est mise à l'échelle pour tenir dedans, centrée, bordée du fond.
    Frame(u32, u32),
    /// Largeur fixe, proportions de la composition.
    Width(u32),
}

impl OutputSize {
    /// Dimensions de sortie (paires pour les vidéos 4:2:0) pour une comp `size`.
    pub fn resolve(self, size: (u32, u32)) -> (u32, u32) {
        match self {
            OutputSize::Comp => size,
            OutputSize::Frame(w, h) => (w, h),
            OutputSize::Width(w) => {
                let h = f64::from(w) * f64::from(size.1) / f64::from(size.0.max(1));
                (w, ((h / 2.0).round() as u32 * 2).max(2))
            }
        }
    }
}

/// Format prédéfini (module de sortie d'AE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    /// Extension du fichier produit (le format en découle).
    pub ext: &'static str,
    pub size: OutputSize,
    /// Fond transparent (RVB + alpha).
    pub alpha: bool,
    /// Profondeur des séquences PNG.
    pub depth: u8,
}

const fn preset(id: &'static str, name: &'static str, ext: &'static str) -> Preset {
    Preset {
        id,
        name,
        ext,
        size: OutputSize::Comp,
        alpha: false,
        depth: 8,
    }
}

/// Formats prédéfinis, le premier est le format par défaut.
pub const PRESETS: &[Preset] = &[
    preset("h264", "H.264 (taille de la composition)", "mp4"),
    Preset {
        size: OutputSize::Frame(1920, 1080),
        ..preset("youtube-1080", "YouTube 1080p (1920×1080, H.264)", "mp4")
    },
    Preset {
        size: OutputSize::Frame(3840, 2160),
        ..preset("youtube-4k", "YouTube 4K (3840×2160, H.264)", "mp4")
    },
    Preset {
        size: OutputSize::Frame(1080, 1920),
        ..preset(
            "vertical",
            "Vertical Reels / TikTok / Shorts (1080×1920, H.264)",
            "mp4",
        )
    },
    Preset {
        size: OutputSize::Frame(1080, 1080),
        ..preset("carre", "Carré Instagram (1080×1080, H.264)", "mp4")
    },
    Preset {
        size: OutputSize::Frame(1080, 1350),
        ..preset("portrait", "Portrait Instagram (1080×1350, H.264)", "mp4")
    },
    Preset {
        alpha: true,
        ..preset("prores-alpha", "ProRes 4444 + alpha (montage)", "mov")
    },
    Preset {
        alpha: true,
        ..preset("webm-alpha", "WebM VP9 + alpha (web, OBS)", "webm")
    },
    Preset {
        size: OutputSize::Width(720),
        ..preset("gif", "GIF animé (720 px de large)", "gif")
    },
    Preset {
        alpha: true,
        depth: 16,
        ..preset("png16", "Séquence PNG 16 bits + alpha", "png")
    },
    preset("lottie", "Lottie JSON (web, applications)", "json"),
];

/// Format prédéfini d'identifiant `id`.
pub fn find_preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

impl Preset {
    /// Chemin de sortie conseillé : `dir/nom.ext`, ou `dir/nom/nom_#####.png` pour une séquence.
    pub fn output_path(&self, dir: &Path, stem: &str) -> PathBuf {
        if self.ext == "png" {
            dir.join(stem).join(format!("{stem}_#####.png"))
        } else {
            dir.join(format!("{stem}.{}", self.ext))
        }
    }

    /// Options de sortie correspondantes.
    pub fn options(&self, project_dir: &Path) -> OutputOptions {
        OutputOptions {
            alpha: self.alpha,
            depth: self.depth,
            size: self.size,
            ..OutputOptions::new(project_dir)
        }
    }
}

/// Options d'un rendu vers fichier.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputOptions {
    /// Qualité H.264 (CRF ; VP9 en dérive la sienne).
    pub crf: u8,
    /// Musique de la composition (vidéos).
    pub audio: bool,
    /// Fond transparent : la couleur de fond de la comp n'est pas rendue.
    pub alpha: bool,
    /// Profondeur des séquences PNG (8 ou 16).
    pub depth: u8,
    pub size: OutputSize,
    /// Résolution de rendu (AE : réglages de rendu) : l'image est réduite d'autant.
    pub resolution: Resolution,
    /// Fils de rendu (`None` : un par cœur, cf. [`kinetik_render::parallel::default_threads`]).
    pub threads: Option<usize>,
    /// Base des chemins d'assets relatifs.
    pub project_dir: PathBuf,
}

impl OutputOptions {
    pub fn new(project_dir: impl Into<PathBuf>) -> Self {
        Self {
            crf: 16,
            audio: true,
            alpha: false,
            depth: 8,
            size: OutputSize::Comp,
            resolution: Resolution::Full,
            threads: None,
            project_dir: project_dir.into(),
        }
    }
}

/// Bilan d'un rendu.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RenderSummary {
    /// Images écrites (0 pour Lottie).
    pub frames: u64,
    /// Taille de sortie.
    pub size: (u32, u32),
    /// Ce que le format n'a pas pu reproduire (Lottie).
    pub warnings: Vec<String>,
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Piste audio d'un export d'après la composition (`None` si elle n'en a pas).
pub fn audio_track(
    project: &Project,
    comp: &Composition,
    dir: &Path,
) -> Result<Option<AudioTrack>, String> {
    let Some(a) = &comp.audio else {
        return Ok(None);
    };
    let asset = project
        .assets
        .get(&a.asset)
        .ok_or_else(|| format!("asset audio « {} » introuvable dans le projet", a.asset))?;
    let path = dir.join(&asset.path);
    if !path.exists() {
        return Err(format!("fichier audio introuvable : {}", path.display()));
    }
    let duration = comp.frame_count() as f64 / comp.fps.fps();
    let mut track = AudioTrack::new(path, a.start_in_file, duration);
    track.fade_in = a.fade_in;
    track.fade_out = a.fade_out;
    Ok(Some(track))
}

/// Rend toute la composition `comp_id` vers `output` (format d'après l'extension).
/// `progress(n, total)` est appelé après chaque image ; il renvoie `false` pour interrompre le
/// rendu (le fichier partiel reste sur le disque).
pub fn render_comp(
    project: &Project,
    comp_id: &str,
    renderer: &mut Renderer,
    output: &Path,
    opts: &OutputOptions,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<RenderSummary, String> {
    let ext = extension(output);
    let codec = Codec::from_extension(&ext);
    if opts.alpha && !(ext == "png" || ext == "json" || codec.is_some_and(Codec::has_alpha)) {
        return Err(format!(
            "« .{ext} » ne garde pas la transparence (.mov, .webm, .gif, .png ou .json)"
        ));
    }
    // Fond transparent : la couleur de fond de la comp n'est pas rendue (RVB + alpha d'AE).
    let transparent;
    let project = if opts.alpha {
        let mut p = project.clone();
        if let Some(comp) = p.comps.get_mut(comp_id) {
            comp.bg.a = 0.0;
        }
        transparent = p;
        &transparent
    } else {
        project
    };
    let comp = project
        .comp(comp_id)
        .ok_or_else(|| format!("composition « {comp_id} » introuvable"))?;
    renderer.set_project_dir(&opts.project_dir);
    if let Some(dir) = output.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{} : {e}", dir.display()))?;
    }
    if ext == "json" {
        let export = renderer.with_expression_hook(project, comp, |fonts, hook| {
            crate::export_lottie(project, comp_id, fonts, hook)
        })?;
        let text = serde_json::to_string(&export.json).map_err(|e| e.to_string())?;
        std::fs::write(output, &text).map_err(|e| format!("{} : {e}", output.display()))?;
        return Ok(RenderSummary {
            frames: 0,
            size: comp.size,
            warnings: export.warnings,
        });
    }
    let count = comp.frame_count().max(0);
    let total = count.unsigned_abs();
    // Cache disque des images (phase 20) : un réexport ne recalcule que ce qui a changé.
    let cache = kinetik_render::cache::FrameCache::open_default();
    let hash = kinetik_render::cache::project_hash(project, Some(&opts.project_dir));
    let cached = cache.as_ref().map(|c| (c, hash));
    let times: Vec<f64> = (0..count).map(|n| comp.fps.frame_to_time(n)).collect();
    let threads = opts
        .threads
        .unwrap_or_else(kinetik_render::parallel::default_threads);
    if ext == "png" {
        if sequence_path(output, 0).is_none() {
            return Err(format!(
                "{} : une séquence PNG a besoin de # dans son nom (img_#####.png)",
                output.display()
            ));
        }
        if !matches!(opts.depth, 8 | 16) {
            return Err(format!("profondeur {} : 8 ou 16 attendu", opts.depth));
        }
        if opts.size != OutputSize::Comp {
            return Err("les séquences PNG sont rendues à la taille de la composition".into());
        }
        let scale = opts.resolution.scale();
        let done = render_sequence_cached(
            renderer,
            project,
            comp_id,
            &times,
            scale,
            threads,
            cached,
            &mut |n, img| {
                let n = n as u64;
                let path = sequence_path(output, n).unwrap_or_else(|| output.into());
                if opts.depth == 16 {
                    write_png16(&path, &img)
                } else {
                    write_png(&path, &img)
                }
                .map_err(|e| e.to_string())?;
                Ok(progress(n + 1, total))
            },
        )?;
        if !done {
            return Err(STOPPED.into());
        }
        return Ok(RenderSummary {
            frames: total,
            size: scaled_size(comp.size, scale),
            warnings: Vec::new(),
        });
    }
    let Some(codec) = codec else {
        return Err(format!(
            "format de sortie non pris en charge : « .{ext} » \
             (attendu .mp4, .mov, .webm, .gif, .png ou .json)"
        ));
    };
    // Taille de sortie : le rendu est fait directement à l'échelle (vectoriel, net), réduit
    // encore par la résolution ; ffmpeg ne fait que centrer (et agrandir en résolution réduite).
    let resized = opts.size != OutputSize::Comp;
    let fit = if resized {
        let (ow, oh) = opts.size.resolve(comp.size);
        (f64::from(ow) / f64::from(comp.size.0)).min(f64::from(oh) / f64::from(comp.size.1))
    } else {
        1.0
    };
    let scale = fit * opts.resolution.scale();
    let (w, h) = scaled_size(comp.size, scale);
    let mut settings = VideoSettings::new(w, h, comp.fps);
    settings.codec = codec;
    settings.crf = opts.crf;
    let out_size = if resized {
        opts.size.resolve(comp.size)
    } else {
        (w, h)
    };
    if out_size != (w, h) {
        settings.output_size = Some(out_size);
        let bg = comp.bg.to_srgb8();
        settings.pad_color = if opts.alpha || bg[3] == 0 {
            "black@0".into()
        } else {
            format!("0x{:02x}{:02x}{:02x}", bg[0], bg[1], bg[2])
        };
    }
    if opts.audio && codec != Codec::Gif {
        settings.audio = audio_track(project, comp, &opts.project_dir)?;
    }
    let mut enc = FfmpegEncoder::spawn(output, settings).map_err(|e| e.to_string())?;
    let done = render_sequence_cached(
        renderer,
        project,
        comp_id,
        &times,
        scale,
        threads,
        cached,
        &mut |n, img| {
            enc.write_frame(&img).map_err(|e| e.to_string())?;
            Ok(progress(n as u64 + 1, total))
        },
    );
    match done {
        Ok(true) => {}
        Ok(false) => {
            let _ = enc.finish(); // ferme le flux : ffmpeg termine le fichier partiel
            return Err(STOPPED.into());
        }
        Err(e) => {
            let _ = enc.finish();
            return Err(e);
        }
    }
    let frames = enc.finish().map_err(|e| e.to_string())?;
    Ok(RenderSummary {
        frames,
        size: out_size,
        warnings: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    fn preset_sizes() {
        assert_eq!(OutputSize::Comp.resolve((1920, 1080)), (1920, 1080));
        assert_eq!(
            OutputSize::Frame(1080, 1920).resolve((1920, 1080)),
            (1080, 1920)
        );
        assert_eq!(OutputSize::Width(720).resolve((1920, 1080)), (720, 406));
        assert_eq!(OutputSize::Width(720).resolve((1080, 1920)), (720, 1280));
    }

    #[test]
    fn presets_are_consistent() {
        assert_eq!(PRESETS[0].id, "h264");
        for p in PRESETS {
            assert_eq!(find_preset(p.id), Some(p));
            let codec = Codec::from_extension(p.ext);
            assert!(
                codec.is_some() || p.ext == "png" || p.ext == "json",
                "{}",
                p.id
            );
            if p.alpha {
                assert!(codec.is_none_or(Codec::has_alpha), "{}", p.id);
            }
        }
        let seq = find_preset("png16")
            .unwrap()
            .output_path(Path::new("/r"), "clip");
        assert_eq!(seq, Path::new("/r/clip/clip_#####.png"));
        assert_eq!(
            find_preset("vertical")
                .unwrap()
                .output_path(Path::new("/r"), "clip"),
            Path::new("/r/clip.mp4")
        );
    }
}
