//! Validation sur la piste de la vidéo de référence (PLAN.md, phase 4) : 117,0 BPM, un temps fort
//! à 74,040 s (refrain), un changement de section à 92,5 s, grille à moins de 10 ms partout.
//! La piste n'est pas dans le dépôt : `KINETIK_NIGHT_DANCER=<chemin>` ou
//! `~/Téléchargements/NIGHT DANCER.mp3` ; le test est ignoré (et le signale) sans elle.
#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use kinetik_audio::{TrackAnalysis, decode_file};
use std::path::PathBuf;

fn track() -> Option<PathBuf> {
    let p = std::env::var_os("KINETIK_NIGHT_DANCER")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join("Téléchargements/NIGHT DANCER.mp3"))
        })?;
    p.exists().then_some(p)
}

#[test]
fn night_dancer_grid() {
    let Some(path) = track() else {
        eprintln!("NIGHT DANCER.mp3 absent : test ignoré");
        return;
    };
    let clip = decode_file(&path).unwrap();
    let a = TrackAnalysis::new(&clip.mono(), clip.sample_rate);
    let g = a.grid;
    assert!((g.bpm - 117.0).abs() < 0.005, "tempo {}", g.bpm);

    // Le refrain : temps fort de la grille à moins de 10 ms de 74,040 s.
    let k = g.beat_at(74.040).round();
    let t = g.beat_time(k);
    assert!((t - 74.040).abs() < 0.010, "temps à {t}");
    let (bar, beat) = g.bar_beat(t + 1e-6);
    assert_eq!(beat, 1, "74,040 s n'est pas un temps fort");
    // Numérotation à partir de 1 : la mesure 36 de la référence (comptée depuis 0) est la 37.
    assert_eq!(bar, 37);

    // Changement de section à 92,5 s.
    let s = a
        .sections
        .iter()
        .map(|s| s.time)
        .min_by(|x, y| (x - 92.5).abs().total_cmp(&(y - 92.5).abs()))
        .unwrap();
    assert!(
        (s - 92.5).abs() < 0.010,
        "section la plus proche à {s} ({:?})",
        a.sections
    );

    // Pas de dérive : sur chaque quart de la piste, écart moyen grille/attaques < 10 ms.
    for q in 0..4 {
        let (t0, t1) = (
            a.duration * f64::from(q) / 4.0,
            a.duration * f64::from(q + 1) / 4.0,
        );
        let o: Vec<f64> = a
            .checks
            .iter()
            .filter(|c| c.time >= t0 && c.time < t1)
            .map(|c| c.offset)
            .collect();
        let mean = o.iter().sum::<f64>() / o.len().max(1) as f64;
        assert!(
            mean.abs() < 0.010,
            "quart {q} : écart moyen {:.1} ms",
            mean * 1000.0
        );
    }
    assert!(a.median_abs_offset() < 0.005);
}
