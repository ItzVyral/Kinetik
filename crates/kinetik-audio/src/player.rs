//! Lecture (cpal) et horloge audio maîtresse : le temps de lecture est celui de l'échantillon
//! **entendu** (échantillons envoyés à la carte − latence de sortie + temps écoulé depuis le
//! dernier rappel), jamais une horloge murale indépendante (`docs/engine/audio-sync.md`).
//! L'interface cale l'image affichée sur cette horloge.

use crate::decode::AudioClip;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Rééchantillonne `clip` à `rate` Hz (sinc fenêtré de Blackman, 32 lobes, passe-bas à la plus
/// petite des deux fréquences de Nyquist). Calcul hors ligne, une fois au chargement.
pub fn resample(clip: &AudioClip, rate: u32) -> AudioClip {
    if clip.sample_rate == rate || clip.sample_rate == 0 || rate == 0 {
        return AudioClip {
            sample_rate: if rate == 0 { clip.sample_rate } else { rate },
            channels: clip.channels.clone(),
        };
    }
    const HALF: i64 = 16;
    let ratio = f64::from(rate) / f64::from(clip.sample_rate);
    let cutoff = ratio.min(1.0);
    let out_len = (clip.frames() as f64 * ratio).round() as usize;
    let kernel = |x: f64| {
        // x en échantillons d'entrée, fenêtre sur ±HALF / cutoff.
        let w = HALF as f64 / cutoff;
        if x.abs() >= w {
            return 0.0;
        }
        let sinc = if x == 0.0 {
            1.0
        } else {
            let a = std::f64::consts::PI * x * cutoff;
            a.sin() / a
        };
        let p = (x / w + 1.0) / 2.0;
        let blackman = 0.42 - 0.5 * (std::f64::consts::TAU * p).cos()
            + 0.08 * (2.0 * std::f64::consts::TAU * p).cos();
        cutoff * sinc * blackman
    };
    let reach = (HALF as f64 / cutoff).ceil() as i64;
    let channels = clip
        .channels
        .iter()
        .map(|src| {
            (0..out_len)
                .map(|j| {
                    let x = j as f64 / ratio;
                    let c = x.floor() as i64;
                    let mut acc = 0.0;
                    for i in (c - reach + 1)..=(c + reach) {
                        if i < 0 || i as usize >= src.len() {
                            continue;
                        }
                        acc += f64::from(src[i as usize]) * kernel(x - i as f64);
                    }
                    acc as f32
                })
                .collect()
        })
        .collect();
    AudioClip {
        sample_rate: rate,
        channels,
    }
}

/// Horloge audio : point d'ancrage posé à chaque rappel de la carte son.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockAnchor {
    /// Première image écrite par ce rappel.
    pub frame: u64,
    /// Instant du rappel.
    pub at: Instant,
    /// Délai entre le rappel et la sortie effective du son.
    pub latency: Duration,
}

/// Temps entendu (s) à `now`, d'après le dernier ancrage. Borné à la fin des données écrites
/// (une carte en retard ne fait pas reculer ni dépasser l'horloge).
pub fn clock_time(anchor: &ClockAnchor, rate: u32, written_until: u64, now: Instant) -> f64 {
    let rate = f64::from(rate.max(1));
    let since = now.saturating_duration_since(anchor.at).as_secs_f64();
    let t = anchor.frame as f64 / rate + since - anchor.latency.as_secs_f64();
    t.clamp(0.0, written_until as f64 / rate)
}

/// Remplit un tampon de sortie entrelacé depuis `src` à partir de l'image `frame` ; renvoie le
/// nombre d'images consommées. Mono → tous les canaux ; stéréo → canaux 0 et 1, les autres à 0.
pub fn fill<T: SizedSample + FromSample<f32>>(
    out: &mut [T],
    channels: usize,
    src: &AudioClip,
    frame: u64,
    gain: f32,
) -> u64 {
    let channels = channels.max(1);
    let n = src.frames() as u64;
    let mut used = 0;
    for (k, chunk) in out.chunks_mut(channels).enumerate() {
        // `u64::MAX` (silence, en pause) : pas de débordement.
        let f = frame.saturating_add(k as u64);
        for (c, s) in chunk.iter_mut().enumerate() {
            let v = if f < n {
                let plane = if src.channels.len() == 1 { 0 } else { c };
                src.channels.get(plane).map_or(0.0, |p| p[f as usize]) * gain
            } else {
                0.0
            };
            *s = T::from_sample(v);
        }
        if f < n {
            used += 1;
        }
    }
    used
}

