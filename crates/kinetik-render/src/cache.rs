//! Cache disque des images rendues, persistant entre les sessions (phase 20).
//!
//! Le rendu est une fonction pure `render(projet, comp, t)` (CLAUDE.md) : une image se
//! retrouve par l'empreinte de ce qui la détermine. La clé combine
//! - l'**empreinte du projet** : son texte RON, la taille et la date de chaque média, la version
//!   du moteur ([`RENDER_VERSION`]) — toute modification du projet change toutes les clés ;
//! - la composition, l'instant (à la microseconde) et l'échelle de rendu.
//!
//! Images en PNG à compression rapide dans `$XDG_CACHE_HOME/kinetik/images` (par défaut
//! `~/.cache`), plafonnées à 4 Gio (`KINETIK_CACHE_MB`) : les plus anciennes partent d'abord.
//! `KINETIK_CACHE=0` le désactive. Les écritures passent par un fil dédié qui ne bloque jamais
//! le rendu (image non mise en cache si la file est pleine), en fichier temporaire renommé :
//! un fil de rendu ne lit jamais un fichier à moitié écrit.

use crate::Image;
use kinetik_core::Project;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};

/// Version du moteur de rendu dans les clés : à augmenter quand un rendu change.
pub const RENDER_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "-r1");
/// Plafond par défaut (octets).
const DEFAULT_MAX: u64 = 4 << 30;

/// FNV-1a 64 bits (empreinte stable d'une exécution à l'autre).
#[derive(Debug, Clone, Copy)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    pub fn finish(self) -> u64 {
        self.0
    }
}

/// Empreinte de tout ce qui détermine les images d'un projet (`dir` : dossier du projet, pour
/// les médias en chemin relatif).
pub fn project_hash(project: &Project, dir: Option<&Path>) -> u64 {
    let mut h = Fnv::default();
    h.write(RENDER_VERSION.as_bytes());
    h.write(ron::to_string(project).unwrap_or_default().as_bytes());
    for asset in project.assets.values() {
        let p = Path::new(&asset.path);
        let p = match dir {
            Some(d) if p.is_relative() => d.join(p),
            _ => p.to_owned(),
        };
        if let Ok(m) = std::fs::metadata(&p) {
            h.write(&m.len().to_le_bytes());
            if let Ok(t) = m.modified().and_then(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .map_err(std::io::Error::other)
            }) {
                h.write(&t.as_nanos().to_le_bytes());
            }
        }
    }
    h.finish()
}

/// Clé d'une image.
pub fn frame_key(project: u64, comp_id: &str, t: f64, scale: f64) -> String {
    let mut h = Fnv::default();
    h.write(&project.to_le_bytes());
    h.write(comp_id.as_bytes());
    h.write(&((t * 1e6).round() as i64).to_le_bytes());
    h.write(&((scale * 1e6).round() as i64).to_le_bytes());
    format!("{:016x}", h.finish())
}

/// Cache disque.
#[derive(Debug)]
pub struct FrameCache {
    dir: PathBuf,
    max_bytes: u64,
    writer: Mutex<Option<Writer>>,
    puts: AtomicU32,
}

/// Fil d'écriture et sa file.
#[derive(Debug)]
struct Writer {
    tx: SyncSender<(PathBuf, Image)>,
    handle: std::thread::JoinHandle<()>,
}

impl FrameCache {
    /// Cache à l'emplacement habituel, sauf `KINETIK_CACHE=0`.
    pub fn open_default() -> Option<Self> {
        if std::env::var("KINETIK_CACHE").is_ok_and(|v| v == "0") {
            return None;
        }
        let base = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
        let max = std::env::var("KINETIK_CACHE_MB")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map_or(DEFAULT_MAX, |mb| mb << 20);
        Some(Self::new(base.join("kinetik").join("images"), max))
    }

    pub fn new(dir: PathBuf, max_bytes: u64) -> Self {
        Self {
            dir,
            max_bytes,
            writer: Mutex::new(None),
            puts: AtomicU32::new(0),
        }
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(&key[..2]).join(format!("{key}.png"))
    }

