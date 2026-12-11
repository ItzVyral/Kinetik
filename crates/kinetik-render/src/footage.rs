//! Métrage (`LayerKind::Footage`) : images d'une vidéo ou d'une image fixe, décodées par ffmpeg
//! en sous-processus (RGBA sur stdout), comme l'export (`06-motion-blur-rendu.md` §4).
//!
//! Le rendu reste une fonction pure du temps : l'image `n` d'une vidéo est celle dont l'instant
//! de début est `n / fps`, soit `n = ⌊t · fps⌋` pour le temps de calque `t` (avant le début :
//! première image ; après la fin : dernière image, comme un calque prolongé).
//!
//! Décodage : un ffmpeg par média lit les images dans l'ordre. Une image demandée un peu plus
//! loin est atteinte en lisant la suite ; plus loin ou en arrière, ffmpeg repart avec `-ss`
//! (recherche exacte). Les images récentes restent en cache, partagé par les fils de rendu
//! ([`crate::Renderer::fork`]) : des fils qui rendent des images voisines dans le désordre ne
//! relancent pas le décodeur.

use crate::interp::{self, Flow, Gray};
use kinetik_core::FrameBlend;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use vello::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

/// Images décodées gardées en mémoire, tous médias confondus (8 Mo par image 1080p).
const CACHE_FRAMES: usize = 48;
/// Images réduites, paires de flux et images fusionnées gardées (fusion d'images).
const CACHE_GRAYS: usize = 24;
const CACHE_FLOWS: usize = 8;
const CACHE_BLENDS: usize = 8;
/// Un dessin de l'anime est tenu au plus ce nombre d'images (au-delà : plan fixe).
const MAX_HOLD: u64 = 4;
/// Décodeurs ouverts au plus (les plus anciens sont fermés).
const MAX_DECODERS: usize = 6;
/// Au-delà de cet écart (images), on relance ffmpeg plutôt que de lire la suite.
const MAX_SKIP: u64 = 48;
/// Une relance démarre un peu avant l'image demandée : les fils de rendu voisins la suivent.
const REWIND: u64 = 4;

/// Images de métrage, par asset du projet (chemin résolu par l'appelant).
pub(crate) trait FootageSource {
    /// Image du média `asset` au temps de calque `t` (s).
    fn frame(&self, asset: &str, t: f64) -> Option<ImageData>;

    /// Image du média `asset` au temps `t`, fusionnée entre ses voisines selon `mode`
    /// (`06-motion-blur-rendu.md` §5).
    fn frame_blended(&self, asset: &str, t: f64, mode: FrameBlend) -> Option<ImageData> {
        let _ = mode;
        self.frame(asset, t)
    }
}

/// Caractéristiques d'un média.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaInfo {
    pub width: u32,
    pub height: u32,
    /// Images par seconde (`None` : image fixe).
    pub fps: Option<f64>,
    /// Nombre d'images s'il est connu.
    pub frames: Option<u64>,
    /// Décodeur à imposer : VP8/VP9 avec alpha (`libvpx`, le décodeur natif de ffmpeg perd la
    /// transparence).
    pub decoder: Option<&'static str>,
    /// Séquence d'images (`img_%04d.png`) : numéro de la première image.
    pub sequence_start: Option<u64>,
}

/// Cadence d'une séquence d'images (comme l'interprétation par défaut d'AE).
pub const SEQUENCE_FPS: f64 = 24.0;

/// Séquence d'images : `(dossier, préfixe, chiffres, suffixe)` d'un chemin `img_%04d.png`.
fn sequence_parts(path: &Path) -> Option<(PathBuf, String, usize, String)> {
    let name = path.file_name()?.to_str()?;
    let i = name.find("%0")?;
    let rest = &name[i + 2..];
    let d = rest.find('d')?;
    let digits: usize = rest[..d].parse().ok()?;
    Some((
        path.parent()
            .map_or_else(|| PathBuf::from("."), Path::to_owned),
        name[..i].to_owned(),
        digits,
        rest[d + 1..].to_owned(),
    ))
}