/// État partagé avec le fil audio (atomiques : pas de verrou dans le rappel temps réel).
struct Shared {
    clip: AudioClip,
    playing: AtomicBool,
    /// Gain linéaire (bits d'un f32).
    gain: AtomicU32,
    /// Prochaine image à écrire.
    frame: AtomicU64,
    /// Ancrage du dernier rappel : image, instant (ns depuis `epoch`), latence (ns).
    anchor_frame: AtomicU64,
    anchor_ns: AtomicU64,
    latency_ns: AtomicU64,
    /// Dernier temps renvoyé (bits d'un f64) : l'horloge ne recule jamais entre deux `seek`.
    last_time: AtomicU64,
    epoch: Instant,
}

/// Erreur de sortie audio.
#[derive(Debug)]
pub struct PlayerError(pub String);

impl std::fmt::Display for PlayerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "sortie audio : {}", self.0)
    }
}

impl std::error::Error for PlayerError {}

/// Lecteur audio sur la sortie par défaut.
pub struct AudioPlayer {
    shared: Arc<Shared>,
    _stream: cpal::Stream,
    rate: u32,
}

impl std::fmt::Debug for AudioPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioPlayer")
            .field("rate", &self.rate)
            .field("playing", &self.is_playing())
            .field("time", &self.time())
            .finish()
    }
}

