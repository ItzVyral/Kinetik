//! Montage automatique sur le rythme (phase 18) : les clips choisis, mis bout à bout dans une
//! nouvelle composition, coupés sur les temps de la musique selon son énergie.
//!
//! - Énergie d'une mesure : nombre de frappes de batterie (grosse caisse, caisse claire,
//!   charleston) qu'elle contient, rapporté à la mesure la plus chargée.
//! - Durée d'un plan : 4 temps si l'énergie est sous ⅓, 2 temps sous ⅔, sinon 1 temps.
//! - Une coupe tombe sur un temps ; en passage énergique, sur la grosse caisse la plus proche
//!   s'il y en a une à moins d'un quart de temps (la frappe exacte, pas la grille).
//! - Les clips tournent dans l'ordre ; chacun reprend là où son plan précédent s'est arrêté,
//!   dans ses points d'entrée et de sortie (début du clip une fois sa fin atteinte).

use crate::edit;
use kinetik_core::{Composition, HitKind, Project, Tempo};

/// Énergie (0–1) de la mesure qui contient `t`.
fn energy(comp: &Composition, tempo: &Tempo, t: f64) -> f64 {
    let bar = tempo.bar_duration();
    let start = tempo.offset + ((t - tempo.offset) / bar).floor() * bar;
    let count = |a: f64, b: f64| {
        [HitKind::Kick, HitKind::Snare, HitKind::Hat]
            .iter()
            .map(|&k| {
                let h = comp.hit_times(k);
                h.partition_point(|&x| x < b) - h.partition_point(|&x| x < a)
            })
            .sum::<usize>()
    };
    let here = count(start, start + bar) as f64;
    // Mesure la plus chargée du morceau (sur la durée de la comp).
    let bars = (comp.duration / bar).ceil() as i64 + 1;
    let max = (0..bars)
        .map(|k| {
            let a = tempo.offset + k as f64 * bar;
            count(a, a + bar)
        })
        .max()
        .unwrap_or(0)
        .max(1) as f64;
    (here / max).clamp(0.0, 1.0)
}

/// Durée d'un plan (temps) selon l'énergie.
fn shot_beats(e: f64) -> f64 {
    if e < 1.0 / 3.0 {
        4.0
    } else if e < 2.0 / 3.0 {
        2.0
    } else {
        1.0
    }
}

/// Coupes du montage de `from` à `to` (temps de comp) : instants des débuts de plan, puis `to`.
pub fn cuts(comp: &Composition, from: f64, to: f64) -> Vec<f64> {
    let tempo = comp.tempo.unwrap_or_default();
    let p = tempo.beat_duration();
    let kicks = comp.hit_times(HitKind::Kick);
    let mut out = vec![from];
    let mut beat = tempo.secs_to_beats(from).round();
    let mut t = from;
    while t < to - p * 0.5 {
        let e = energy(comp, &tempo, t);
        beat += shot_beats(e);
        let mut next = tempo.beats_to_secs(beat);
        if e >= 2.0 / 3.0 {
            let k = kicks.partition_point(|&x| x < next);
            let near = [k.checked_sub(1), Some(k)]
                .into_iter()
                .flatten()
                .filter_map(|i| kicks.get(i).copied())
                .filter(|&x| (x - next).abs() < p / 4.0)
                .min_by(|a, b| (a - next).abs().total_cmp(&(b - next).abs()));
            if let Some(kick) = near {
                next = kick;
            }
        }
        if next >= to - p * 0.5 {
            break;
        }
        out.push(next);
        t = next;
    }
    out.push(to);
    out
}