/// Premier numéro et nombre d'images consécutives d'une séquence `img_%04d.png`.
pub fn sequence_range(path: &Path) -> Option<(u64, u64)> {
    let (dir, prefix, digits, suffix) = sequence_parts(path)?;
    let mut numbers: Vec<u64> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name();
            let n = n.to_str()?;
            let mid = n
                .strip_prefix(prefix.as_str())?
                .strip_suffix(suffix.as_str())?;
            (mid.len() == digits && mid.bytes().all(|b| b.is_ascii_digit()))
                .then(|| mid.parse().ok())
                .flatten()
        })
        .collect();
    numbers.sort_unstable();
    let first = *numbers.first()?;
    let count = numbers
        .iter()
        .enumerate()
        .take_while(|(k, n)| **n == first + *k as u64)
        .count() as u64;
    Some((first, count))
}

/// Motif de séquence (`img_%04d.png`) d'une image numérotée (`img_0001.png`) dont au moins
/// deux voisines suivent, sinon `None`.
pub fn sequence_pattern(image: &Path) -> Option<PathBuf> {
    let stem = image.file_stem()?.to_str()?;
    let ext = image.extension()?.to_str()?;
    let digits = stem.bytes().rev().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let prefix = &stem[..stem.len() - digits];
    let pattern = image.with_file_name(format!("{prefix}%0{digits}d.{ext}"));
    sequence_range(&pattern)
        .filter(|(_, n)| *n >= 3)
        .map(|_| pattern)
}

impl MediaInfo {
    /// Image à afficher au temps de calque `t`.
    pub fn frame_index(&self, t: f64) -> u64 {
        let Some(fps) = self.fps else { return 0 };
        // Tolérance : `t` calculé à partir d'un numéro d'image retombe sur cette image.
        let n = (t * fps + 1e-6).floor().max(0.0) as u64;
        match self.frames {
            Some(count) if count > 0 => n.min(count - 1),
            _ => n,
        }
    }
}