    /// Image de clé `key`, si elle est en cache.
    pub fn get(&self, key: &str) -> Option<Image> {
        let file = std::fs::File::open(self.path(key)).ok()?;
        let decoder = png::Decoder::new(std::io::BufReader::new(file));
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut buf).ok()?;
        if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
            return None;
        }
        buf.truncate(info.buffer_size());
        Some(Image {
            width: info.width,
            height: info.height,
            pixels: buf,
        })
    }

    /// Met `img` en cache sous `key`, en tâche de fond (sans attendre ; abandonnée si la file
    /// d'écriture est pleine).
    pub fn put(&self, key: &str, img: &Image) {
        let path = self.path(key);
        if path.exists() {
            return;
        }
        let Ok(mut w) = self.writer.lock() else {
            return;
        };
        if w.is_none() {
            let (tx, rx) = sync_channel::<(PathBuf, Image)>(16);
            let (dir, max) = (self.dir.clone(), self.max_bytes);
            let spawned = std::thread::Builder::new()
                .name("kinetik-cache".into())
                .spawn(move || {
                    let mut n = 0u32;
                    for (path, img) in rx {
                        let _ = write(&path, &img);
                        n += 1;
                        if n % 64 == 0 {
                            evict(&dir, max);
                        }
                    }
                    evict(&dir, max);
                });
            let Ok(handle) = spawned else {
                return;
            };
            *w = Some(Writer { tx, handle });
        }
        if let Some(writer) = w.as_ref() {
            match writer.tx.try_send((path, img.clone())) {
                Ok(()) => {
                    self.puts.fetch_add(1, Ordering::Relaxed);
                }
                Err(TrySendError::Full(_)) => {}
                Err(TrySendError::Disconnected(_)) => *w = None,
            }
        }
    }

    /// Attend la fin des écritures en cours (fin d'export, tests).
    pub fn flush(&self) {
        let writer = self.writer.lock().ok().and_then(|mut w| w.take());
        if let Some(Writer { tx, handle }) = writer {
            drop(tx);
            let _ = handle.join();
        }
    }

    /// Images envoyées à l'écriture.
    pub fn puts(&self) -> u32 {
        self.puts.load(Ordering::Relaxed)
    }
}

impl Drop for FrameCache {
    /// Les écritures en file sont terminées (fin d'un export en ligne de commande).
    fn drop(&mut self) {
        self.flush();
    }
}

/// Écrit `img` en PNG rapide dans `path` (fichier temporaire puis renommage).
fn write(path: &Path, img: &Image) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    {
        let file = std::fs::File::create(&tmp)?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc.write_header().map_err(std::io::Error::other)?;
        w.write_image_data(&img.pixels)
            .map_err(std::io::Error::other)?;
        w.finish().map_err(std::io::Error::other)?;
    }
    std::fs::rename(&tmp, path)
}

/// Supprime les images les plus anciennes au-delà de `max` octets (jusqu'à 90 %).
fn evict(dir: &Path, max: u64) {
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    let Ok(subs) = std::fs::read_dir(dir) else {
        return;
    };
    for sub in subs.flatten() {
        let Ok(entries) = std::fs::read_dir(sub.path()) else {
            continue;
        };
        for e in entries.flatten() {
            if let Ok(m) = e.metadata() {
                let t = m.modified().unwrap_or(std::time::UNIX_EPOCH);
                files.push((t, m.len(), e.path()));
            }
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= max / 10 * 9 {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    fn image(v: u8) -> Image {
        Image {
            width: 4,
            height: 2,
            pixels: vec![v; 4 * 2 * 4],
        }
    }

    #[test]
    fn keys_depend_on_everything_that_shapes_a_frame() {
        let k = frame_key(1, "main", 0.5, 1.0);
        assert_eq!(k, frame_key(1, "main", 0.5, 1.0));
        assert_ne!(k, frame_key(2, "main", 0.5, 1.0));
        assert_ne!(k, frame_key(1, "autre", 0.5, 1.0));
        assert_ne!(k, frame_key(1, "main", 0.5 + 1.0 / 30.0, 1.0));
        assert_ne!(k, frame_key(1, "main", 0.5, 0.5));
        let mut p = Project::default();
        let h = project_hash(&p, None);
        assert_eq!(h, project_hash(&p, None));
        p.comps.insert(
            "main".into(),
            kinetik_core::Composition::new("c", (8, 8), kinetik_core::FrameRate::FPS_30, 1.0),
        );
        assert_ne!(h, project_hash(&p, None));
    }

    #[test]
    fn frames_round_trip_and_old_ones_are_evicted() {
        let dir = std::env::temp_dir().join(format!("kinetik-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = FrameCache::new(dir.clone(), 1 << 30);
        assert!(cache.get("00aa").is_none());
        cache.put("00aa", &image(7));
        cache.flush();
        let back = cache.get("00aa").unwrap();
        assert_eq!((back.width, back.height), (4, 2));
        assert_eq!(back.pixels, image(7).pixels);
        // Plafond minuscule : l'éviction vide le cache.
        evict(&dir, 1);
        assert!(cache.get("00aa").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
