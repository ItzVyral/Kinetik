//! Règle de la timeline (mesures/temps ou timecode) et magnétisme.
//!
//! Mode « Beat » (`08-interface-et-raccourcis.md` §3) : graduations en mesures et temps, numérotées
//! à partir de 1 comme dans AE et les DAW ; magnétisme par défaut sur la double-croche (1/16).

use kinetik_core::{FrameRate, Tempo};

/// Graduation de la règle.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    /// Temps de comp (s).
    pub t: f64,
    /// Importance : 0 = majeure (étiquetée), 1 = temps, 2 = subdivision.
    pub level: u8,
    pub label: Option<String>,
}

/// Timecode `m:ss:ff` (AE).
pub fn timecode(t: f64, fps: FrameRate) -> String {
    let frame = fps.time_to_frame(t.max(0.0));
    let per_sec = fps.fps().round().max(1.0) as i64;
    let (secs, ff) = (frame / per_sec, frame % per_sec);
    format!("{}:{:02}:{:02}", secs / 60, secs % 60, ff)
}

/// Position musicale `mesure.temps` (1-indexés) d'un temps de comp.
pub fn bar_beat_label(t: f64, tempo: &Tempo) -> String {
    let (bar, beat) = tempo.bar_and_beat(tempo.secs_to_beats(t));
    format!("{}.{}", bar + 1, beat.floor() as i64 + 1)
}

/// Graduations visibles entre `t0` et `t1` pour `px_per_sec` pixels par seconde : on garde le
/// niveau de détail le plus fin dont les graduations restent espacées d'au moins `min_px`.
pub fn ticks(
    t0: f64,
    t1: f64,
    px_per_sec: f64,
    min_px: f64,
    tempo: Option<&Tempo>,
    fps: FrameRate,
) -> Vec<Tick> {
    // Plage absurde (zone infinie ou trop de graduations) : rien plutôt qu'une boucle sans fin.
    if !(px_per_sec > 0.0 && t0.is_finite() && t1.is_finite() && t1 > t0)
        || (t1 - t0) * px_per_sec > 1e6
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    match tempo {
        Some(tempo) => {
            // Densité selon le temps le plus rapide de la carte (graduations jamais trop
            // serrées), position en beats (la carte de tempo est suivie).
            let fastest = tempo
                .changes
                .as_slice()
                .iter()
                .map(|c| c.bpm)
                .fold(tempo.bpm, f64::max);
            let beat = 60.0 / fastest.max(1e-6);
            let per_bar = u32::from(tempo.beats_per_bar.max(1));
            // Pas d'étiquette : 1, 2, 4, 8… mesures selon le zoom.
            let bar_px = beat * f64::from(per_bar) * px_per_sec;
            let mut label_every = 1u32;
            while bar_px * f64::from(label_every) < min_px * 3.0 && label_every < 4096 {
                label_every *= 2;
            }
            // Subdivision la plus fine affichable : 1/4 de temps, 1 temps, ou mesures seules.
            let sub = if beat / 4.0 * px_per_sec >= min_px {
                4
            } else if beat * px_per_sec >= min_px {
                1
            } else {
                0
            };
            // Pas en beats.
            let step = if sub > 0 {
                1.0 / f64::from(sub)
            } else {
                f64::from(per_bar)
            };
            let units_per_bar = if sub > 0 { per_bar * sub } else { 1 };
            let first = (tempo.secs_to_beats(t0) / step).floor() as i64;
            let last = (tempo.secs_to_beats(t1) / step).ceil() as i64;
            for n in first..=last {
                let t = tempo.beats_to_secs(n as f64 * step);
                let in_bar = n.rem_euclid(i64::from(units_per_bar)) as u32;
                let bar = n.div_euclid(i64::from(units_per_bar));
                let level = if in_bar == 0 {
                    0
                } else if sub > 0 && in_bar % sub == 0 {
                    1
                } else {
                    2
                };
                let label = (level == 0 && bar.rem_euclid(i64::from(label_every)) == 0)
                    .then(|| (bar + 1).to_string());
                out.push(Tick {
                    t,
                    level: if level == 0 && label.is_none() {
                        1
                    } else {
                        level
                    },
                    label,
                });
            }
        }
        None => {
            // Secondes, avec pas de 1, 2, 5, 10, 30, 60 s ; images si le zoom le permet.
            let frame = fps.frame_duration();
            let candidates = [1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 120.0, 300.0];
            let label_step = candidates
                .iter()
                .copied()
                .find(|s| s * px_per_sec >= min_px * 3.0)
                .unwrap_or(600.0);
            let minor = if frame * px_per_sec >= min_px {
                frame
            } else if label_step / 5.0 * px_per_sec >= min_px {
                label_step / 5.0
            } else {
                label_step
            };
            let first = (t0 / minor).floor() as i64;
            let last = (t1 / minor).ceil() as i64;
            for n in first..=last {
                let t = n as f64 * minor;
                let major = ((t / label_step) - (t / label_step).round()).abs() < 1e-6;
                out.push(Tick {
                    t,
                    level: if major { 0 } else { 2 },
                    label: major.then(|| timecode(t, fps)),
                });
            }
        }
    }
    out.retain(|k| k.t >= t0 - 1e-9 && k.t <= t1 + 1e-9);
    out
}

