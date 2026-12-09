//! Forme d'onde multirésolution : min/max par paquet d'échantillons, chaque niveau regroupant
//! deux paquets du précédent. L'affichage choisit le niveau le plus fin qui donne au moins un
//! paquet par colonne.

/// Échantillons par paquet au niveau 0.
pub const BASE_BUCKET: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Waveform {
    pub sample_rate: u32,
    /// `levels[k]` : (min, max) par paquet de `BASE_BUCKET · 2^k` échantillons.
    pub levels: Vec<Vec<(f32, f32)>>,
}

impl Waveform {
    pub fn new(samples: &[f32], sample_rate: u32) -> Self {
        let base: Vec<(f32, f32)> = samples
            .chunks(BASE_BUCKET)
            .map(|c| {
                c.iter()
                    .fold((f32::MAX, f32::MIN), |(lo, hi), &s| (lo.min(s), hi.max(s)))
            })
            .collect();
        let mut levels = vec![base];
        while levels.last().is_some_and(|l| l.len() > 1) {
            let next = levels.last().map_or_else(Vec::new, |l| {
                l.chunks(2)
                    .map(|p| {
                        p.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &(a, b)| {
                            (lo.min(a), hi.max(b))
                        })
                    })
                    .collect()
            });
            levels.push(next);
        }
        Self {
            sample_rate,
            levels,
        }
    }

    /// `columns` paires (min, max) couvrant `[t0, t1]` secondes (zéro hors du signal).
    pub fn peaks(&self, t0: f64, t1: f64, columns: usize) -> Vec<(f32, f32)> {
        if columns == 0 || t1 <= t0 || self.sample_rate == 0 {
            return vec![(0.0, 0.0); columns];
        }
        let rate = f64::from(self.sample_rate);
        let per_col = (t1 - t0) * rate / columns as f64;
        // Niveau le plus grossier dont le paquet reste ≤ une colonne.
        let mut level = 0;
        while level + 1 < self.levels.len() && (BASE_BUCKET << (level + 1)) as f64 <= per_col {
            level += 1;
        }
        let bucket = (BASE_BUCKET << level) as f64;
        let data = &self.levels[level];
        (0..columns)
            .map(|c| {
                let a = ((t0 * rate + c as f64 * per_col) / bucket).floor();
                let b = ((t0 * rate + (c + 1) as f64 * per_col) / bucket)
                    .ceil()
                    .max(a + 1.0);
                let (a, b) = (a.max(0.0) as usize, (b.max(0.0) as usize).min(data.len()));
                if a >= b {
                    return (0.0, 0.0);
                }
                data[a..b]
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(lo, hi), &(x, y)| {
                        (lo.min(x), hi.max(y))
                    })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_and_peaks() {
        let rate = 1000;
        // 1 s de silence puis 1 s de créneau ±0,5.
        let s: Vec<f32> = (0..2000)
            .map(|i| {
                if i < 1000 {
                    0.0
                } else if i % 2 == 0 {
                    0.5
                } else {
                    -0.5
                }
            })
            .collect();
        let w = Waveform::new(&s, rate);
        assert_eq!(w.levels[0].len(), 2000_usize.div_ceil(BASE_BUCKET));
        assert_eq!(w.levels.last().map(Vec::len), Some(1));
        assert_eq!(w.levels.last().unwrap()[0], (-0.5, 0.5));
        let p = w.peaks(0.0, 2.0, 4);
        assert_eq!(p[0], (0.0, 0.0));
        assert_eq!(p[3], (-0.5, 0.5));
        // Au-delà du signal : zéro.
        assert_eq!(w.peaks(5.0, 6.0, 2), vec![(0.0, 0.0); 2]);
        assert_eq!(w.peaks(0.0, 1.0, 0), vec![]);
    }
}