/// Monte les clips `clips` (identifiants d'assets vidéo) sur la musique de la comp `comp_id`,
/// de 0 à la fin de la comp, dans une nouvelle comp ; renvoie son identifiant.
pub fn auto_montage(project: &mut Project, comp_id: &str, clips: &[String]) -> Option<String> {
    if clips.is_empty() {
        return None;
    }
    let src = project.comps.get(comp_id)?.clone();
    let mut comp = Composition::new("Montage auto", src.size, src.fps, src.duration);
    comp.bg = src.bg;
    comp.tempo = src.tempo;
    comp.audio = src.audio.clone();
    comp.hits = src.hits.clone();
    let id = {
        let mut k = 1;
        loop {
            let id = if k == 1 {
                "montage".to_owned()
            } else {
                format!("montage_{k}")
            };
            if !project.comps.contains_key(&id) {
                break id;
            }
            k += 1;
        }
    };
    let cuts = cuts(&comp, 0.0, comp.duration);
    project.comps.insert(id.clone(), comp);
    // Plage de chaque clip et position courante.
    let ranges: Vec<(f64, f64)> = clips
        .iter()
        .map(|c| {
            let a = project.assets.get(c);
            a.and_then(|a| a.marks)
                .or_else(|| a.and_then(|a| a.duration).map(|d| (0.0, d)))
                .unwrap_or((0.0, 1.0))
        })
        .collect();
    let mut cursor: Vec<f64> = ranges.iter().map(|r| r.0).collect();
    for (k, w) in cuts.windows(2).enumerate() {
        let (t0, t1) = (w[0], w[1]);
        let c = k % clips.len();
        let len = t1 - t0;
        let (a, b) = ranges[c];
        if cursor[c] + len > b + 1e-6 {
            cursor[c] = a;
        }
        let media = (cursor[c], (cursor[c] + len).min(b));
        cursor[c] += len;
        edit::place_clip(project, &id, &clips[c], Some(media), t0)?;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;
    use kinetik_core::{FrameRate, HitTrack, LayerKind};

    /// 120 BPM, 8 s : calme pendant 4 s (une grosse caisse par mesure), puis énergique (grosse
    /// caisse sur chaque temps, légèrement en retard, et charleston en croches).
    fn song() -> Composition {
        let mut c = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 8.0);
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        let mut kicks = vec![0.0, 2.0];
        kicks.extend((8..16).map(|k| f64::from(k) * 0.5 + 0.03));
        c.hits = vec![
            HitTrack {
                kind: HitKind::Kick,
                times: kicks,
            },
            HitTrack {
                kind: HitKind::Hat,
                times: (16..32).map(|k| f64::from(k) * 0.25).collect(),
            },
        ];
        c
    }

    #[test]
    fn calm_bars_get_long_shots_and_energetic_ones_cut_on_the_kick() {
        let c = song();
        let cuts = cuts(&c, 0.0, 8.0);
        // Calme : 4 temps (2 s) ; énergique : 1 temps, sur la grosse caisse (+30 ms).
        assert_eq!(&cuts[..3], &[0.0, 2.0, 4.0]);
        let fast: Vec<f64> = cuts[3..cuts.len() - 1].to_vec();
        assert!(!fast.is_empty());
        for (k, t) in fast.iter().enumerate() {
            assert!((t - (4.5 + 0.5 * k as f64 + 0.03)).abs() < 1e-9, "{t}");
        }
        assert_eq!(cuts.last(), Some(&8.0));
    }

    #[test]
    fn clips_rotate_and_resume_where_they_stopped() {
        let mut p = Project::default();
        p.comps.insert("main".into(), song());
        let media = |d| edit::MediaFacts {
            size: (1920, 1080),
            duration: Some(d),
        };
        let a = edit::add_media(&mut p, std::path::Path::new("/c/a.mp4"), None, media(10.0));
        let b = edit::add_media(&mut p, std::path::Path::new("/c/b.mp4"), None, media(3.0));
        let id = auto_montage(&mut p, "main", &[a.clone(), b.clone()]).unwrap();
        let c = &p.comps[&id];
        assert!(
            c.layers
                .iter()
                .all(|l| matches!(l.kind, LayerKind::Footage(_)))
        );
        // Plans dans l'ordre chronologique (le dernier posé est en haut de la pile).
        let mut shots: Vec<_> = c
            .layers
            .iter()
            .map(|l| {
                let LayerKind::Footage(asset) = &l.kind else {
                    unreachable!()
                };
                let t = l.in_time(c.tempo.as_ref());
                (t, asset.clone(), l.local_time(t, c.tempo.as_ref()))
            })
            .collect();
        shots.sort_by(|x, y| x.0.total_cmp(&y.0));
        assert_eq!(shots[0].1, a);
        assert_eq!(shots[1].1, b);
        assert_eq!(shots[2].1, a);
        // « a » reprend à 2 s de média (son premier plan durait 2 s).
        assert!((shots[2].2 - 2.0).abs() < 1e-6, "{}", shots[2].2);
        // « b » (3 s) revient au début une fois sa fin atteinte.
        assert!(shots.iter().filter(|s| s.1 == b).all(|s| s.2 < 3.0));
    }
}