/// Lit `ffprobe` : taille, cadence et nombre d'images du premier flux vidéo.
pub fn probe(path: &Path) -> Result<MediaInfo, String> {
    // Séquence d'images : taille lue sur la première, cadence de [`SEQUENCE_FPS`].
    if let Some((first, count)) = sequence_range(path) {
        let (dir, prefix, digits, suffix) = sequence_parts(path)
            .ok_or_else(|| format!("{} : séquence illisible", path.display()))?;
        let image = dir.join(format!("{prefix}{first:0digits$}{suffix}"));
        let still = probe(&image)?;
        return Ok(MediaInfo {
            fps: Some(SEQUENCE_FPS),
            frames: Some(count),
            sequence_start: Some(first),
            ..still
        });
    }
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate,nb_frames,codec_name:stream_tags=alpha_mode:format=duration,format_name",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("ffprobe introuvable : {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{} : {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let field = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
            .map(str::trim)
    };
    let num = |k: &str| field(k).and_then(|v| v.parse::<f64>().ok());
    let (Some(width), Some(height)) = (num("width"), num("height")) else {
        return Err(format!("{} : pas de flux vidéo", path.display()));
    };
    let format = field("format_name").unwrap_or("");
    let still = format.contains("_pipe") || format == "image2" || format == "png";
    let fps = field("avg_frame_rate").and_then(|r| {
        let (a, b) = r.split_once('/')?;
        let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
        (a > 0.0 && b > 0.0).then_some(a / b)
    });
    let fps = fps.filter(|_| !still);
    let frames = fps.and_then(|fps| {
        num("nb_frames")
            .or_else(|| num("duration").map(|d| (d * fps).round()))
            .map(|n| n as u64)
    });
    let alpha = field("TAG:alpha_mode") == Some("1");
    let decoder = match field("codec_name") {
        Some("vp9") if alpha => Some("libvpx-vp9"),
        Some("vp8") if alpha => Some("libvpx"),
        _ => None,
    };
    Ok(MediaInfo {
        width: width as u32,
        height: height as u32,
        fps,
        frames,
        decoder,
        sequence_start: None,
    })
}

/// Lecture séquentielle d'une vidéo par ffmpeg.
struct Decoder {
    child: Child,
    stdout: ChildStdout,
    /// Numéro de la prochaine image lue.
    next: u64,
    last_use: u64,
}

impl Decoder {
    fn start(path: &Path, info: &MediaInfo, from: u64) -> Result<Self, String> {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error", "-nostdin"]);
        // Décodage matériel sur demande (`KINETIK_HWACCEL=vaapi`, `auto`…) : utile pour du HEVC
        // 4K ; en H.264 1080p, le décodage logiciel (≈ 150 i/s) va plus vite que VA-API, dont
        // les images doivent revenir du GPU avant le tube.
        if let Ok(accel) = std::env::var("KINETIK_HWACCEL")
            && !accel.is_empty()
        {
            cmd.args(["-hwaccel", &accel]);
        }
        if let Some(start) = info.sequence_start {
            // Séquence : on commence directement au bon numéro.
            cmd.args([
                "-framerate",
                &format!("{SEQUENCE_FPS}"),
                "-start_number",
                &(start + from).to_string(),
            ]);
        } else if let Some(fps) = info.fps.filter(|_| from > 0) {
            // Une demi-image avant l'instant de début : la première image sortie est `from`.
            cmd.args(["-ss", &format!("{:.6}", (from as f64 - 0.5) / fps)]);
        }
        if let Some(dec) = info.decoder {
            cmd.args(["-c:v", dec]);
        }
        cmd.arg("-i")
            .arg(path)
            .args([
                "-map",
                "0:v:0",
                "-fps_mode",
                "passthrough",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("ffmpeg introuvable : {e}"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg : pas de sortie".to_owned())?;
        Ok(Self {
            child,
            stdout,
            next: from,
            last_use: 0,
        })
    }

    /// Image suivante (`None` : fin du média).
    fn read(&mut self, info: &MediaInfo) -> Option<ImageData> {
        let len = info.width as usize * info.height as usize * 4;
        let mut buf = vec![0u8; len];
        self.stdout.read_exact(&mut buf).ok()?;
        self.next += 1;
        Some(ImageData {
            data: Blob::new(Arc::new(buf)),
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
            width: info.width,
            height: info.height,
        })
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Paire de flux (aller, retour) entre deux images d'un média.
type FlowPair = Arc<(Flow, Flow)>;

/// Caches de la fusion d'images (calculs faits hors du verrou du décodeur).
#[derive(Default)]
struct BlendCache {
    grays: VecDeque<(PathBuf, u64, Arc<Gray>)>,
    flows: VecDeque<(PathBuf, u64, u64, FlowPair)>,
    blends: VecDeque<(PathBuf, i64, FrameBlend, ImageData)>,
}

fn push_capped<T>(q: &mut VecDeque<T>, item: T, cap: usize) {
    q.push_back(item);
    while q.len() > cap {
        q.pop_front();
    }
}

#[derive(Default)]
struct Store {
    info: HashMap<PathBuf, Result<MediaInfo, String>>,
    decoders: HashMap<PathBuf, Decoder>,
    /// Images récentes : (média, numéro, image), la plus ancienne devant.
    cache: VecDeque<(PathBuf, u64, ImageData)>,
    clock: u64,
    errors: Vec<String>,
}

impl Store {
    fn info(&mut self, path: &Path) -> Option<MediaInfo> {
        let r = self
            .info
            .entry(path.to_owned())
            .or_insert_with(|| probe(path));
        match r {
            Ok(i) => Some(*i),
            Err(e) => {
                let e = format!("métrage : {e}");
                if !self.errors.contains(&e) {
                    self.errors.push(e);
                }
                None
            }
        }
    }

    fn cached(&self, path: &Path, n: u64) -> Option<ImageData> {
        self.cache
            .iter()
            .rev()
            .find(|(p, k, _)| *k == n && p == path)
            .map(|(_, _, img)| img.clone())
    }

    fn keep(&mut self, path: &Path, n: u64, img: ImageData) {
        if self.cached(path, n).is_none() {
            self.cache.push_back((path.to_owned(), n, img));
            while self.cache.len() > CACHE_FRAMES {
                self.cache.pop_front();
            }
        }
    }

    fn frame(&mut self, path: &Path, t: f64) -> Option<ImageData> {
        let info = self.info(path)?;
        let n = info.frame_index(t);
        if let Some(img) = self.cached(path, n) {
            return Some(img);
        }
        self.clock += 1;
        let clock = self.clock;
        let reuse = self
            .decoders
            .get(path)
            .is_some_and(|d| d.next <= n && n - d.next <= MAX_SKIP);
        if !reuse {
            if info.fps.is_none() && self.decoders.contains_key(path) {
                // Image fixe déjà lue puis sortie du cache : relire.
                self.decoders.remove(path);
            }
            let from = n.saturating_sub(REWIND);
            match Decoder::start(path, &info, from) {
                Ok(d) => {
                    self.decoders.insert(path.to_owned(), d);
                }
                Err(e) => {
                    if !self.errors.contains(&e) {
                        self.errors.push(e);
                    }
                    return None;
                }
            }
            while self.decoders.len() > MAX_DECODERS {
                let oldest = self
                    .decoders
                    .iter()
                    .filter(|(p, _)| p.as_path() != path)
                    .min_by_key(|(_, d)| d.last_use)
                    .map(|(p, _)| p.clone());
                match oldest {
                    Some(p) => self.decoders.remove(&p),
                    None => break,
                };
            }
        }
        let mut last = None;
        while let Some(d) = self.decoders.get_mut(path) {
            d.last_use = clock;
            if d.next > n {
                break;
            }
            let k = d.next;
            match d.read(&info) {
                Some(img) => {
                    last = Some(img.clone());
                    self.keep(path, k, img);
                }
                None => {
                    // Fin du média avant `n` : sa dernière image fait foi.
                    if info.fps.is_some() && k > 0 {
                        if let Some(Ok(i)) = self.info.get_mut(path) {
                            i.frames = Some(k);
                        }
                        self.decoders.remove(path);
                        return last.or_else(|| self.frame(path, (k - 1) as f64 / info.fps?));
                    }
                    break;
                }
            }
        }
        last
    }
}

/// Décodeur de métrage partagé (clone bon marché : même cache).
#[derive(Clone, Default)]
pub struct FootageStore {
    inner: Arc<Mutex<Store>>,
    blend: Arc<Mutex<BlendCache>>,
}

impl std::fmt::Debug for FootageStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FootageStore")
    }
}

impl FootageStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Image du média `path` au temps `t` (s).
    pub fn frame(&self, path: &Path, t: f64) -> Option<ImageData> {
        self.inner.lock().ok()?.frame(path, t)
    }

    /// Image `n` du média (`fps` sa cadence).
    fn frame_n(&self, path: &Path, n: u64, fps: f64) -> Option<ImageData> {
        self.frame(path, (n as f64 + 0.5) / fps)
    }

    /// Image réduite en niveaux de gris de l'image `n`.
    fn gray(&self, path: &Path, n: u64, fps: f64) -> Option<Arc<Gray>> {
        if let Some(g) = self
            .blend
            .lock()
            .ok()?
            .grays
            .iter()
            .rev()
            .find_map(|(p, k, g)| (*k == n && p == path).then(|| g.clone()))
        {
            return Some(g);
        }
        let g = Arc::new(Gray::from_image(&self.frame_n(path, n, fps)?));
        push_capped(
            &mut self.blend.lock().ok()?.grays,
            (path.to_owned(), n, g.clone()),
            CACHE_GRAYS,
        );
        Some(g)
    }

    /// Flux aller et retour entre les images `a` et `b`.
    fn flows(&self, path: &Path, a: u64, b: u64, fps: f64) -> Option<FlowPair> {
        if let Some(f) = self
            .blend
            .lock()
            .ok()?
            .flows
            .iter()
            .rev()
            .find_map(|(p, x, y, f)| (*x == a && *y == b && p == path).then(|| f.clone()))
        {
            return Some(f);
        }
        let (ga, gb) = (self.gray(path, a, fps)?, self.gray(path, b, fps)?);
        let f = Arc::new((interp::flow(&ga, &gb), interp::flow(&gb, &ga)));
        push_capped(
            &mut self.blend.lock().ok()?.flows,
            (path.to_owned(), a, b, f.clone()),
            CACHE_FLOWS,
        );
        Some(f)
    }

    /// Image du média `path` au temps `t`, fusionnée entre les deux **dessins** qui
    /// l'encadrent selon `mode` (`06-motion-blur-rendu.md` §5) : les images tenues de l'anime
    /// comptent pour un seul dessin, `α` est la position de `t` dans la plage du dessin.
    pub fn frame_blended(&self, path: &Path, t: f64, mode: FrameBlend) -> Option<ImageData> {
        let info = self.info(path)?;
        let (Some(fps), true) = (info.fps, mode != FrameBlend::Off) else {
            return self.frame(path, t);
        };
        let x = (t * fps).max(0.0);
        let n = info.frame_index(t);
        let last = info.frames.map_or(u64::MAX, |c| c.saturating_sub(1));
        let same = |a: u64, b: u64| -> Option<bool> {
            Some(interp::same_drawing(
                &*self.gray(path, a, fps)?,
                &*self.gray(path, b, fps)?,
            ))
        };
        // Plage du dessin affiché : [k0, k1[, k1 = premier dessin suivant.
        let mut k0 = n;
        while k0 > 0 && n - k0 < MAX_HOLD && same(k0 - 1, n)? {
            k0 -= 1;
        }
        let mut k1 = n + 1;
        while k1 <= last && k1 - n < MAX_HOLD && same(k1, n)? {
            k1 += 1;
        }
        if k1 > last || k1 - n >= MAX_HOLD {
            return self.frame_n(path, n, fps);
        }
        let alpha = ((x - k0 as f64) / (k1 - k0) as f64).clamp(0.0, 1.0) as f32;
        if alpha < 1e-3 {
            return self.frame_n(path, k0, fps);
        }
        let key = (x * 1000.0).round() as i64;
        if let Some(img) = self
            .blend
            .lock()
            .ok()?
            .blends
            .iter()
            .rev()
            .find_map(|(p, k, m, i)| (*k == key && *m == mode && p == path).then(|| i.clone()))
        {
            return Some(img);
        }
        let (a, b) = (self.frame_n(path, k0, fps)?, self.frame_n(path, k1, fps)?);
        let img = match mode {
            FrameBlend::Mix => interp::mix(&a, &b, alpha),
            _ => {
                let f = self.flows(path, k0, k1, fps)?;
                let (ga, gb) = (self.gray(path, k0, fps)?, self.gray(path, k1, fps)?);
                interp::interpolate(&a, &b, (&ga, &gb), &f.0, &f.1, alpha)
            }
        }?;
        push_capped(
            &mut self.blend.lock().ok()?.blends,
            (path.to_owned(), key, mode, img.clone()),
            CACHE_BLENDS,
        );
        Some(img)
    }

    /// Caractéristiques du média `path`.
    pub fn info(&self, path: &Path) -> Option<MediaInfo> {
        self.inner.lock().ok()?.info(path)
    }

    /// Erreurs rencontrées (média introuvable, ffmpeg absent…), sans doublon.
    pub fn errors(&self) -> Vec<String> {
        self.inner
            .lock()
            .map(|s| s.errors.clone())
            .unwrap_or_default()
    }
}

/// Source de métrage d'un projet : chemins des assets résolus par rapport à son dossier.
pub(crate) struct ProjectFootage<'a> {
    pub project: &'a kinetik_core::Project,
    pub dir: Option<&'a Path>,
    pub store: &'a FootageStore,
}

impl ProjectFootage<'_> {
    pub fn path(&self, asset: &str) -> Option<PathBuf> {
        let a = self.project.assets.get(asset)?;
        let p = Path::new(&a.path);
        Some(match self.dir {
            Some(d) if p.is_relative() => d.join(p),
            _ => p.to_owned(),
        })
    }
}

impl FootageSource for ProjectFootage<'_> {
    fn frame(&self, asset: &str, t: f64) -> Option<ImageData> {
        self.store.frame(&self.path(asset)?, t)
    }

    fn frame_blended(&self, asset: &str, t: f64, mode: FrameBlend) -> Option<ImageData> {
        self.store.frame_blended(&self.path(asset)?, t, mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_index_floors_and_clamps() {
        let i = MediaInfo {
            width: 4,
            height: 2,
            fps: Some(24000.0 / 1001.0),
            frames: Some(10),
            decoder: None,
            sequence_start: None,
        };
        assert_eq!(i.frame_index(-1.0), 0);
        assert_eq!(i.frame_index(0.0), 0);
        // Instant exact de l'image 3 (calculé en flottant) : image 3, pas 2.
        assert_eq!(i.frame_index(3.0 * 1001.0 / 24000.0), 3);
        assert_eq!(i.frame_index(3.5 * 1001.0 / 24000.0), 3);
        assert_eq!(i.frame_index(100.0), 9);
        let still = MediaInfo { fps: None, ..i };
        assert_eq!(still.frame_index(5.0), 0);
    }

    /// Séquences d'images, WebM VP9 avec alpha : reconnues et décodées avec leur transparence.
    #[test]
    fn sequences_and_alpha_video_are_read() {
        let dir = std::env::temp_dir().join(format!("kinetik-inputs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("seq")).unwrap();
        let run = |args: &[&str]| {
            Command::new("ffmpeg")
                .args(["-v", "error", "-y"])
                .args(args)
                .status()
                .is_ok_and(|s| s.success())
        };
        let src =
            "color=c=red:s=16x8:r=12:d=0.5,format=rgba,geq=r='20*N':g=0:b=0:a='if(lt(X,8),255,0)'";
        let seq = dir.join("seq").join("img_%03d.png");
        let webm = dir.join("alpha.webm");
        if !run(&[
            "-f",
            "lavfi",
            "-i",
            src,
            "-start_number",
            "7",
            seq.to_str().unwrap(),
        ]) || !run(&[
            "-f",
            "lavfi",
            "-i",
            src,
            "-c:v",
            "libvpx-vp9",
            "-pix_fmt",
            "yuva420p",
            webm.to_str().unwrap(),
        ]) {
            eprintln!("ffmpeg absent : test sauté");
            return;
        }
        // Une image de la séquence donne son motif.
        let pattern = sequence_pattern(&dir.join("seq").join("img_008.png")).unwrap();
        assert_eq!(pattern, seq);
        let info = probe(&seq).unwrap();
        assert_eq!((info.frames, info.sequence_start), (Some(6), Some(7)));
        let store = FootageStore::new();
        // Image 2 de la séquence (img_009) : rouge 40.
        let img = store.frame(&seq, 2.0 / SEQUENCE_FPS + 1e-3).unwrap();
        assert_eq!(red(&img), 40);
        // WebM : décodeur libvpx, colonne de droite transparente.
        assert_eq!(probe(&webm).unwrap().decoder, Some("libvpx-vp9"));
        let img = store.frame(&webm, 0.0).unwrap();
        let px = img.data.data();
        assert_eq!(px[3], 255);
        assert_eq!(px[12 * 4 + 3], 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Vidéo de test : 12 images à 12 i/s, l'image `n` est unie de rouge `20·n`.
    fn test_video(dir: &Path) -> Option<PathBuf> {
        let path = dir.join("ramp.mkv");
        let filter = "color=c=black:s=16x8:r=12:d=1,geq=r='20*N':g=0:b=0";
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", filter])
            .args(["-c:v", "ffv1", "-pix_fmt", "bgr0"])
            .arg(&path)
            .status()
            .ok()?
            .success();
        ok.then_some(path)
    }

    fn red(img: &ImageData) -> u8 {
        img.data.data()[0]
    }

    #[test]
    fn decodes_exact_frames_in_any_order() {
        let dir = std::env::temp_dir().join(format!("kinetik-footage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let Some(path) = test_video(&dir) else {
            eprintln!("ffmpeg absent : test ignoré");
            return;
        };
        let store = FootageStore::new();
        let info = store.info(&path).unwrap();
        assert_eq!((info.width, info.height), (16, 8));
        assert_eq!(info.frames, Some(12));
        let at = |n: f64| red(&store.frame(&path, n / 12.0).unwrap());
        // En avant, en arrière (relance), plus loin (relance), dans le cache.
        for n in [0, 1, 5, 2, 11, 3, 3, 0, 7] {
            assert_eq!(at(f64::from(n)), (20 * n) as u8, "image {n}");
        }
        // Au-delà de la fin : dernière image.
        assert_eq!(at(40.0), 220);
        assert!(store.errors().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_media_is_reported() {
        let store = FootageStore::new();
        assert!(store.frame(Path::new("/nulle/part.mp4"), 0.0).is_none());
        assert_eq!(store.errors().len(), 1);
    }
}
