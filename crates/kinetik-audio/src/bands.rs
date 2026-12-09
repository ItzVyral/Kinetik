//! Enveloppes RMS par bande et flux d'attaque (`docs/engine/audio-sync.md` §2, étapes 1–2).
//!
//! Fenêtre de 10 ms avancée de 5 ms : la valeur `n` d'une enveloppe est centrée sur `n · HOP`,
//! la valeur `n` d'un flux sur `(n + ½) · HOP` : avec la compression log, une attaque franche
//! se voit dès que le **bord avant** de la fenêtre l'atteint, soit entre les bords avant des
//! fenêtres `n − 1` et `n` (`n · HOP + WINDOW/2 − HOP/2`). Le centre des fenêtres biaiserait la
//! phase de ~5 ms vers l'avant.

/// Pas d'analyse (s).
pub const HOP: f64 = 0.005;
/// Fenêtre RMS (s).
pub const WINDOW: f64 = 0.010;

/// Filtre biquad (formules RBJ « Audio EQ Cookbook »), forme directe II transposée.
#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn from_coeffs(b: [f64; 3], a: [f64; 3]) -> Self {
        Self {
            b0: b[0] / a[0],
            b1: b[1] / a[0],
            b2: b[2] / a[0],
            a1: a[1] / a[0],
            a2: a[2] / a[0],
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Passe-bas de Butterworth (Q = 1/√2).
    pub fn lowpass(rate: f64, freq: f64) -> Self {
        let w = std::f64::consts::TAU * freq / rate;
        let alpha = w.sin() / std::f64::consts::SQRT_2;
        let c = w.cos();
        Self::from_coeffs(
            [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0],
            [1.0 + alpha, -2.0 * c, 1.0 - alpha],
        )
    }

    /// Passe-haut de Butterworth (Q = 1/√2).
    pub fn highpass(rate: f64, freq: f64) -> Self {
        let w = std::f64::consts::TAU * freq / rate;
        let alpha = w.sin() / std::f64::consts::SQRT_2;
        let c = w.cos();
        Self::from_coeffs(
            [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0],
            [1.0 + alpha, -2.0 * c, 1.0 - alpha],
        )
    }

    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Filtre une suite de biquads en cascade.
fn filter(samples: &[f32], chain: &mut [Biquad]) -> Vec<f32> {
    samples
        .iter()
        .map(|&s| chain.iter_mut().fold(f64::from(s), |x, f| f.process(x)) as f32)
        .collect()
}

/// RMS sur des fenêtres de `WINDOW` centrées tous les `HOP`.
pub fn rms_envelope(samples: &[f32], rate: u32) -> Vec<f32> {
    let rate = f64::from(rate);
    let mut prefix = Vec::with_capacity(samples.len() + 1);
    prefix.push(0.0f64);
    let mut acc = 0.0;
    for &s in samples {
        acc += f64::from(s) * f64::from(s);
        prefix.push(acc);
    }
    let half = (WINDOW * rate / 2.0).round() as i64;
    let n = (samples.len() as f64 / rate / HOP).ceil() as usize;
    (0..n)
        .map(|k| {
            let c = (k as f64 * HOP * rate).round() as i64;
            let a = (c - half).clamp(0, samples.len() as i64) as usize;
            let b = (c + half).clamp(0, samples.len() as i64) as usize;
            if b <= a {
                0.0
            } else {
                ((prefix[b] - prefix[a]) / (2 * half) as f64).sqrt() as f32
            }
        })
        .collect()
}

/// Flux d'attaque : montée positive de l'énergie compressée (log), `max(0, e[n] − e[n−1])`.
pub fn onset_flux(envelope: &[f32]) -> Vec<f32> {
    let log: Vec<f32> = envelope.iter().map(|&e| (1.0 + 100.0 * e).ln()).collect();
    let mut flux = vec![0.0; log.len()];
    for n in 1..log.len() {
        flux[n] = (log[n] - log[n - 1]).max(0.0);
    }
    flux
}

/// Analyse par bande d'un signal mono.
#[derive(Debug, Clone, Default)]
pub struct BandAnalysis {
    /// Enveloppes RMS : basses (< 120 Hz, grosse caisse), médiums (1,5–5 kHz, caisse claire,
    /// charleston), large bande.
    pub low: Vec<f32>,
    pub mid: Vec<f32>,
    pub wide: Vec<f32>,
    /// Flux d'attaque par bande.
    pub low_flux: Vec<f32>,
    pub mid_flux: Vec<f32>,
    pub wide_flux: Vec<f32>,
    /// Flux combiné (bandes normalisées par leur moyenne) : sert au tempo et à la phase.
    pub flux: Vec<f32>,
}

impl BandAnalysis {
    pub fn new(mono: &[f32], rate: u32) -> Self {
        let r = f64::from(rate);
        let low_sig = filter(
            mono,
            &mut [Biquad::lowpass(r, 120.0), Biquad::lowpass(r, 120.0)],
        );
        let mid_sig = filter(
            mono,
            &mut [
                Biquad::highpass(r, 1500.0),
                Biquad::highpass(r, 1500.0),
                Biquad::lowpass(r, 5000.0),
                Biquad::lowpass(r, 5000.0),
            ],
        );
        let low = rms_envelope(&low_sig, rate);
        let mid = rms_envelope(&mid_sig, rate);
        let wide = rms_envelope(mono, rate);
        let (low_flux, mid_flux, wide_flux) =
            (onset_flux(&low), onset_flux(&mid), onset_flux(&wide));
        let norm = |f: &[f32]| {
            let m = f.iter().map(|&x| f64::from(x)).sum::<f64>() / f.len().max(1) as f64;
            if m > 0.0 { (1.0 / m) as f32 } else { 0.0 }
        };
        let (kl, km, kw) = (norm(&low_flux), norm(&mid_flux), norm(&wide_flux));
        let flux = (0..wide_flux.len())
            .map(|i| kl * low_flux[i] + km * mid_flux[i] + 0.5 * kw * wide_flux[i])
            .collect();
        Self {
            low,
            mid,
            wide,
            low_flux,
            mid_flux,
            wide_flux,
            flux,
        }
    }
}

/// Valeur d'un flux au temps `t` (s), interpolée linéairement (0 hors du signal).
pub fn flux_at(flux: &[f32], t: f64) -> f64 {
    let x = t / HOP - 0.5;
    if x < 0.0 {
        return 0.0;
    }
    let i = x.floor() as usize;
    let f = x - i as f64;
    let a = flux.get(i).copied().map_or(0.0, f64::from);
    let b = flux.get(i + 1).copied().map_or(0.0, f64::from);
    a + (b - a) * f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biquad_responses() {
        let rate = 44_100.0;
        // Gain en régime établi d'une sinusoïde.
        let gain = |mut f: Biquad, freq: f64| {
            let mut peak: f64 = 0.0;
            for n in 0..44_100 {
                let y = f.process((std::f64::consts::TAU * freq * f64::from(n) / rate).sin());
                if n > 22_050 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        assert!(
            (gain(Biquad::lowpass(rate, 120.0), 120.0) - std::f64::consts::FRAC_1_SQRT_2).abs()
                < 0.01
        );
        assert!(gain(Biquad::lowpass(rate, 120.0), 30.0) > 0.99);
        assert!(gain(Biquad::lowpass(rate, 120.0), 2000.0) < 0.01);
        assert!(gain(Biquad::highpass(rate, 1500.0), 6000.0) > 0.99);
        assert!(gain(Biquad::highpass(rate, 1500.0), 100.0) < 0.01);
    }

    #[test]
    fn envelope_and_flux_are_centred() {
        let rate = 44_100;
        // Silence puis sinusoïde 1 kHz d'amplitude 1 à partir de 0,5 s.
        let s: Vec<f32> = (0..rate)
            .map(|i| {
                if i < rate / 2 {
                    0.0
                } else {
                    (std::f64::consts::TAU * 1000.0 * f64::from(i) / f64::from(rate)).sin() as f32
                }
            })
            .collect();
        let env = rms_envelope(&s, rate);
        assert_eq!(env.len(), 200);
        assert!(env[90] == 0.0 && (env[150] - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
        let flux = onset_flux(&env);
        // Le pic du flux tombe sur l'attaque (0,5 s) au demi-pas près (quantification de 5 ms).
        let peak = (0..flux.len())
            .max_by(|&a, &b| flux[a].total_cmp(&flux[b]))
            .unwrap_or(0);
        assert!(
            ((peak as f64 + 0.5) * HOP - 0.5).abs() <= 0.6 * HOP,
            "pic à {}",
            peak
        );
        assert!(
            flux_at(&flux, 0.5) > 0.0 && flux_at(&flux, 0.2) == 0.0 && flux_at(&flux, -1.0) == 0.0
        );
    }

    #[test]
    fn bands_separate_kick_and_hat() {
        let rate = 44_100u32;
        let r = f64::from(rate);
        // Grave 60 Hz pendant la première moitié, aigu 3 kHz pendant la seconde.
        let s: Vec<f32> = (0..rate)
            .map(|i| {
                let t = f64::from(i) / r;
                let f = if t < 0.5 { 60.0 } else { 3000.0 };
                (0.5 * (std::f64::consts::TAU * f * t).sin()) as f32
            })
            .collect();
        let b = BandAnalysis::new(&s, rate);
        assert!(b.low[50] > 10.0 * b.mid[50]);
        assert!(b.mid[150] > 10.0 * b.low[150]);
        assert_eq!(b.flux.len(), b.wide.len());
    }
}