/// Magnétisme : le candidat le plus proche de `t` à moins de `threshold` secondes, sinon `t`.
/// Les candidats sont les temps musicaux (grille 1/16), les images, les marqueurs, les
/// keyframes des autres calques…
pub fn snap(t: f64, candidates: impl IntoIterator<Item = f64>, threshold: f64) -> f64 {
    candidates
        .into_iter()
        .map(|c| (c, (c - t).abs()))
        .filter(|(_, d)| *d <= threshold)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(t, |(c, _)| c)
}

/// Candidats de grille autour de `t` : double-croche la plus proche si un tempo existe, sinon
/// l'image la plus proche.
pub fn grid_candidates(t: f64, tempo: Option<&Tempo>, fps: FrameRate) -> Vec<f64> {
    match tempo {
        Some(tempo) => vec![tempo.snap(t, 4)],
        None => vec![fps.frame_to_time(fps.time_to_frame(t))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecode_and_bar_labels() {
        assert_eq!(timecode(61.5, FrameRate::FPS_30), "1:01:15");
        let tempo = Tempo::new(120.0, 0.0, 4);
        // 74,040 s à 117 BPM… ici 120 BPM : 2 s = 1 mesure.
        assert_eq!(bar_beat_label(0.0, &tempo), "1.1");
        assert_eq!(bar_beat_label(2.5, &tempo), "2.2");
        let nd = Tempo::new(117.0, 0.186, 4);
        // Refrain de NIGHT DANCER : mesure 37 (la « mesure 36 » 0-indexée de la référence).
        assert_eq!(bar_beat_label(74.040, &nd), "37.1");
    }

    #[test]
    fn beat_ticks_adapt_to_zoom() {
        let tempo = Tempo::new(120.0, 0.0, 4);
        // 200 px/s : un temps = 100 px, 1/4 de temps = 25 px → subdivisions visibles.
        let t = ticks(0.0, 2.0, 200.0, 20.0, Some(&tempo), FrameRate::FPS_30);
        assert_eq!(t.len(), 17);
        assert_eq!(t[0].label.as_deref(), Some("1"));
        assert_eq!((t[4].level, t[1].level), (1, 2));
        assert_eq!(t[16].label.as_deref(), Some("2"));
        // Zoom arrière : mesures seules, étiquetées une sur deux ou moins.
        let t = ticks(0.0, 64.0, 10.0, 20.0, Some(&tempo), FrameRate::FPS_30);
        assert!(t.iter().all(|k| k.level <= 1));
        assert!(t.iter().filter(|k| k.label.is_some()).count() < t.len());
    }

    #[test]
    fn degenerate_ranges_are_empty() {
        assert!(ticks(0.0, f64::INFINITY, 100.0, 20.0, None, FrameRate::FPS_30).is_empty());
        assert!(ticks(0.0, 1e9, 100.0, 20.0, None, FrameRate::FPS_30).is_empty());
        assert!(ticks(f64::NAN, 1.0, 100.0, 20.0, None, FrameRate::FPS_30).is_empty());
    }

    #[test]
    fn second_ticks_without_tempo() {
        let t = ticks(0.0, 10.0, 50.0, 20.0, None, FrameRate::FPS_30);
        let labels: Vec<_> = t.iter().filter_map(|k| k.label.clone()).collect();
        assert_eq!(
            labels,
            vec![
                "0:00:00", "0:02:00", "0:04:00", "0:06:00", "0:08:00", "0:10:00"
            ]
        );
    }

    #[test]
    fn snapping() {
        let tempo = Tempo::new(120.0, 0.0, 4);
        // Grille 1/16 à 120 BPM : pas de 0,125 s.
        assert_eq!(
            grid_candidates(0.30, Some(&tempo), FrameRate::FPS_30),
            vec![0.25]
        );
        assert_eq!(snap(0.30, [0.25, 1.0], 0.1), 0.25);
        assert_eq!(snap(0.30, [0.25, 1.0], 0.01), 0.30);
        let c = grid_candidates(0.51, None, FrameRate::FPS_30);
        assert!((c[0] - 0.5).abs() < 1e-9);
    }
}
