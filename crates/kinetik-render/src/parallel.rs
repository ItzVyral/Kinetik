//! Rendu d'une suite d'images sur plusieurs cœurs : un [`Renderer`] jumeau par fil (même GPU),
//! images livrées **dans l'ordre**. La construction des scènes (texte, formes, expressions) se
//! fait en parallèle sur le CPU ; le GPU reçoit les soumissions de tous les fils.

use crate::{Image, RenderError, Renderer};
use kinetik_core::Project;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

/// Nombre de fils de rendu : `KINETIK_RENDER_THREADS`, sinon les cœurs disponibles (8 au plus :
/// au-delà, le GPU sature et la mémoire des cibles grossit pour rien).
pub fn default_threads() -> usize {
    std::env::var("KINETIK_RENDER_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(std::num::NonZero::get)
                .unwrap_or(1)
                .min(8)
        })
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
    let workers = threads.clamp(1, times.len().max(1));
    if workers == 1 {
        for (i, &t) in times.iter().enumerate() {
            let img = renderer
                .render_scaled(project, comp_id, t, scale)
                .map_err(|e| e.to_string())?;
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
                    let img = r.render_scaled(project, comp_id, t, scale);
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
