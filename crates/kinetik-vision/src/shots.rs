//! Détection des plans d'une vidéo (phase 13) : un épisode entier découpé en clips.
//!
//! La vidéo est décodée en tout petit (96×54, ffmpeg). Pour chaque image, la différence avec
//! la précédente combine l'écart absolu moyen des couleurs et la distance entre leurs
//! histogrammes (8 niveaux par canal), deux mesures complémentaires : l'histogramme ignore un
//! mouvement dans le même décor, l'écart moyen voit un changement de décor de mêmes couleurs.
//! Une coupe est un **pic** : la différence dépasse à la fois un seuil absolu et 3 fois la
//! médiane de son voisinage (±1 s), et reste le maximum à ±5 images. Les images tenues de
//! l'anime (différence nulle) et les panoramiques (différence modérée mais continue) n'en
//! font pas ; un flash ou un glitch bref non plus : l'image d'avant le pic est deux fois
//! plus proche de celle de 3 images après que le pic lui-même. Un plan dure au moins 0,25 s.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

const W: usize = 96;
const H: usize = 54;
/// Seuil absolu de différence (0–1).
const MIN_DIFF: f64 = 0.08;
/// Durée minimale d'un plan (s).
const MIN_SHOT: f64 = 0.25;

fn histogram(px: &[u8]) -> [f64; 24] {
    let mut h = [0.0f64; 24];
    let n = (px.len() / 3).max(1) as f64;
    for p in px.chunks_exact(3) {
        for c in 0..3 {
            h[c * 8 + (p[c] >> 5) as usize] += 1.0 / n;
        }
    }
    h
}

/// Différence (0–1) entre deux images RGB 96×54.
pub fn difference(a: &[u8], b: &[u8]) -> f64 {
    let mad = a
        .iter()
        .zip(b)
        .map(|(x, y)| f64::from(x.abs_diff(*y)))
        .sum::<f64>()
        / (a.len().max(1) as f64 * 255.0);
    let (ha, hb) = (histogram(a), histogram(b));
    // Distance de variation totale, moyenne des trois canaux.
    let hist = ha.iter().zip(&hb).map(|(x, y)| (x - y).abs()).sum::<f64>() / 6.0;
    // L'écart moyen d'un vrai changement de plan dépasse rarement 0,3 : remis à l'échelle.
    (0.5 * hist + 0.5 * (mad * 2.5).min(1.0)).clamp(0.0, 1.0)
}

/// Images regardées après un pic pour reconnaître un flash.
const FLASH: usize = 3;

/// Coupes (indices d'images où un nouveau plan commence) d'après les différences `d[k]`
/// entre l'image `k` et la précédente, et `skip[k]` entre l'image `k − 1` et l'image
/// `k + FLASH` (par-dessus le pic : faible pour un flash ou un glitch bref, qui ramène au même
/// plan), à `fps` images par seconde.
pub fn cuts(d: &[f64], skip: &[f64], fps: f64) -> Vec<usize> {
    let win = fps.round().max(1.0) as usize;
    let min_gap = (MIN_SHOT * fps).ceil() as usize;
    let mut out: Vec<usize> = Vec::new();
    for k in 1..d.len() {
        let v = d[k];
        if v < MIN_DIFF {
            continue;
        }
        let (a, b) = (k.saturating_sub(5), (k + 6).min(d.len()));
        if d[a..b].iter().any(|&x| x > v) {
            continue;
        }
        let (wa, wb) = (k.saturating_sub(win), (k + win + 1).min(d.len()));
        let mut around: Vec<f64> = d[wa..wb]
            .iter()
            .enumerate()
            .filter(|(i, _)| wa + i != k)
            .map(|(_, &x)| x)
            .collect();
        around.sort_by(f64::total_cmp);
        let median = around.get(around.len() / 2).copied().unwrap_or(0.0);
        if v < 2.5 * median {
            continue;
        }
        // Flash : le plan d'après ressemble à celui d'avant, bien plus qu'au pic.
        if skip.get(k).is_some_and(|&x| x < 0.5 * v) {
            continue;
        }
        if out.last().is_none_or(|&last| k - last >= min_gap) {
            out.push(k);
        }
    }
    out
}

