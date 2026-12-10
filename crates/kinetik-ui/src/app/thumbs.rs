//! Vignettes et forme d'onde des clips (timeline, bibliothèque) : extraites en tâche de fond
//! par ffmpeg (une vignette par pas de temps du média) et symphonia (audio du clip), gardées en
//! textures par chemin de média.

use eframe::egui;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

/// Hauteur des vignettes (px).
pub const THUMB_H: u32 = 36;
/// Vignettes au plus par média.
const MAX_THUMBS: f64 = 120.0;

/// Largeur des images d'aperçu (bibliothèque, moniteur source).
pub const FRAME_W: u32 = 480;
/// Images d'aperçu gardées au plus.
const MAX_FRAMES: usize = 96;

/// Résultat d'une extraction.
enum Message {
    Frame {
        key: (PathBuf, i64),
        image: Option<egui::ColorImage>,
    },
    Thumbs {
        path: PathBuf,
        step: f64,
        images: Vec<egui::ColorImage>,
    },
    Audio {
        path: PathBuf,
        wave: Option<kinetik_audio::Waveform>,
    },
}

/// Vignettes d'un média.
pub struct Strip {
    /// Secondes de média entre deux vignettes.
    pub step: f64,
    pub textures: Vec<egui::TextureHandle>,
}

impl std::fmt::Debug for Strip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Strip")
            .field("step", &self.step)
            .field("vignettes", &self.textures.len())
            .finish()
    }
}

impl Strip {
    /// Vignette la plus proche de l'instant `t` du média.
    pub fn at(&self, t: f64) -> Option<&egui::TextureHandle> {
        if self.textures.is_empty() {
            return None;
        }
        let k = (t / self.step.max(1e-6)).round().max(0.0) as usize;
        self.textures.get(k.min(self.textures.len() - 1))
    }

    /// Largeur d'une vignette (px).
    pub fn width(&self) -> f32 {
        self.textures.first().map_or(0.0, |t| {
            t.resolution()[0] as f32 * THUMB_H as f32 / t.resolution()[1].max(1) as f32
        })
    }
}

/// Service de vignettes.
pub struct Thumbs {
    /// Images d'aperçu par (média, dixième de seconde), avec leur dernier usage.
    frames: HashMap<(PathBuf, i64), (Option<egui::TextureHandle>, u64)>,
    frame_tick: u64,
    pending_frames: usize,
    strips: HashMap<PathBuf, Option<Strip>>,
    waves: HashMap<PathBuf, Option<kinetik_audio::Waveform>>,
    tx: mpsc::Sender<Message>,
    rx: mpsc::Receiver<Message>,
}

impl std::fmt::Debug for Thumbs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Thumbs")
            .field("strips", &self.strips.len())
            .finish_non_exhaustive()
    }
}

impl Default for Thumbs {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            frames: HashMap::new(),
            frame_tick: 0,
            pending_frames: 0,
            strips: HashMap::new(),
            waves: HashMap::new(),
            tx,
            rx,
        }
    }
}

/// Durée (s) d'un média (ffprobe), 0 si inconnue.
fn duration(path: &Path) -> f64 {
    Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
        .unwrap_or(0.0)
}

/// Extrait les vignettes : une tous les `step` s, hauteur [`THUMB_H`].
fn extract(path: &Path) -> (f64, Vec<egui::ColorImage>) {
    let info = kinetik_vision::video::probe(path).ok();
    let (w, h) = info.map_or((16, 9), |i| (i.width.max(1), i.height.max(1)));
    let tw = ((THUMB_H as usize * w / h).max(2) / 2 * 2) as u32;
    let d = duration(path);
    let still = d <= 0.0;
    let step = if still {
        1.0
    } else {
        (d / MAX_THUMBS).max(1.0)
    };
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-i"]).arg(path);
    let filter = if still {
        format!("scale={tw}:{THUMB_H}")
    } else {
        format!("fps=1/{step},scale={tw}:{THUMB_H}")
    };
    cmd.args(["-vf", &filter, "-an", "-f", "rawvideo", "-pix_fmt", "rgba"]);
    if still {
        cmd.args(["-frames:v", "1"]);
    }
    cmd.arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut images = Vec::new();
    if let Ok(mut child) = cmd.spawn()
        && let Some(mut out) = child.stdout.take()
    {
        let mut buf = vec![0u8; tw as usize * THUMB_H as usize * 4];
        while out.read_exact(&mut buf).is_ok() {
            images.push(egui::ColorImage::from_rgba_unmultiplied(
                [tw as usize, THUMB_H as usize],
                &buf,
            ));
        }
        let _ = child.wait();
    }
    (step, images)
}

