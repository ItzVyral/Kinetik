//! Rapport de synchro (`docs/engine/audio-sync.md` §4) : énergie de mouvement par image, puis
//! histogramme des **hausses** de mouvement selon la phase dans le temps musical (8 cases,
//! centrées : la case 0 couvre ±1/16 de temps autour du temps). Une vidéo bien calée a un pic
//! dominant en phase 0, et des pics secondaires en 0,5 puis 0,25/0,75.

/// Nombre de cases de phase.
pub const PHASE_BINS: usize = 8;

/// Énergie de mouvement entre images successives : moyenne des écarts absolus de luminance.
/// `frames` : images en niveaux de gris de même taille. Le premier élément vaut 0.
pub fn motion_energy(frames: &[Vec<u8>]) -> Vec<f64> {
    let mut m = vec![0.0; frames.len()];
    for n in 1..frames.len() {
        let (a, b) = (&frames[n - 1], &frames[n]);
        let sum: u64 = a
            .iter()
            .zip(b)
            .map(|(&x, &y)| u64::from(x.abs_diff(y)))
            .sum();
        m[n] = sum as f64 / a.len().max(1) as f64;
    }
    m
}

/// Rapport de synchro.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncReport {
    /// Poids des hausses de mouvement par case de phase (somme 1, ou 0 sans mouvement).
    pub bins: [f64; PHASE_BINS],
}

impl SyncReport {
    /// `motion[n]` est l'énergie de l'image `n` (temps `n / fps`) ; `first_beat` le temps (s)
    /// d'un temps dans la vidéo.
    pub fn new(motion: &[f64], fps: f64, bpm: f64, first_beat: f64) -> Self {
        let mut bins = [0.0; PHASE_BINS];
        let period = 60.0 / bpm;
        for n in 1..motion.len() {
            let rise = (motion[n] - motion[n - 1]).max(0.0);
            if rise <= 0.0 {
                continue;
            }
            let phase = ((n as f64 / fps - first_beat) / period).rem_euclid(1.0);
            let bin = (phase * PHASE_BINS as f64).round() as usize % PHASE_BINS;
            bins[bin] += rise;
        }
        let total: f64 = bins.iter().sum();
        if total > 0.0 {
            for b in &mut bins {
                *b /= total;
            }
        }
        Self { bins }
    }

    /// Case dominante (0 = sur le temps).
    pub fn dominant(&self) -> usize {
        (0..PHASE_BINS)
            .max_by(|&a, &b| self.bins[a].total_cmp(&self.bins[b]))
            .unwrap_or(0)
    }

    /// Histogramme texte, une ligne par case.
    pub fn chart(&self, width: usize) -> String {
        let max = self.bins.iter().copied().fold(0.0, f64::max).max(1e-12);
        self.bins
            .iter()
            .enumerate()
            .map(|(i, &b)| {
                let bar = "█".repeat((b / max * width as f64).round() as usize);
                format!(
                    "phase {:.3} │{bar:<width$}│ {:5.1} %\n",
                    i as f64 / PHASE_BINS as f64,
                    b * 100.0
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_energy_is_mean_abs_difference() {
        let frames = vec![vec![0, 0, 0, 0], vec![10, 0, 0, 10], vec![10, 0, 0, 10]];
        assert_eq!(motion_energy(&frames), vec![0.0, 5.0, 0.0]);
    }

    /// Mouvement qui démarre sur chaque temps (outExpo) : pic en phase 0. Décalé d'un huitième
    /// de temps : pic dans la case 1.
    #[test]
    fn histogram_peaks_on_the_beat() {
        let (fps, bpm) = (60.0, 120.0);
        let motion = |delay: f64| -> Vec<f64> {
            (0..600)
                .map(|n| {
                    let t = n as f64 / fps;
                    let u = ((t - delay) / 0.5).rem_euclid(1.0);
                    // Vitesse d'un outExpo : maximale au départ.
                    (-10.0 * u).exp2() * 100.0
                })
                .collect()
        };
        let r = SyncReport::new(&motion(0.0), fps, bpm, 0.0);
        assert_eq!(r.dominant(), 0);
        assert!(r.bins[0] > 0.9);
        assert!((r.bins.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert_eq!(
            SyncReport::new(&motion(0.0625), fps, bpm, 0.0).dominant(),
            1
        );
        assert!(r.chart(20).lines().count() == PHASE_BINS);
        assert_eq!(
            SyncReport::new(&[1.0; 10], fps, bpm, 0.0).bins,
            [0.0; PHASE_BINS]
        );
    }
}