/// Plans `(début, fin)` en secondes de la vidéo `input`. `progress(images lues)` renvoie
/// `false` pour arrêter.
pub fn detect(
    input: &Path,
    progress: &mut dyn FnMut(u64) -> bool,
) -> Result<Vec<(f64, f64)>, String> {
    let info = crate::video::probe(input)?;
    let fps = info.fps.max(1.0);
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(input)
        .args([
            "-an",
            "-vf",
            &format!("scale={W}:{H}:flags=area"),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ffmpeg introuvable : {e}"))?;
    let mut out = child.stdout.take().ok_or("ffmpeg : pas de sortie")?;
    let mut prev: Option<Vec<u8>> = None;
    let mut frame = vec![0u8; W * H * 3];
    let mut diffs = vec![0.0];
    // Dernières images, pour la différence par-dessus un pic (skip[k] entre k − 1 et k + 3).
    let mut ring: std::collections::VecDeque<Vec<u8>> = std::collections::VecDeque::new();
    let mut skip: Vec<f64> = Vec::new();
    let mut n = 0u64;
    while out.read_exact(&mut frame).is_ok() {
        if let Some(p) = &prev {
            diffs.push(difference(p, &frame));
        }
        ring.push_back(frame.clone());
        if ring.len() > FLASH + 2 {
            ring.pop_front();
        }
        if ring.len() == FLASH + 2 {
            // Image j = n ; k = j − FLASH ; skip[k] = diff(image k − 1, image j).
            let k = n as usize - FLASH;
            if skip.len() < k {
                skip.resize(k, 1.0);
            }
            skip.push(difference(&ring[0], &frame));
        }
        prev = Some(frame.clone());
        n += 1;
        if n % 240 == 0 && !progress(n) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("détection interrompue".into());
        }
    }
    let _ = child.wait();
    if n == 0 {
        return Err(format!("{} : aucune image", input.display()));
    }
    let total = n as f64 / fps;
    let mut bounds: Vec<f64> = vec![0.0];
    bounds.extend(cuts(&diffs, &skip, fps).into_iter().map(|k| k as f64 / fps));
    bounds.push(total);
    Ok(bounds.windows(2).map(|w| (w[0], w[1])).collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    /// Trois plans de 2 s à 12 i/s : une mire qui défile (panoramique), un décor tenu (images
    /// identiques), puis un autre décor ; et un flash blanc de 2 images dans le premier.
    #[test]
    fn cuts_are_found_but_pans_held_frames_and_flashes_are_not() {
        let dir = std::env::temp_dir().join(format!("kinetik-shots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("episode.mkv");
        let graph = "testsrc2=s=192x108:r=12:d=2,crop=96:54:x='n*3':y=0,scale=192:108[a];\
                     color=c=0x3060c0:s=192x108:r=12:d=2,drawbox=x=40:y=20:w=60:h=40:c=yellow:t=fill[b];\
                     color=c=0x205020:s=192x108:r=12:d=2,drawgrid=w=24:h=24:c=white[c];\
                     [a][b][c]concat=n=3:v=1:a=0,format=yuv420p,\
                     drawbox=x=0:y=0:w=192:h=108:c=white:t=fill:enable='between(n,6,7)'";
        let ok = Command::new("ffmpeg")
            .args([
                "-v", "error", "-y", "-f", "lavfi", "-i", graph, "-c:v", "ffv1",
            ])
            .arg(&path)
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            eprintln!("ffmpeg absent : test sauté");
            return;
        }
        let shots = detect(&path, &mut |_| true).unwrap();
        let starts: Vec<f64> = shots.iter().map(|s| s.0).collect();
        assert_eq!(starts.len(), 3, "{shots:?}");
        assert!(
            (starts[1] - 2.0).abs() < 0.1 && (starts[2] - 4.0).abs() < 0.1,
            "{shots:?}"
        );
        assert!((shots[2].1 - 6.0).abs() < 0.1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_held_drawing_has_no_difference() {
        let a = vec![120u8; W * H * 3];
        assert_eq!(difference(&a, &a), 0.0);
        let b = vec![10u8; W * H * 3];
        assert!(difference(&a, &b) > 0.5);
    }
}
