//! Détourage d'un clip : décodage par ffmpeg (RGBA), un masque par image, masque encodé sans
//! perte (FFV1, niveaux de gris) en une vidéo lisible comme un métrage, utilisable en cache de
//! luminance.

use crate::Segmenter;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};

/// Mémoire réservée par fil de détourage (pic mesuré : ~580 Mo pour une image 1080p).
const BYTES_PER_WORKER: u64 = 800 << 20;

/// Fils de détourage : un par cœur, autant que la mémoire libre le permet (8 au plus).
pub fn default_threads() -> usize {
    let cores = std::thread::available_parallelism()
        .map(std::num::NonZero::get)
        .unwrap_or(1)
        .min(8);
    let by_memory = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|info| {
            let line = info.lines().find(|l| l.starts_with("MemAvailable:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .map_or(cores, |kib| {
            usize::try_from((kib * 1024).saturating_sub(1 << 30) / BYTES_PER_WORKER).unwrap_or(1)
        });
    cores.min(by_memory).max(1)
}

/// Taille et cadence d'une vidéo (ffprobe).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoInfo {
    pub width: usize,
    pub height: usize,
    pub fps: f64,
    /// Durée (s), si connue.
    pub duration: Option<f64>,
}

/// Lit taille, cadence et durée du premier flux vidéo.
pub fn probe(path: &Path) -> Result<VideoInfo, String> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate:format=duration",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("ffprobe introuvable : {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let field = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
            .map(str::trim)
    };
    let num = |k: &str| field(k).and_then(|v| v.parse::<f64>().ok());
    let (Some(w), Some(h)) = (num("width"), num("height")) else {
        return Err(format!("{} : pas de flux vidéo", path.display()));
    };
    let fps = field("avg_frame_rate")
        .and_then(|r| {
            let (a, b) = r.split_once('/')?;
            let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
            (a > 0.0 && b > 0.0).then_some(a / b)
        })
        .unwrap_or(25.0);
    Ok(VideoInfo {
        width: w as usize,
        height: h as usize,
        fps,
        duration: num("duration"),
    })
}

/// Écart moyen absolu entre deux images RGBA (0–255) : sert à reconnaître les images tenues
/// de l'anime (dessinées « en deux » ou « en trois »), dont le masque est réutilisé.
fn mean_abs_diff(a: &[u8], b: &[u8]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return f64::MAX;
    }
    // Un pixel sur 7 suffit pour une décision « identique ou non ».
    let (mut s, mut n) = (0u64, 0u64);
    for i in (0..a.len()).step_by(7 * 4) {
        for c in 0..3 {
            s += u64::from(a[i + c].abs_diff(b[i + c]));
            n += 1;
        }
    }
    s as f64 / n.max(1) as f64
}

/// Médiane, pixel par pixel, de trois masques de même taille.
fn median3(a: &[u8], b: &[u8], c: &[u8]) -> Vec<u8> {
    a.iter()
        .zip(b)
        .zip(c)
        .map(|((&x, &y), &z)| x.max(y).min(x.min(y).max(z)))
        .collect()
}

/// Bilan d'un détourage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// Images écrites.
    pub frames: u64,
    /// Images passées dans le modèle (les autres reprennent le masque précédent).
    pub inferred: u64,
}

