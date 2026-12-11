//! Rendu d'une suite d'images sur plusieurs cœurs : un [`Renderer`] jumeau par fil (même GPU),
//! images livrées **dans l'ordre**. La construction des scènes (texte, formes, expressions) se
//! fait en parallèle sur le CPU ; le GPU reçoit les soumissions de tous les fils.

use crate::{Image, RenderError, Renderer};
use kinetik_core::Project;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

/// Mémoire (GPU comprise : sur un APU elle est prise dans la RAM) réservée par fil de rendu
/// supplémentaire : cibles, tampons de Vello, rendus hors écran (≈ 500 Mio mesurés sur
/// NIGHT DANCER en 1080p).
const BYTES_PER_THREAD: u64 = 768 << 20;

/// Mémoire disponible (`MemAvailable` de `/proc/meminfo`), si connue.
fn available_memory() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = info.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

/// Nombre de fils de rendu : `KINETIK_RENDER_THREADS`, sinon les cœurs disponibles, 4 au plus
/// (au-delà le GPU sature : le rendu des effets y est le goulot), et autant que la mémoire libre
/// le permet (un fil de plus ≈ [`BYTES_PER_THREAD`]).
pub fn default_threads() -> usize {
    if let Some(n) = std::env::var("KINETIK_RENDER_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
    {
        return n;
    }
    let cores = std::thread::available_parallelism()
        .map(std::num::NonZero::get)
        .unwrap_or(1)
        .min(4);
    let by_memory = available_memory().map_or(cores, |b| {
        // Le premier fil existe déjà (moteur de l'appelant) ; on garde 1 Gio de marge.
        let spare = b.saturating_sub(1 << 30) / BYTES_PER_THREAD;
        usize::try_from(spare)
            .unwrap_or(usize::MAX)
            .saturating_add(1)
    });
    cores.min(by_memory).max(1)
}

/// Rend `comp_id` aux instants `times` (résolution `scale`) avec `threads` fils et appelle
/// `sink(i, image)` pour chaque image dans l'ordre de `times`. `sink` renvoie `Ok(false)` pour
/// arrêter (les fils finissent leur image en cours). Renvoie `Ok(true)` si toutes les images ont
/// été livrées. Les diagnostics des jumeaux sont repris dans `renderer`.
pub fn render_sequence(
    renderer: &mut Renderer,
    project: &Project,
    comp_id: &str,
    times: &[f64],
    scale: f64,
    threads: usize,
    sink: &mut dyn FnMut(usize, Image) -> Result<bool, String>,
) -> Result<bool, String> {
    render_sequence_cached(
        renderer, project, comp_id, times, scale, threads, None, sink,
    )
}

/// Comme [`render_sequence`], en lisant et en remplissant le cache disque `cache`
/// (`(cache, empreinte du projet)`, cf. [`crate::cache`]) : une image déjà rendue avec le même
/// projet n'est pas recalculée.
#[allow(clippy::too_many_arguments, reason = "rendu d'une séquence")]
pub fn render_sequence_cached(
    renderer: &mut Renderer,
    project: &Project,
    comp_id: &str,
    times: &[f64],
    scale: f64,
    threads: usize,
    cache: Option<(&crate::cache::FrameCache, u64)>,
    sink: &mut dyn FnMut(usize, Image) -> Result<bool, String>,
) -> Result<bool, String> {
    let frame = |r: &mut Renderer, t: f64| -> Result<Image, RenderError> {
        let key = cache.map(|(_, h)| crate::cache::frame_key(h, comp_id, t, scale));
        if let (Some((c, _)), Some(k)) = (cache, key.as_ref())
            && let Some(img) = c.get(k)
        {
            return Ok(img);
        }
        let img = r.render_scaled(project, comp_id, t, scale)?;
        if let (Some((c, _)), Some(k)) = (cache, key.as_ref()) {
            c.put(k, &img);
        }
        Ok(img)
    };
    let workers = threads.clamp(1, times.len().max(1));
    if workers == 1 {
        for (i, &t) in times.iter().enumerate() {
            let img = frame(renderer, t).map_err(|e| e.to_string())?;
            if !sink(i, img)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    // Jumeaux (le moteur de l'appelant travaille aussi).
    let mut twins = Vec::with_capacity(workers - 1);
    for _ in 1..workers {
        twins.push(renderer.fork().map_err(|e| e.to_string())?);
    }
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    // Borne : un fil ne prend pas d'avance de plus de quelques images sur la sortie.
    let (tx, rx) = mpsc::sync_channel::<(usize, Result<Image, RenderError>)>(workers * 2);
    let result = std::thread::scope(|scope| {
        for r in std::iter::once(&mut *renderer).chain(twins.iter_mut()) {
            let tx = tx.clone();
            let (next, stop) = (&next, &stop);
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&t) = times.get(i) else { break };
                    let img = frame(r, t);
                    if tx.send((i, img)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let mut pending = BTreeMap::new();
        let mut want = 0usize;
        let mut outcome = Ok(true);
        'recv: for (i, img) in rx.iter() {
            pending.insert(i, img);
            while let Some(img) = pending.remove(&want) {
                let step = img
                    .map_err(|e| e.to_string())
                    .and_then(|img| sink(want, img));
                match step {
                    Ok(true) => want += 1,
                    other => {
                        outcome = other.map(|_| false);
                        stop.store(true, Ordering::Relaxed);
                        break 'recv;
                    }
                }
            }
        }
        // Débloque les fils encore en attente d'envoi.
        stop.store(true, Ordering::Relaxed);
        drop(rx);
        outcome
    });
    for t in &twins {
        renderer.absorb(t);
    }
    result
}
