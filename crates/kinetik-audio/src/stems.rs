//! Séparation des pistes sans modèle (`docs/engine/frappes-et-pistes.md` §1) :
//! batterie, basse, voix et reste, par masques sur le spectrogramme (STFT 2048 / 512, Hann).
//!
//! - **Batterie** : composante percussive de la séparation harmonique/percussive par filtres
//!   médians (Fitzgerald, « Harmonic/Percussive Separation using Median Filtering », 2010) :
//!   une frappe est une ligne verticale du spectrogramme (large bande, brève), une note une
//!   ligne horizontale (étroite, tenue). Médiane sur 17 trames (temps) et 17 canaux
//!   (fréquence), masques de Wiener (puissance 2).
//! - **Basse** : composante harmonique sous 250 Hz.
//! - **Voix** : composante harmonique au-dessus, dans la bande vocale (150 Hz – 7 kHz),
//!   **au centre** de l'image stéréo (Avendano : similarité `2|L·R̄| / (|L|² + |R|²)`, élevée à
//!   la puissance 4) ; la voix principale est presque toujours au centre.
//! - **Reste** : le complément. Les quatre masques font 1 : la somme des pistes redonne le
//!   morceau (à l'arrondi près).

use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;
use std::path::Path;

/// Taille et pas de la STFT (échantillons).
pub const FRAME: usize = 2048;
pub const HOP: usize = 512;
/// Longueur des filtres médians (trames, canaux).
const MEDIAN: usize = 17;

/// Pistes séparées, mêmes canaux et même fréquence que la source.
#[derive(Debug, Clone)]
pub struct Stems {
    pub sample_rate: u32,
    pub drums: Vec<Vec<f32>>,
    pub bass: Vec<Vec<f32>>,
    pub vocals: Vec<Vec<f32>>,
    pub other: Vec<Vec<f32>>,
}

impl Stems {
    /// (nom de fichier, piste).
    pub fn named(&self) -> [(&'static str, &Vec<Vec<f32>>); 4] {
        [
            ("batterie", &self.drums),
            ("basse", &self.bass),
            ("voix", &self.vocals),
            ("autre", &self.other),
        ]
    }
}

fn hann() -> Vec<f32> {
    (0..FRAME)
        .map(|n| {
            let x = std::f32::consts::TAU * n as f32 / FRAME as f32;
            0.5 - 0.5 * x.cos()
        })
        .collect()
}

/// STFT d'un canal (bords complétés de zéros sur une trame) : trames × (FRAME/2 + 1) canaux.
fn stft(x: &[f32], win: &[f32], planner: &mut FftPlanner<f32>) -> Vec<Vec<Complex32>> {
    let fft = planner.plan_fft_forward(FRAME);
    let padded = x.len() + 2 * FRAME;
    let frames = padded.saturating_sub(FRAME) / HOP + 1;
    let bins = FRAME / 2 + 1;
    let mut out = Vec::with_capacity(frames);
    let mut buf = vec![Complex32::new(0.0, 0.0); FRAME];
    for k in 0..frames {
        for (n, b) in buf.iter_mut().enumerate() {
            let i = (k * HOP + n) as isize - FRAME as isize;
            let v = if i >= 0 {
                x.get(i as usize).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            *b = Complex32::new(v * win[n], 0.0);
        }
        fft.process(&mut buf);
        out.push(buf[..bins].to_vec());
    }
    out
}

/// Synthèse par addition-recouvrement pondérée (fenêtre de Hann, normalisée par la somme des
/// carrés des fenêtres) : inverse exacte de [`stft`] sans masque.
fn istft(
    spec: &[Vec<Complex32>],
    len: usize,
    win: &[f32],
    planner: &mut FftPlanner<f32>,
) -> Vec<f32> {
    let ifft = planner.plan_fft_inverse(FRAME);
    let padded = len + 2 * FRAME;
    let mut acc = vec![0.0f32; padded + FRAME];
    let mut norm = vec![0.0f32; padded + FRAME];
    let mut buf = vec![Complex32::new(0.0, 0.0); FRAME];
    for (k, frame) in spec.iter().enumerate() {
        for (n, b) in buf.iter_mut().enumerate() {
            *b = if n < frame.len() {
                frame[n]
            } else {
                frame[FRAME - n].conj()
            };
        }
        ifft.process(&mut buf);
        for n in 0..FRAME {
            let at = k * HOP + n;
            acc[at] += buf[n].re / FRAME as f32 * win[n];
            norm[at] += win[n] * win[n];
        }
    }
    (0..len)
        .map(|i| {
            let at = i + FRAME;
            if norm[at] > 1e-6 {
                acc[at] / norm[at]
            } else {
                0.0
            }
        })
        .collect()
}

/// Médiane de `v` (modifié).
fn median(v: &mut [f32]) -> f32 {
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, f32::total_cmp).1
}

/// Fonctions de `f(i, sortie)` réparties sur les cœurs, `n` éléments.
fn par_fill(n: usize, out: &mut [f32], stride: usize, f: impl Fn(usize, &mut [f32]) + Sync) {
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(1, 8);
    let per = n.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (c, chunk) in out.chunks_mut(per * stride).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (r, row) in chunk.chunks_mut(stride).enumerate() {
                    f(c * per + r, row);
                }
            });
        }
    });
}