impl AudioPlayer {
    /// Ouvre la sortie par défaut et y prépare `clip` (rééchantillonné à sa fréquence).
    pub fn new(clip: &AudioClip) -> Result<Self, PlayerError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| PlayerError("aucun périphérique de sortie".into()))?;
        let config = device
            .default_output_config()
            .map_err(|e| PlayerError(e.to_string()))?;
        let format = config.sample_format();
        let stream_config: cpal::StreamConfig = config.into();
        let rate = stream_config.sample_rate;
        let shared = Arc::new(Shared {
            clip: resample(clip, rate),
            playing: AtomicBool::new(false),
            gain: AtomicU32::new(1.0f32.to_bits()),
            frame: AtomicU64::new(0),
            anchor_frame: AtomicU64::new(0),
            anchor_ns: AtomicU64::new(0),
            latency_ns: AtomicU64::new(0),
            last_time: AtomicU64::new(0f64.to_bits()),
            epoch: Instant::now(),
        });
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &stream_config, &shared),
            cpal::SampleFormat::I16 => build::<i16>(&device, &stream_config, &shared),
            cpal::SampleFormat::U16 => build::<u16>(&device, &stream_config, &shared),
            cpal::SampleFormat::I32 => build::<i32>(&device, &stream_config, &shared),
            f => Err(PlayerError(format!(
                "format d'échantillon non pris en charge : {f}"
            ))),
        }?;
        stream.play().map_err(|e| PlayerError(e.to_string()))?;
        Ok(Self {
            shared,
            _stream: stream,
            rate,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn play(&self) {
        let s = &self.shared;
        let f = s.frame.load(Ordering::Acquire);
        s.anchor_frame.store(f, Ordering::Release);
        s.anchor_ns
            .store(s.epoch.elapsed().as_nanos() as u64, Ordering::Release);
        s.playing.store(true, Ordering::Release);
    }

    pub fn pause(&self) {
        // On fige la position sur le temps entendu (pas sur ce qui est déjà en tampon).
        let t = self.time();
        self.shared.playing.store(false, Ordering::Release);
        self.seek(t);
    }

    /// Volume linéaire (1 = niveau d'origine).
    pub fn set_volume(&self, gain: f32) {
        self.shared
            .gain
            .store(gain.max(0.0).to_bits(), Ordering::Relaxed);
    }

    /// Durée du clip (s).
    pub fn duration(&self) -> f64 {
        self.shared.clip.duration()
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Acquire)
    }

    /// Place la lecture à `t` secondes du début du clip.
    pub fn seek(&self, t: f64) {
        let s = &self.shared;
        let f = (t.max(0.0) * f64::from(self.rate)).round() as u64;
        s.frame.store(f, Ordering::Release);
        s.anchor_frame.store(f, Ordering::Release);
        s.anchor_ns
            .store(s.epoch.elapsed().as_nanos() as u64, Ordering::Release);
        s.latency_ns.store(0, Ordering::Release);
        s.last_time.store(
            (f as f64 / f64::from(self.rate)).to_bits(),
            Ordering::Release,
        );
    }

    /// Horloge maîtresse : temps (s) actuellement entendu.
    pub fn time(&self) -> f64 {
        let s = &self.shared;
        let frame = s.frame.load(Ordering::Acquire);
        if !self.is_playing() {
            return frame as f64 / f64::from(self.rate);
        }
        let anchor = ClockAnchor {
            frame: s.anchor_frame.load(Ordering::Acquire),
            at: s.epoch + Duration::from_nanos(s.anchor_ns.load(Ordering::Acquire)),
            latency: Duration::from_nanos(s.latency_ns.load(Ordering::Acquire)),
        };
        let t = clock_time(&anchor, self.rate, frame.max(anchor.frame), Instant::now());
        // Au démarrage, la latence n'est connue qu'au premier rappel : on attend plutôt que de
        // reculer.
        let last = f64::from_bits(s.last_time.load(Ordering::Acquire));
        let t = t.max(last);
        s.last_time.store(t.to_bits(), Ordering::Release);
        t
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: &Arc<Shared>,
) -> Result<cpal::Stream, PlayerError> {
    let s = Arc::clone(shared);
    let channels = usize::from(config.channels);
    device
        .build_output_stream(
            *config,
            move |out: &mut [T], info: &cpal::OutputCallbackInfo| {
                let ts = info.timestamp();
                if !s.playing.load(Ordering::Acquire) {
                    fill(out, channels, &s.clip, u64::MAX, 0.0);
                    return;
                }
                let f = s.frame.load(Ordering::Acquire);
                fill(
                    out,
                    channels,
                    &s.clip,
                    f,
                    f32::from_bits(s.gain.load(Ordering::Relaxed)),
                );
                let latency = ts
                    .playback
                    .checked_duration_since(ts.callback)
                    .unwrap_or_default();
                s.latency_ns
                    .store(latency.as_nanos() as u64, Ordering::Release);
                s.anchor_ns
                    .store(s.epoch.elapsed().as_nanos() as u64, Ordering::Release);
                s.anchor_frame.store(f, Ordering::Release);
                s.frame
                    .store(f + (out.len() / channels.max(1)) as u64, Ordering::Release);
            },
            |e| eprintln!("sortie audio : {e}"),
            None,
        )
        .map_err(|e| PlayerError(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, freq: f64, seconds: f64) -> AudioClip {
        let n = (seconds * f64::from(rate)) as usize;
        let s = (0..n)
            .map(|i| (std::f64::consts::TAU * freq * i as f64 / f64::from(rate)).sin() as f32)
            .collect();
        AudioClip {
            sample_rate: rate,
            channels: vec![s],
        }
    }

    #[test]
    fn resampling_keeps_pitch_and_level() {
        for (from, to) in [(44_100, 48_000), (48_000, 44_100)] {
            let out = resample(&sine(from, 1000.0, 0.5), to);
            assert_eq!(out.sample_rate, to);
            assert_eq!(out.frames(), (0.5 * f64::from(to)) as usize);
            // Loin des bords : amplitude 1 et sinusoïde à 1 kHz exacte.
            let r = f64::from(to);
            let mut err: f64 = 0.0;
            let n = out.frames();
            for (i, &v) in out.channels[0].iter().enumerate().take(n - 2000).skip(2000) {
                let want = (std::f64::consts::TAU * 1000.0 * i as f64 / r).sin();
                err = err.max((f64::from(v) - want).abs());
            }
            assert!(err < 2e-3, "{from} → {to} : erreur {err}");
        }
        // Même fréquence : copie.
        let s = sine(44_100, 440.0, 0.01);
        assert_eq!(resample(&s, 44_100), s);
    }

    #[test]
    fn clock_follows_written_frames_minus_latency() {
        let at = Instant::now();
        let a = ClockAnchor {
            frame: 48_000,
            at,
            latency: Duration::from_millis(20),
        };
        let t = clock_time(&a, 48_000, 49_000, at + Duration::from_millis(10));
        assert!((t - (1.0 + 0.010 - 0.020)).abs() < 1e-9);
        // Jamais au-delà de ce qui a été écrit.
        let t = clock_time(&a, 48_000, 49_000, at + Duration::from_secs(5));
        assert!((t - 49_000.0 / 48_000.0).abs() < 1e-9);
        // Jamais négatif.
        let a0 = ClockAnchor {
            frame: 0,
            at,
            latency: Duration::from_millis(50),
        };
        assert_eq!(clock_time(&a0, 48_000, 0, at), 0.0);
    }

    #[test]
    fn fill_maps_channels() {
        let clip = AudioClip {
            sample_rate: 10,
            channels: vec![vec![0.1, 0.2, 0.3], vec![-0.1, -0.2, -0.3]],
        };
        let mut out = vec![9.0f32; 8];
        assert_eq!(fill(&mut out, 2, &clip, 1, 1.0), 2);
        assert_eq!(out, [0.2, -0.2, 0.3, -0.3, 0.0, 0.0, 0.0, 0.0]);
        // Position sentinelle de la pause : silence, sans débordement.
        let mut silent = vec![9.0f32; 4];
        assert_eq!(fill(&mut silent, 2, &clip, u64::MAX, 0.0), 0);
        assert_eq!(silent, [0.0; 4]);
        let mono = AudioClip {
            sample_rate: 10,
            channels: vec![vec![0.5]],
        };
        let mut out = vec![0i16; 3];
        fill(&mut out, 3, &mono, 0, 1.0);
        assert!(out.iter().all(|&v| v > 16_000));
    }
}