/// Détoure `input` de `start` à `start + duration` (secondes du média) et écrit le masque dans
/// `output` (`.mkv`, FFV1 gris, même taille et même cadence que la source : l'image k du masque
/// correspond à l'instant `start + k / fps` de la source). Les images différentes sont réparties
/// entre `threads` fils (un modèle chacun) ; une image tenue reprend le masque de la
/// précédente. `progress(fait, total)` renvoie `false` pour arrêter.
pub fn segment_clip(
    model: &Path,
    threads: usize,
    input: &Path,
    start: f64,
    duration: f64,
    output: &Path,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Summary, String> {
    let info = probe(input)?;
    let (w, h) = (info.width, info.height);
    let total = (duration * info.fps).round().max(1.0) as u64;
    let threads = threads.max(1);
    // Fils : chacun charge son modèle et traite les images qu'on lui confie.
    let (job_tx, job_rx) = mpsc::sync_channel::<(u64, Vec<u8>)>(threads * 2);
    let job_rx = Arc::new(Mutex::new(job_rx));
    let (res_tx, res_rx) = mpsc::channel::<(u64, Result<Vec<u8>, String>)>();
    let mut workers = Vec::new();
    for _ in 0..threads {
        let (job_rx, res_tx, model) = (Arc::clone(&job_rx), res_tx.clone(), model.to_owned());
        workers.push(std::thread::spawn(move || {
            let seg = match Segmenter::load(&model) {
                Ok(s) => s,
                Err(e) => {
                    let _ = res_tx.send((u64::MAX, Err(e)));
                    return;
                }
            };
            loop {
                let job = match job_rx.lock() {
                    Ok(rx) => rx.recv(),
                    Err(_) => break,
                };
                let Ok((k, frame)) = job else { break };
                if res_tx.send((k, seg.mask(&frame, w, h))).is_err() {
                    break;
                }
            }
        }));
    }
    drop(res_tx);

    let mut dec = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-ss",
            &format!("{:.6}", start.max(0.0)),
            "-i",
        ])
        .arg(input)
        .args([
            "-t",
            &format!("{:.6}", duration.max(0.0)),
            "-an",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ffmpeg introuvable : {e}"))?;
    if let Some(dir) = output.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{} : {e}", dir.display()))?;
    }
    let mut enc = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "gray",
            "-s",
            &format!("{w}x{h}"),
            "-r",
            &format!("{}", info.fps),
            "-i",
            "-",
            "-c:v",
            "ffv1",
            "-level",
            "3",
            "-pix_fmt",
            "gray",
        ])
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ffmpeg introuvable : {e}"))?;
    let (Some(mut src), Some(mut sink)) = (dec.stdout.take(), enc.stdin.take()) else {
        return Err("ffmpeg : flux indisponibles".into());
    };

    // source[k] : image dont le masque sert à l'image k (elle-même, ou la dernière différente).
    let mut source: Vec<u64> = Vec::new();
    let mut masks: HashMap<u64, Vec<u8>> = HashMap::new();
    let mut written = 0u64;
    let mut error: Option<String> = None;
    let mut stopped = false;
    let mut summary = Summary {
        frames: 0,
        inferred: 0,
    };
    // Écrit dans l'ordre tout ce qui est prêt.
    // Écrit dans l'ordre tout ce qui est prêt. Lissage temporel : le masque de l'image k est la
    // médiane des masques k−1, k, k+1 (un raté isolé du modèle, image entièrement blanche ou
    // fond à moitié gris, disparaît sans flouter le mouvement). `finished` : toutes les images
    // sont lues (la dernière n'a pas de suivante).
    let mut prev: Option<Vec<u8>> = None;
    let mut flush = |source: &[u64],
                     masks: &mut HashMap<u64, Vec<u8>>,
                     written: &mut u64,
                     sink: &mut std::process::ChildStdin,
                     finished: bool|
     -> Result<bool, String> {
        loop {
            let w = *written as usize;
            let Some(&u) = source.get(w) else { break };
            let Some(cur) = masks.get(&u) else { break };
            let next = match source.get(w + 1) {
                Some(n) => match masks.get(n) {
                    Some(m) => m,
                    None => break,
                },
                None if finished => cur,
                None => break,
            };
            let before = prev.as_ref().unwrap_or(cur);
            let out = median3(before, cur, next);
            sink.write_all(&out)
                .map_err(|e| format!("écriture du masque : {e}"))?;
            prev = Some(cur.clone());
            *written += 1;
            masks.retain(|&id, _| id >= u);
            if !progress(*written, total.max(*written)) {
                return Ok(false);
            }
        }
        Ok(true)
    };
    let collect = |masks: &mut HashMap<u64, Vec<u8>>, block: bool| -> Option<String> {
        let mut take = |r: (u64, Result<Vec<u8>, String>)| match r.1 {
            Ok(m) => {
                masks.insert(r.0, m);
                None
            }
            Err(e) => Some(e),
        };
        if block
            && let Ok(r) = res_rx.recv()
            && let Some(e) = take(r)
        {
            return Some(e);
        }
        while let Ok(r) = res_rx.try_recv() {
            if let Some(e) = take(r) {
                return Some(e);
            }
        }
        None
    };
    let mut frame = vec![0u8; w * h * 4];
    let mut last_unique: Option<(u64, Vec<u8>)> = None;
    let mut k = 0u64;
    while src.read_exact(&mut frame).is_ok() {
        let held = last_unique
            .as_ref()
            .is_some_and(|(_, img)| mean_abs_diff(img, &frame) < 1.0);
        if held {
            let u = last_unique.as_ref().map_or(k, |l| l.0);
            source.push(u);
        } else {
            source.push(k);
            summary.inferred += 1;
            last_unique = Some((k, frame.clone()));
            if job_tx.send((k, frame.clone())).is_err() {
                error = Some("fils de détourage arrêtés".into());
                break;
            }
        }
        summary.frames += 1;
        k += 1;
        if let Some(e) = collect(&mut masks, false) {
            error = Some(e);
            break;
        }
        match flush(&source, &mut masks, &mut written, &mut sink, false) {
            Ok(true) => {}
            Ok(false) => {
                stopped = true;
                break;
            }
            Err(e) => {
                error = Some(e);
                break;
            }
        }
    }
    drop(job_tx);
    // Fin : attendre les derniers masques.
    while error.is_none() && !stopped && written < summary.frames {
        if let Some(e) = collect(&mut masks, true) {
            error = Some(e);
            break;
        }
        match flush(&source, &mut masks, &mut written, &mut sink, true) {
            Ok(true) => {}
            Ok(false) => stopped = true,
            Err(e) => error = Some(e),
        }
        if masks.is_empty() && res_rx_closed(&workers) && written < summary.frames {
            error = Some("détourage incomplet".into());
        }
    }
    drop(sink);
    let _ = dec.kill();
    let _ = dec.wait();
    for wk in workers {
        let _ = wk.join();
    }
    let status = enc.wait().map_err(|e| e.to_string())?;
    if let Some(e) = error {
        return Err(e);
    }
    if stopped {
        return Err("détourage interrompu".into());
    }
    if !status.success() || summary.frames == 0 {
        return Err(format!(
            "{} : encodage du masque impossible",
            output.display()
        ));
    }
    Ok(summary)
}

/// Tous les fils sont-ils terminés ?
fn res_rx_closed(workers: &[std::thread::JoinHandle<()>]) -> bool {
    workers.iter().all(std::thread::JoinHandle::is_finished)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    fn median_removes_isolated_glitches() {
        assert_eq!(
            median3(&[0, 255, 10], &[255, 255, 200], &[0, 0, 100]),
            vec![0, 255, 100]
        );
    }

    #[test]
    fn held_frames_are_detected() {
        let a = vec![10u8; 64 * 4];
        let mut b = a.clone();
        assert_eq!(mean_abs_diff(&a, &b), 0.0);
        for p in b.chunks_exact_mut(4) {
            p[0] = 200;
        }
        assert!(mean_abs_diff(&a, &b) > 50.0);
        assert_eq!(mean_abs_diff(&a, &a[..8]), f64::MAX);
    }
}