/// Sépare `channels` (1 ou 2 canaux) échantillonnés à `rate` Hz.
pub fn separate(channels: &[Vec<f32>], rate: u32) -> Stems {
    let len = channels.first().map_or(0, Vec::len);
    let win = hann();
    let mut planner = FftPlanner::new();
    let specs: Vec<Vec<Vec<Complex32>>> = channels
        .iter()
        .take(2)
        .map(|c| stft(c, &win, &mut planner))
        .collect();
    let empty = || vec![vec![0.0; len]; channels.len().max(1)];
    let Some(first) = specs.first() else {
        return Stems {
            sample_rate: rate,
            drums: empty(),
            bass: empty(),
            vocals: empty(),
            other: empty(),
        };
    };
    let frames = first.len();
    let bins = FRAME / 2 + 1;
    // Amplitude du canal central (moyenne des canaux).
    let mut mag = vec![0.0f32; frames * bins];
    for k in 0..frames {
        for f in 0..bins {
            let mut c = Complex32::new(0.0, 0.0);
            for s in &specs {
                c += s[k][f];
            }
            mag[k * bins + f] = c.norm() / specs.len() as f32;
        }
    }
    // Harmonique : médiane dans le temps ; percussive : médiane en fréquence.
    let half = MEDIAN / 2;
    let mut harm = vec![0.0f32; frames * bins];
    let mut perc = vec![0.0f32; frames * bins];
    par_fill(frames, &mut perc, bins, |k, row| {
        let mut w = [0.0f32; MEDIAN];
        for (f, out) in row.iter_mut().enumerate() {
            for (j, slot) in w.iter_mut().enumerate() {
                let ff = (f + j).saturating_sub(half).min(bins - 1);
                *slot = mag[k * bins + ff];
            }
            *out = median(&mut w);
        }
    });
    // Par canal de fréquence (transposé), puis remis en trames.
    let mut harm_t = vec![0.0f32; bins * frames];
    par_fill(bins, &mut harm_t, frames, |f, col| {
        let mut w = [0.0f32; MEDIAN];
        for (k, out) in col.iter_mut().enumerate() {
            for (j, slot) in w.iter_mut().enumerate() {
                let kk = (k + j).saturating_sub(half).min(frames - 1);
                *slot = mag[kk * bins + f];
            }
            *out = median(&mut w);
        }
    });
    for k in 0..frames {
        for f in 0..bins {
            harm[k * bins + f] = harm_t[f * frames + k];
        }
    }
    // Masques.
    let hz = |f: usize| f as f32 * rate as f32 / FRAME as f32;
    let low = |f: f32| 1.0 / (1.0 + (f / 250.0).powi(8));
    let band = |f: f32| {
        let f = f.max(1.0);
        1.0 / (1.0 + (150.0 / f).powi(4)) / (1.0 + (f / 7000.0).powi(4))
    };
    let mut masks = [
        vec![0.0f32; frames * bins],
        vec![0.0f32; frames * bins],
        vec![0.0f32; frames * bins],
    ];
    for k in 0..frames {
        for f in 0..bins {
            let i = k * bins + f;
            let (h2, p2) = (harm[i] * harm[i], perc[i] * perc[i]);
            let mp = if h2 + p2 > 1e-12 { p2 / (h2 + p2) } else { 0.5 };
            let mh = 1.0 - mp;
            let center = if specs.len() == 2 {
                let (l, r) = (specs[0][k][f], specs[1][k][f]);
                let e = l.norm_sqr() + r.norm_sqr();
                if e > 1e-12 {
                    (2.0 * (l * r.conj()).norm() / e).min(1.0)
                } else {
                    0.0
                }
            } else {
                1.0
            };
            let fr = hz(f);
            let lo = low(fr);
            masks[0][i] = mp;
            masks[1][i] = mh * lo;
            masks[2][i] = mh * (1.0 - lo) * center.powi(4) * band(fr);
        }
    }
    let mut stems: [Vec<Vec<f32>>; 4] = Default::default();
    for spec in &specs {
        let mut acc: Vec<Vec<f32>> = Vec::new();
        for m in &masks {
            let masked: Vec<Vec<Complex32>> = spec
                .iter()
                .enumerate()
                .map(|(k, fr)| {
                    fr.iter()
                        .enumerate()
                        .map(|(f, c)| c * m[k * bins + f])
                        .collect()
                })
                .collect();
            acc.push(istft(&masked, len, &win, &mut planner));
        }
        // Reste : le complément exact (le signal reconstruit moins les trois pistes).
        let full = istft(spec, len, &win, &mut planner);
        let other: Vec<f32> = (0..len)
            .map(|n| full[n] - acc[0][n] - acc[1][n] - acc[2][n])
            .collect();
        acc.push(other);
        for (stem, sig) in stems.iter_mut().zip(acc) {
            stem.push(sig);
        }
    }
    let [drums, bass, vocals, other] = stems;
    Stems {
        sample_rate: rate,
        drums,
        bass,
        vocals,
        other,
    }
}

