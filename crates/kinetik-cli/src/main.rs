//! `kinetik-cli` : rendu headless de projets Kinetik.
//!
//! ```text
//! kinetik-cli render projet.kinetik --frame 2.5 -o image.png
//! kinetik-cli render projet.kinetik -o video.mp4
//! kinetik-cli render projet.kinetik --alpha -o incrustation.mov   # ProRes 4444 + alpha
//! kinetik-cli render projet.kinetik --depth 16 -o rendu/img_####.png
//! kinetik-cli render projet.kinetik -o animation.json                # Lottie
//! kinetik-cli info projet.kinetik
//! ```

use clap::{Parser, Subcommand};
use kinetik_core::{Composition, Project};
use kinetik_export::{OutputOptions, Preset, write_png};
use kinetik_render::{Renderer, Resolution};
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
    /// Rend une image (.png), une séquence (.png avec des #) ou une vidéo (.mp4 H.264,
    /// .mov ProRes 4444, .webm VP9, .gif) ou une animation Lottie (.json) d'une composition.
    Render {
        /// Projet .kinetik.
        project: PathBuf,
        /// Fichier de sortie : .png (une image ; avec des # : une séquence, `img_####.png`),
        /// .mp4, .mov, .webm ou .gif (toute la composition), .json (Lottie).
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
        /// N'utilise que les polices livrées avec Kinetik (rendu identique sur toutes les machines).
        #[arg(long)]
        no_system_fonts: bool,
        /// Échoue si un caractère n'a de glyphe dans aucune police (« tofu »).
        #[arg(long)]
        strict_glyphs: bool,
        /// Vidéo muette même si la composition a une piste audio.
        #[arg(long)]
        no_audio: bool,
        /// Fond transparent (RVB + alpha) : .mov, .webm, .gif et .png.
        #[arg(long)]
        alpha: bool,
        /// Profondeur des séquences PNG (8 ou 16 bits).
        #[arg(long, default_value_t = 8)]
        depth: u8,
        /// Format prédéfini (taille, codec, transparence) : voir `kinetik-cli presets`.
        #[arg(long)]
        preset: Option<String>,
        /// Résolution de rendu (AE) : full, half, third ou quarter. L'image est plus petite
        /// d'autant (brouillon rapide).
        #[arg(long, default_value = "full")]
        resolution: String,
    },
    /// Détoure le personnage d'une vidéo (modèle local ISNet anime) : masque en vidéo FFV1
    /// (`.mkv`) utilisable en cache de luminance, ou une image (`--frame`, `.png`).
    Segment {
        video: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        /// Début dans la vidéo (s).
        #[arg(long, default_value_t = 0.0)]
        start: f64,
        /// Durée (s) ; par défaut jusqu'à la fin.
        #[arg(long)]
        duration: Option<f64>,
        /// Une seule image, à cet instant (s) : masque et aperçu détouré en PNG.
        #[arg(long, value_name = "SECONDES")]
        frame: Option<f64>,
        /// Fils de calcul (par défaut : un par cœur, selon la mémoire libre).
        #[arg(long)]
        threads: Option<usize>,
    },
    /// Roto Brush : détoure le sujet peint (coups de pinceau d'un fichier RON, liste de
    /// `RotoStroke`) et suit le sujet sur les images suivantes ; masque en FFV1 gris.
    Roto {
        video: PathBuf,
        /// Coups de pinceau : `[(t: 1.0, radius: 12.0, points: [(x, y), …]), …]` (px et s du
        /// média ; `foreground: false` pour l'arrière-plan).
        #[arg(long)]
        strokes: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        /// Début dans la vidéo (s) ; par défaut le premier coup.
        #[arg(long)]
        start: Option<f64>,
        /// Durée (s) ; par défaut jusqu'à la fin.
        #[arg(long)]
        duration: Option<f64>,
    },
    /// Détecte les plans d'une vidéo (début et fin de chacun, en secondes).
    Shots { video: PathBuf },
    /// Sépare une musique en pistes (batterie, basse, voix, autre), en WAV flottants.
    Stems {
        audio: PathBuf,
        /// Dossier de sortie.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Frappes d'une musique (grosse caisse, caisse claire, charleston, basse, voix).
    Hits {
        audio: PathBuf,
        /// Fichier RON des pistes de frappes (liste de `HitTrack`), en temps de comp.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Instant du fichier (s) qui correspond au temps 0 de la comp.
        #[arg(long, default_value_t = 0.0)]
        offset: f64,
        /// Écrit aussi les pistes séparées dans ce dossier.
        #[arg(long)]
        stems: Option<PathBuf>,
    },
    /// Liste les formats prédéfinis d'export.
    Presets,
    /// Affiche les compositions d'un projet.
    Info { project: PathBuf },
    /// Joue une piste audio et affiche l'horloge audio face à l'horloge murale.
    Play {
        audio: PathBuf,
        /// Départ (s).
        #[arg(long, default_value_t = 0.0)]
        from: f64,
        /// Durée de lecture (s).
        #[arg(long, default_value_t = 5.0)]
        seconds: f64,
        /// Volume linéaire (0 = muet, l'horloge tourne quand même).
        #[arg(long, default_value_t = 1.0)]
        volume: f32,
    },
    /// Rapport de synchro d'une vidéo rendue : hausses de mouvement selon la phase du temps.
    SyncReport {
        video: PathBuf,
        /// Projet d'où lire le tempo (BPM et décalage de la composition).
        #[arg(long)]
        project: Option<PathBuf>,
        #[arg(short, long)]
        comp: Option<String>,
        /// Tempo, si pas de projet.
        #[arg(long)]
        bpm: Option<f64>,
        /// Temps (s) d'un temps dans la vidéo, si pas de projet.
        #[arg(long, default_value_t = 0.0)]
        first_beat: f64,
    },
    /// Assistant « paroles → animation » : un montage calé sur la musique, dans un template.
    Assistant {
        /// Paroles : une ligne par phrase (fichier, ou « - » pour l'entrée standard).
        #[arg(long)]
        lyrics: PathBuf,
        /// Musique (analysée : tempo, temps forts, sections).
        #[arg(long)]
        music: Option<PathBuf>,
        /// editorial-night, swiss-grid, y2k-chrome, brutalist-mono ou lyric-minimal.
        #[arg(long, default_value = "editorial-night")]
        template: String,
        /// Début dans la musique (s), calé sur la mesure ; par défaut la section la plus forte.
        #[arg(long)]
        start: Option<f64>,
        /// Durée du montage (s).
        #[arg(long, default_value_t = 20.0)]
        seconds: f64,
        /// Tempo sans musique.
        #[arg(long, default_value_t = 120.0)]
        bpm: f64,
        /// Titre de la carte de fin.
        #[arg(long)]
        title: Option<String>,
        /// Taille de la composition, LARGEURxHAUTEUR (1080x1920 : vertical 9:16).
        #[arg(long, default_value = "1920x1080", value_parser = parse_size)]
        size: (u32, u32),
        /// Projet .kinetik à écrire.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Importe un SVG en calque de forme, dans un nouveau projet (comp à la taille du SVG).
    ImportSvg {
        svg: PathBuf,
        /// Projet .kinetik à écrire.
        #[arg(short, long)]
        output: PathBuf,
        /// Couleur de fond de la comp.
        #[arg(long, default_value = "#FFFFFF")]
        bg: String,
    },
    /// Analyse une piste audio : tempo, phase, premier temps fort, sections, écarts à la grille.
    Analyze {
        /// Fichier audio (MP3, AAC, FLAC, WAV, Ogg).
        audio: PathBuf,
        /// Affiche l'écart de chaque temps à l'attaque la plus proche.
        #[arg(long)]
        beats: bool,
    },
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

/// Options de `kinetik-cli render`.
struct RenderOptions<'a> {
    comp: Option<&'a str>,
    frame: Option<f64>,
    crf: u8,
    system_fonts: bool,
    strict_glyphs: bool,
    audio: bool,
    alpha: bool,
    depth: u8,
    preset: Option<&'static Preset>,
    resolution: Resolution,
    /// Dossier du projet : base des chemins d'assets relatifs.
    project_dir: &'a Path,
}

fn render(project_path: &Path, output: &Path, opts: &RenderOptions<'_>) -> Result<()> {
    let project = kinetik_io::load_project(project_path).map_err(|e| e.to_string())?;
    let (id, _) = pick_comp(&project, opts.comp)?;
    let mut renderer = Renderer::with_system_fonts(opts.system_fonts).map_err(|e| e.to_string())?;
    renderer.set_project_dir(opts.project_dir);
    render_output(&project, &id, &mut renderer, output, opts)?;
    for e in renderer.expression_errors() {
        eprintln!("attention : expression : {e}");
    }
    for e in renderer.footage_errors() {
        eprintln!("attention : {e}");
    }
    let missing = renderer.missing_glyphs();
    if !missing.is_empty() {
        let list: String = missing
            .iter()
            .map(|ch| format!("« {ch} » (U+{:04X})", u32::from(*ch)))
            .collect::<Vec<_>>()
            .join(", ");
        let msg = format!("glyphes manquants dans toutes les polices : {list}");
        if opts.strict_glyphs {
            return Err(msg);
        }
        eprintln!("attention : {msg}");
    }
    Ok(())
}

fn render_output(
    project: &Project,
    id: &str,
    renderer: &mut Renderer,
    output: &Path,
    opts: &RenderOptions<'_>,
) -> Result<()> {
    let ext = extension(output);
    let sequence = kinetik_export::sequence_path(output, 0).is_some();
    if ext == "png" && !sequence {
        if opts.depth == 16 {
            return Err("--depth 16 : séquences PNG seulement (nom avec des #)".into());
        }
        let render_project;
        let project = if opts.alpha {
            let mut p = project.clone();
            if let Some(comp) = p.comps.get_mut(id) {
                comp.bg.a = 0.0;
            }
            render_project = p;
            &render_project
        } else {
            project
        };
        let t = opts.frame.unwrap_or(0.0);
        let img = renderer
            .render_scaled(project, id, t, opts.resolution.scale())
            .map_err(|e| e.to_string())?;
        write_png(output, &img).map_err(|e| e.to_string())?;
        eprintln!(
            "{} : « {id} » à t = {t} s ({}×{})",
            output.display(),
            img.width,
            img.height
        );
        return Ok(());
    }
    if opts.frame.is_some() {
        return Err("--frame ne s'utilise qu'avec une image .png".into());
    }
    let mut out = match opts.preset {
        Some(p) => {
            if !ext.is_empty() && ext != p.ext {
                return Err(format!(
                    "--preset {} produit un .{} (sortie : « .{ext} »)",
                    p.id, p.ext
                ));
            }
            p.options(opts.project_dir)
        }
        None => OutputOptions::new(opts.project_dir),
    };
    out.crf = opts.crf;
    out.resolution = opts.resolution;
    out.audio = opts.audio;
    out.alpha |= opts.alpha;
    if opts.depth != 8 {
        out.depth = opts.depth;
    }
    let output = match (opts.preset, ext.is_empty()) {
        (Some(p), true) => output.with_extension(p.ext),
        _ => output.to_owned(),
    };
    let start = Instant::now();
    let summary =
        kinetik_export::render_comp(project, id, renderer, &output, &out, &mut |n, total| {
            if n % 30 == 0 || n == total {
                eprint!("\rimage {n}/{total}");
            }
            true
        })?;
    for w in &summary.warnings {
        eprintln!("attention : Lottie : {w}");
    }
    let secs = start.elapsed().as_secs_f64();
    let (w, h) = summary.size;
    if summary.frames == 0 {
        eprintln!(
            "{} : Lottie « {id} » ({w}×{h}) en {secs:.1} s",
            output.display()
        );
    } else {
        eprintln!(
            "\r{} : {} images {w}×{h} en {secs:.1} s ({:.1} img/s, GPU {})",
            output.display(),
            summary.frames,
            summary.frames as f64 / secs.max(1e-9),
            renderer.adapter_name()
        );
    }
    Ok(())
}

fn presets() {
    for p in kinetik_export::PRESETS {
        println!("{:<14} .{:<5} {}", p.id, p.ext, p.name);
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

fn play(path: &Path, from: f64, seconds: f64, volume: f32) -> Result<()> {
    let clip = kinetik_audio::decode_file(path).map_err(|e| e.to_string())?;
    let player = kinetik_audio::AudioPlayer::new(&clip).map_err(|e| e.to_string())?;
    player.set_volume(volume);
    player.seek(from);
    player.play();
    let start = Instant::now();
    let mut last = -1.0;
    let mut regressions = 0;
    let mut offsets = Vec::new();
    while start.elapsed().as_secs_f64() < seconds {
        std::thread::sleep(std::time::Duration::from_millis(5));
        let t = player.time();
        if t < last {
            regressions += 1;
        }
        last = t;
        let wall = start.elapsed().as_secs_f64();
        offsets.push(t - from - wall);
    }
    player.pause();
    // Après le démarrage (latence), l'horloge audio avance à la vitesse murale.
    let tail = &offsets[offsets.len() / 4..];
    let (lo, hi) = tail
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    let drift = tail.last().copied().unwrap_or(0.0) - tail.first().copied().unwrap_or(0.0);
    println!(
        "sortie {} Hz ; horloge audio − horloge murale : {:.1} à {:.1} ms (dérive {:+.2} ms) ; {} retour(s) en arrière ; arrêt à {:.3} s",
        player.sample_rate(),
        lo * 1000.0,
        hi * 1000.0,
        drift * 1000.0,
        regressions,
        player.time()
    );
    Ok(())
}

/// Cadence d'une vidéo (ffprobe).
fn video_fps(video: &Path) -> Result<f64> {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=r_frame_rate",
            "-of",
            "csv=p=0",
        ])
        .arg(video)
        .output()
        .map_err(|e| format!("ffprobe : {e}"))?;
    let txt = String::from_utf8_lossy(&out.stdout);
    let (n, d) = txt.trim().split_once('/').unwrap_or((txt.trim(), "1"));
    match (n.parse::<f64>(), d.parse::<f64>()) {
        (Ok(n), Ok(d)) if n > 0.0 && d > 0.0 => Ok(n / d),
        _ => Err(format!(
            "cadence illisible pour {} : « {} »",
            video.display(),
            txt.trim()
        )),
    }
}

fn sync_report(
    video: &Path,
    project: Option<&Path>,
    comp: Option<&str>,
    bpm: Option<f64>,
    first_beat: f64,
) -> Result<()> {
    let (bpm, first_beat) = match project {
        Some(p) => {
            let project = kinetik_io::load_project(p).map_err(|e| e.to_string())?;
            let (_, c) = pick_comp(&project, comp)?;
            let tempo = c.tempo.ok_or("la composition n'a pas de tempo")?;
            (tempo.bpm, tempo.offset)
        }
        None => (bpm.ok_or("indiquer --project ou --bpm")?, first_beat),
    };
    let fps = video_fps(video)?;
    // Images réduites en niveaux de gris : le mouvement global suffit.
    let (w, h) = (192usize, 108usize);
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(video)
        .args([
            "-vf",
            &format!("scale={w}:{h},format=gray"),
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .map_err(|e| format!("ffmpeg : {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ffmpeg : {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let frames: Vec<Vec<u8>> = out.stdout.chunks_exact(w * h).map(<[u8]>::to_vec).collect();
    let motion = kinetik_audio::motion_energy(&frames);
    let report = kinetik_audio::SyncReport::new(&motion, fps, bpm, first_beat);
    println!(
        "{} : {} images à {fps:.3} img/s, {bpm} BPM, premier temps à {first_beat} s",
        video.display(),
        frames.len()
    );
    print!("{}", report.chart(40));
    let d = report.dominant();
    println!(
        "pic dominant : phase {:.3}{}",
        d as f64 / kinetik_audio::PHASE_BINS as f64,
        if d == 0 {
            " (sur le temps)"
        } else {
            " (hors du temps : vérifier le calage)"
        }
    );
    Ok(())
}

fn segment(
    video: &Path,
    output: &Path,
    start: f64,
    duration: Option<f64>,
    frame: Option<f64>,
    threads: Option<usize>,
) -> Result<()> {
    let model = kinetik_vision::model_path().ok_or_else(|| {
        format!(
            "modèle absent : placer {} dans {} ({})",
            kinetik_vision::MODEL_FILE,
            kinetik_vision::model_dir().display(),
            kinetik_vision::MODEL_URL
        )
    })?;
    let clock = Instant::now();
    if let Some(t) = frame {
        let seg = kinetik_vision::Segmenter::load(&model)?;
        // Une image : décodée par ffmpeg, masque et aperçu (personnage sur fond transparent).
        let info = kinetik_vision::video::probe(video)?;
        let (w, h) = (info.width, info.height);
        let out = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-ss", &format!("{t:.6}"), "-i"])
            .arg(video)
            .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .output()
            .map_err(|e| format!("ffmpeg : {e}"))?;
        if out.stdout.len() < w * h * 4 {
            return Err(format!("{} : pas d'image à {t} s", video.display()));
        }
        let rgba = &out.stdout[..w * h * 4];
        let t0 = Instant::now();
        let mask = seg.mask(rgba, w, h)?;
        let mut img = kinetik_render::Image::new(w as u32, h as u32);
        for (i, (p, m)) in rgba.chunks_exact(4).zip(&mask).enumerate() {
            img.pixels[i * 4..i * 4 + 3].copy_from_slice(&p[..3]);
            img.pixels[i * 4 + 3] = *m;
        }
        write_png(output, &img).map_err(|e| e.to_string())?;
        eprintln!(
            "{} : détouré en {:.1} s ({w}×{h})",
            output.display(),
            t0.elapsed().as_secs_f64()
        );
        return Ok(());
    }
    let info = kinetik_vision::video::probe(video)?;
    let duration = duration
        .or(info.duration.map(|d| d - start))
        .unwrap_or(0.0)
        .max(0.0);
    let threads = threads.unwrap_or_else(kinetik_vision::video::default_threads);
    eprintln!("détourage sur {threads} fil(s)");
    let summary = kinetik_vision::video::segment_clip(
        &model,
        threads,
        video,
        start,
        duration,
        output,
        &mut |n, total| {
            eprint!("\rimage {n}/{total}");
            true
        },
    )?;
    eprintln!(
        "\r{} : {} images ({} calculées, les autres tenues) en {:.1} s",
        output.display(),
        summary.frames,
        summary.inferred,
        clock.elapsed().as_secs_f64()
    );
    Ok(())
}

fn shots(video: &Path) -> Result<()> {
    let clock = Instant::now();
    let shots = kinetik_vision::shots::detect(video, &mut |n| {
        eprint!("\rimage {n}");
        true
    })?;
    eprintln!();
    for (k, (a, b)) in shots.iter().enumerate() {
        println!("plan {:>3} : {a:>8.3} → {b:>8.3} s ({:.2} s)", k + 1, b - a);
    }
    eprintln!(
        "{} plans en {:.1} s",
        shots.len(),
        clock.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Décode et sépare `audio` (pistes de [`kinetik_audio::stems`]).
fn separate(audio: &Path) -> Result<kinetik_audio::stems::Stems> {
    eprintln!("décodage de {}", audio.display());
    let clip = kinetik_audio::decode_file(audio).map_err(|e| e.to_string())?;
    eprintln!("séparation des pistes");
    Ok(kinetik_audio::stems::separate(
        &clip.channels,
        clip.sample_rate,
    ))
}

fn write_stems(stems: &kinetik_audio::stems::Stems, dir: &Path) -> Result<()> {
    for (name, sig) in stems.named() {
        let path = dir.join(format!("{name}.wav"));
        kinetik_audio::stems::write_wav(&path, sig, stems.sample_rate)
            .map_err(|e| format!("{} : {e}", path.display()))?;
        eprintln!("{}", path.display());
    }
    Ok(())
}

fn hits(audio: &Path, output: Option<&Path>, offset: f64, stems_dir: Option<&Path>) -> Result<()> {
    let clock = Instant::now();
    let stems = separate(audio)?;
    if let Some(dir) = stems_dir {
        write_stems(&stems, dir)?;
    }
    eprintln!("détection des frappes");
    let h = kinetik_audio::hits::detect(&stems);
    let tracks: Vec<kinetik_core::HitTrack> = [
        (kinetik_core::HitKind::Kick, &h.kick),
        (kinetik_core::HitKind::Snare, &h.snare),
        (kinetik_core::HitKind::Hat, &h.hat),
        (kinetik_core::HitKind::Bass, &h.bass),
        (kinetik_core::HitKind::Voice, &h.voice),
    ]
    .into_iter()
    .map(|(kind, times)| kinetik_core::HitTrack {
        kind,
        times: times
            .iter()
            .map(|t| ((t - offset) * 1e4).round() / 1e4)
            .filter(|t| *t >= 0.0)
            .collect(),
    })
    .collect();
    for t in &tracks {
        let first: Vec<String> = t.times.iter().take(6).map(|v| format!("{v:.3}")).collect();
        println!(
            "{:<14} {:>5} frappes  {}…",
            t.kind.label(),
            t.times.len(),
            first.join(" ")
        );
    }
    if let Some(out) = output {
        let text = ron::ser::to_string(&tracks).map_err(|e| e.to_string())?;
        std::fs::write(out, text).map_err(|e| format!("{} : {e}", out.display()))?;
    }
    eprintln!("en {:.1} s", clock.elapsed().as_secs_f64());
    Ok(())
}

fn roto(
    video: &Path,
    strokes: &Path,
    output: &Path,
    start: Option<f64>,
    duration: Option<f64>,
) -> Result<()> {
    let text =
        std::fs::read_to_string(strokes).map_err(|e| format!("{} : {e}", strokes.display()))?;
    let strokes: Vec<kinetik_core::RotoStroke> =
        ron::from_str(&text).map_err(|e| format!("{} : {e}", strokes.display()))?;
    let first = strokes
        .iter()
        .map(|s| s.t)
        .min_by(f64::total_cmp)
        .ok_or("aucun coup de pinceau")?;
    let start = start.unwrap_or(first);
    let info = kinetik_vision::video::probe(video)?;
    let duration = duration
        .or(info.duration.map(|d| d - start))
        .unwrap_or(0.0)
        .max(0.0);
    let clock = Instant::now();
    let summary = kinetik_vision::video::roto_clip(
        video,
        &strokes,
        start,
        duration,
        output,
        &mut |n, total| {
            eprint!("\rimage {n}/{total}");
            true
        },
    )?;
    eprintln!(
        "\r{} : {} images en {:.1} s",
        output.display(),
        summary.frames,
        clock.elapsed().as_secs_f64()
    );
    Ok(())
}

fn analyze(path: &Path, beats: bool) -> Result<()> {
    let start = Instant::now();
    let clip = kinetik_audio::decode_file(path).map_err(|e| e.to_string())?;
    let a = kinetik_audio::TrackAnalysis::new(&clip.mono(), clip.sample_rate);
    let g = &a.grid;
    println!(
        "{} : {:.3} s, {} Hz, {} canal(aux)",
        path.display(),
        a.duration,
        clip.sample_rate,
        clip.channels.len()
    );
    println!("tempo : {:.2} BPM (grossier {:.1})", g.bpm, a.coarse_bpm);
    println!(
        "premier temps : {:.3} s ; premier temps fort : {:.3} s (mesure 1)",
        g.first_beat,
        g.bar_time(1)
    );
    println!("sections :");
    for s in &a.sections {
        println!(
            "  mesure {:>3} à {:>8.3} s  énergie {:+.2}",
            s.bar, s.time, s.energy
        );
    }
    let drift = a
        .checks
        .iter()
        .filter(|c| c.offset.abs() > kinetik_audio::DRIFT_WARNING)
        .count();
    println!(
        "grille : {} temps vérifiés, écart médian {:.1} ms, {} au-delà de {:.0} ms",
        a.checks.len(),
        a.median_abs_offset() * 1000.0,
        drift,
        kinetik_audio::DRIFT_WARNING * 1000.0
    );
    if beats {
        for c in &a.checks {
            let (bar, beat) = g.bar_beat(c.time + 1e-6);
            println!(
                "  {bar:>3}.{beat} {:>8.3} s  {:+6.1} ms",
                c.time,
                c.offset * 1000.0
            );
        }
    }
    eprintln!("analyse en {:.1} s", start.elapsed().as_secs_f64());
    Ok(())
}

struct AssistantArgs<'a> {
    lyrics: &'a Path,
    music: Option<&'a Path>,
    template: &'a str,
    start: Option<f64>,
    seconds: f64,
    bpm: f64,
    title: Option<String>,
    size: (u32, u32),
    output: &'a Path,
}

/// `1080x1920` → (1080, 1920) ; dimensions paires de 16 à 8192.
fn parse_size(s: &str) -> std::result::Result<(u32, u32), String> {
    let (w, h) = s
        .split_once(['x', 'X', '×'])
        .ok_or_else(|| format!("« {s} » : LARGEURxHAUTEUR attendu (ex. 1080x1920)"))?;
    let n = |v: &str| {
        v.trim()
            .parse::<u32>()
            .ok()
            .filter(|n| (16..=8192).contains(n) && n % 2 == 0)
            .ok_or_else(|| format!("« {v} » : nombre pair de 16 à 8192 attendu"))
    };
    Ok((n(w)?, n(h)?))
}

fn assistant(a: &AssistantArgs<'_>) -> Result<()> {
    let clock = std::time::Instant::now();
    let style = kinetik_templates::style::find(a.template).ok_or_else(|| {
        let ids: Vec<&str> = kinetik_templates::style::all()
            .iter()
            .map(|s| s.id)
            .collect();
        format!("template inconnu « {} » ({})", a.template, ids.join(", "))
    })?;
    let text = if a.lyrics == Path::new("-") {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map_err(|e| e.to_string())?;
        s
    } else {
        std::fs::read_to_string(a.lyrics).map_err(|e| format!("{} : {e}", a.lyrics.display()))?
    };
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        return Err("aucune ligne de paroles".into());
    }
    let mut req = kinetik_templates::Request::new(style, lines, a.bpm);
    req.seconds = a.seconds;
    req.size = a.size;
    req.title = a.title.clone();
    if let Some(music) = a.music {
        let clip =
            kinetik_audio::decode_file(music).map_err(|e| format!("{} : {e}", music.display()))?;
        let track = kinetik_audio::TrackAnalysis::new(&clip.mono(), clip.sample_rate);
        let grid = track.grid;
        // Départ sur une mesure : celle qui suit `--start`, sinon la section la plus énergique
        // qui laisse la place au montage.
        let start = match a.start {
            Some(s) => {
                let bar = grid.period() * f64::from(grid.beats_per_bar);
                let first = grid.bar_time(1);
                first + ((s - first) / bar).round().max(0.0) * bar
            }
            None => track
                .sections
                .iter()
                .filter(|s| s.time + a.seconds <= track.duration)
                .max_by(|x, y| x.energy.total_cmp(&y.energy))
                .map_or_else(|| grid.bar_time(1), |s| s.time),
        };
        req.bpm = grid.bpm;
        req.beats_per_bar = grid.beats_per_bar as u8;
        let path = std::fs::canonicalize(music).unwrap_or_else(|_| music.to_owned());
        req.music = Some((path.to_string_lossy().into_owned(), start));
        println!(
            "{} : {:.2} BPM, montage à partir de {start:.3} s (mesure {})",
            music.display(),
            grid.bpm,
            grid.bar_beat(start + 1e-3).0
        );
    }
    let mut fonts = kinetik_text::FontDb::new().map_err(|e| e.to_string())?;
    let project = kinetik_templates::generate(&req, &mut fonts);
    kinetik_io::save_project(a.output, &project).map_err(|e| e.to_string())?;
    let main = project.comps.get("main").map_or(0.0, |c| c.duration);
    println!(
        "{} : « {} », {} lignes, {main:.2} s → {} ({:.1} s)",
        a.template,
        req.style.name,
        req.lyrics.len(),
        a.output.display(),
        clock.elapsed().as_secs_f64()
    );
    Ok(())
}

fn import_svg(svg: &Path, output: &Path, bg: &str) -> Result<()> {
    let data = std::fs::read(svg).map_err(|e| format!("{} : {e}", svg.display()))?;
    let (shape, (w, h)) = kinetik_io::import_svg(&data).map_err(|e| e.to_string())?;
    let name = svg
        .file_stem()
        .map_or_else(|| "SVG".into(), |s| s.to_string_lossy().into_owned());
    let mut comp = Composition::new(
        name.clone(),
        (w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32),
        kinetik_core::FrameRate(30, 1),
        5.0,
    );
    comp.bg = kinetik_core::Color::from_hex(bg).map_err(|e| e.to_string())?;
    let groups = shape.groups.len();
    comp.layers.push(kinetik_core::Layer::new(
        name,
        kinetik_core::LayerKind::Shape(shape),
    ));
    let mut project = Project::new();
    project.comps.insert("main".into(), comp);
    kinetik_io::save_project(output, &project).map_err(|e| e.to_string())?;
    println!(
        "{} : {groups} groupes → {}",
        svg.display(),
        output.display()
    );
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
            no_system_fonts,
            strict_glyphs,
            no_audio,
            alpha,
            depth,
            preset,
            resolution,
        } => render(
            project,
            output,
            &RenderOptions {
                comp: comp.as_deref(),
                frame: *frame,
                crf: *crf,
                system_fonts: !no_system_fonts,
                strict_glyphs: *strict_glyphs,
                audio: !no_audio,
                alpha: *alpha,
                depth: *depth,
                preset: match preset.as_deref() {
                    Some(id) => match kinetik_export::find_preset(id) {
                        Some(p) => Some(p),
                        None => {
                            eprintln!(
                                "erreur : format prédéfini inconnu « {id} » (kinetik-cli presets)"
                            );
                            return ExitCode::FAILURE;
                        }
                    },
                    None => None,
                },
                resolution: match Resolution::parse(resolution) {
                    Some(r) => r,
                    None => {
                        eprintln!(
                            "erreur : résolution inconnue « {resolution} » \
                             (full, half, third ou quarter)"
                        );
                        return ExitCode::FAILURE;
                    }
                },
                project_dir: project.parent().unwrap_or(Path::new(".")),
            },
        ),
        Cmd::Info { project } => info(project),
        Cmd::Segment {
            video,
            output,
            start,
            duration,
            frame,
            threads,
        } => segment(video, output, *start, *duration, *frame, *threads),
        Cmd::Shots { video } => shots(video),
        Cmd::Stems { audio, output } => separate(audio).and_then(|s| write_stems(&s, output)),
        Cmd::Hits {
            audio,
            output,
            offset,
            stems,
        } => hits(audio, output.as_deref(), *offset, stems.as_deref()),
        Cmd::Roto {
            video,
            strokes,
            output,
            start,
            duration,
        } => roto(video, strokes, output, *start, *duration),
        Cmd::Presets => {
            presets();
            Ok(())
        }
        Cmd::ImportSvg { svg, output, bg } => import_svg(svg, output, bg),
        Cmd::Assistant {
            lyrics,
            music,
            template,
            start,
            seconds,
            bpm,
            title,
            size,
            output,
        } => assistant(&AssistantArgs {
            lyrics,
            music: music.as_deref(),
            template,
            start: *start,
            seconds: *seconds,
            bpm: *bpm,
            title: title.clone(),
            size: *size,
            output,
        }),
        Cmd::Analyze { audio, beats } => analyze(audio, *beats),
        Cmd::SyncReport {
            video,
            project,
            comp,
            bpm,
            first_beat,
        } => sync_report(
            video,
            project.as_deref(),
            comp.as_deref(),
            *bpm,
            *first_beat,
        ),
        Cmd::Play {
            audio,
            from,
            seconds,
            volume,
        } => play(audio, *from, *seconds, *volume),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::FAILURE
        }
    }
}