/// Une image de `path` à l'instant `t`, [`FRAME_W`] px de large.
fn decode_frame(path: &Path, t: f64) -> Option<egui::ColorImage> {
    let info = kinetik_vision::video::probe(path).ok()?;
    let h = (FRAME_W as usize * info.height / info.width.max(1)).max(2) / 2 * 2;
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-ss", &format!("{t:.3}"), "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={FRAME_W}:{h}"),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let n = FRAME_W as usize * h * 4;
    (out.stdout.len() >= n)
        .then(|| egui::ColorImage::from_rgba_unmultiplied([FRAME_W as usize, h], &out.stdout[..n]))
}

impl Thumbs {
    /// Vignettes de `path` (demandées en tâche de fond à la première demande).
    pub fn strip(&mut self, path: &Path) -> Option<&Strip> {
        if !self.strips.contains_key(path) {
            self.strips.insert(path.to_owned(), None);
            let (tx, p) = (self.tx.clone(), path.to_owned());
            std::thread::spawn(move || {
                let (step, images) = extract(&p);
                let _ = tx.send(Message::Thumbs {
                    path: p,
                    step,
                    images,
                });
            });
        }
        self.strips.get(path).and_then(Option::as_ref)
    }

    /// Image d'aperçu de `path` à l'instant `t` (au dixième de seconde), décodée en tâche de
    /// fond ; en attendant, la plus proche déjà décodée.
    pub fn frame(&mut self, path: &Path, t: f64) -> Option<egui::TextureHandle> {
        let k = (t.max(0.0) * 10.0).round() as i64;
        self.frame_tick += 1;
        let tick = self.frame_tick;
        let key = (path.to_owned(), k);
        if let Some(entry) = self.frames.get_mut(&key) {
            entry.1 = tick;
            if let Some(t) = &entry.0 {
                return Some(t.clone());
            }
        } else if self.pending_frames < 3 {
            self.pending_frames += 1;
            self.frames.insert(key.clone(), (None, tick));
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let image = decode_frame(&key.0, key.1 as f64 / 10.0);
                let _ = tx.send(Message::Frame { key, image });
            });
        }
        // Repli : l'image décodée la plus proche du même média.
        self.frames
            .iter()
            .filter(|((p, _), (tex, _))| p == path && tex.is_some())
            .min_by_key(|((_, kk), _)| (kk - k).abs())
            .and_then(|(_, (tex, _))| tex.clone())
    }

    /// Forme d'onde de l'audio de `path` (`None` tant qu'elle se calcule, ou sans audio).
    pub fn wave(&mut self, path: &Path) -> Option<&kinetik_audio::Waveform> {
        if !self.waves.contains_key(path) {
            self.waves.insert(path.to_owned(), None);
            let (tx, p) = (self.tx.clone(), path.to_owned());
            std::thread::spawn(move || {
                let wave = kinetik_audio::decode_file(&p)
                    .ok()
                    .map(|clip| kinetik_audio::Waveform::new(&clip.mono(), clip.sample_rate));
                let _ = tx.send(Message::Audio { path: p, wave });
            });
        }
        self.waves.get(path).and_then(Option::as_ref)
    }

    /// Reprend les extractions terminées ; vrai si quelque chose a changé.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut changed = false;
        while let Ok(m) = self.rx.try_recv() {
            changed = true;
            match m {
                Message::Thumbs { path, step, images } => {
                    let textures = images
                        .into_iter()
                        .enumerate()
                        .map(|(k, img)| {
                            ctx.load_texture(
                                format!("vignette {} {k}", path.display()),
                                img,
                                egui::TextureOptions::LINEAR,
                            )
                        })
                        .collect();
                    self.strips.insert(path, Some(Strip { step, textures }));
                }
                Message::Audio { path, wave } => {
                    self.waves.insert(path, wave);
                }
                Message::Frame { key, image } => {
                    self.pending_frames = self.pending_frames.saturating_sub(1);
                    let tex = image.map(|img| {
                        ctx.load_texture(
                            format!("aperçu {} {}", key.0.display(), key.1),
                            img,
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    let tick = self.frame_tick;
                    self.frames.insert(key, (tex, tick));
                    while self.frames.len() > MAX_FRAMES {
                        let Some(old) = self
                            .frames
                            .iter()
                            .min_by_key(|(_, (_, t))| *t)
                            .map(|(k, _)| k.clone())
                        else {
                            break;
                        };
                        self.frames.remove(&old);
                    }
                }
            }
        }
        changed
    }
}