/// Écrit `channels` en WAV 32 bits flottants.
pub fn write_wav(path: &Path, channels: &[Vec<f32>], rate: u32) -> std::io::Result<()> {
    let n = channels.first().map_or(0, Vec::len);
    let ch = channels.len().max(1) as u16;
    let data = (n * ch as usize * 4) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    b.extend_from_slice(&ch.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * u32::from(ch) * 4).to_le_bytes());
    b.extend_from_slice(&(ch * 4).to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for i in 0..n {
        for c in channels {
            b.extend_from_slice(&c.get(i).copied().unwrap_or(0.0).to_le_bytes());
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    fn energy(x: &[f32]) -> f64 {
        x.iter().map(|v| f64::from(*v) * f64::from(*v)).sum()
    }

    /// Part de `part` (signal connu) retrouvée dans `stem` : projection normalisée.
    fn share(stem: &[f32], part: &[f32]) -> f64 {
        let dot: f64 = stem
            .iter()
            .zip(part)
            .map(|(a, b)| f64::from(*a) * f64::from(*b))
            .sum();
        dot / energy(part).max(1e-12)
    }

    #[test]
    fn stems_add_up_to_the_mix() {
        let n = RATE as usize;
        let l: Vec<f32> = (0..n)
            .map(|i| (i as f32 * 0.031).sin() * 0.3 + ((i * 7919) % 101) as f32 / 400.0)
            .collect();
        let r: Vec<f32> = l
            .iter()
            .enumerate()
            .map(|(i, v)| v * 0.7 + (i as f32 * 0.05).cos() * 0.1)
            .collect();
        let s = separate(&[l.clone(), r.clone()], RATE);
        for (c, orig) in [l, r].iter().enumerate() {
            let err = (0..n)
                .map(|i| {
                    (s.drums[c][i] + s.bass[c][i] + s.vocals[c][i] + s.other[c][i] - orig[i]).abs()
                })
                .fold(0.0f32, f32::max);
            assert!(err < 1e-3, "canal {c} : {err}");
        }
    }

    #[test]
    fn instruments_land_in_their_stems() {
        let n = 3 * RATE as usize;
        let t = |i: usize| i as f32 / RATE as f32;
        let tau = std::f32::consts::TAU;
        // Basse 55 Hz tenue, au centre.
        let bass: Vec<f32> = (0..n).map(|i| 0.4 * (tau * 55.0 * t(i)).sin()).collect();
        // Clics toutes les 0,25 s (batterie), au centre.
        let drums: Vec<f32> = (0..n)
            .map(|i| {
                let ph = t(i) % 0.25;
                if ph < 0.004 {
                    0.9 * (1.0 - ph / 0.004) * if i % 2 == 0 { 1.0 } else { -1.0 }
                } else {
                    0.0
                }
            })
            .collect();
        // Voix : 440 Hz avec vibrato, au centre.
        let voice: Vec<f32> = (0..n)
            .map(|i| 0.3 * (tau * 440.0 * t(i) + 2.0 * (tau * 5.0 * t(i)).sin()).sin())
            .collect();
        // Guitare : 1 kHz tenu, tout à gauche.
        let guitar: Vec<f32> = (0..n).map(|i| 0.3 * (tau * 1000.0 * t(i)).sin()).collect();
        let l: Vec<f32> = (0..n)
            .map(|i| bass[i] + drums[i] + voice[i] + guitar[i])
            .collect();
        let r: Vec<f32> = (0..n).map(|i| bass[i] + drums[i] + voice[i]).collect();
        let s = separate(&[l, r], RATE);
        // Canal droit : basse, batterie et voix seulement.
        assert!(
            share(&s.bass[1], &bass) > 0.9,
            "basse {}",
            share(&s.bass[1], &bass)
        );
        assert!(
            share(&s.drums[1], &drums) > 0.6,
            "batterie {}",
            share(&s.drums[1], &drums)
        );
        assert!(
            share(&s.vocals[1], &voice) > 0.7,
            "voix {}",
            share(&s.vocals[1], &voice)
        );
        // La guitare, à gauche seulement, n'est pas prise pour une voix.
        assert!(
            share(&s.other[0], &guitar) > 0.8,
            "guitare {}",
            share(&s.other[0], &guitar)
        );
        assert!(share(&s.vocals[0], &guitar) < 0.1);
    }
}
