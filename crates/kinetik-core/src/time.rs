//! Temps : secondes `f64` (règle `CLAUDE.md`), cadence rationnelle, tempo musical.
//!
//! Convention : les temps **absolus** (in/out/start d'un calque) sont en temps de comp et la
//! conversion depuis les beats inclut `Tempo::offset`. Les temps **relatifs** (keyframes, en temps
//! local du calque comme dans AE) ne sont que des durées : `beats × 60 / bpm`.

use serde::{Deserialize, Serialize};

/// Cadence d'images rationnelle (`(30, 1)`, `(30000, 1001)`…), sérialisée en tuple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FrameRate(pub u32, pub u32);

impl FrameRate {
    pub const FPS_24: FrameRate = FrameRate(24, 1);
    pub const FPS_30: FrameRate = FrameRate(30, 1);
    pub const FPS_60: FrameRate = FrameRate(60, 1);
    pub const NTSC_30: FrameRate = FrameRate(30_000, 1_001);

    fn num(self) -> f64 {
        f64::from(self.0.max(1))
    }
    fn den(self) -> f64 {
        f64::from(self.1.max(1))
    }

    /// Images par seconde.
    pub fn fps(self) -> f64 {
        self.num() / self.den()
    }

    /// Durée d'une image (s).
    pub fn frame_duration(self) -> f64 {
        self.den() / self.num()
    }

    /// Temps (s) du début de l'image `n`.
    pub fn frame_to_time(self, n: i64) -> f64 {
        n as f64 * self.den() / self.num()
    }

    /// Image contenant l'instant `t` (avec une tolérance contre les erreurs d'arrondi :
    /// `time_to_frame(frame_to_time(n)) == n`).
    pub fn time_to_frame(self, t: f64) -> i64 {
        (t * self.num() / self.den() + 1e-9).floor() as i64
    }
}

impl Default for FrameRate {
    fn default() -> Self {
        Self::FPS_30
    }
}

/// Changement de tempo : `bpm` à partir du beat absolu `beat` (> 0).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TempoChange {
    pub beat: f64,
    pub bpm: f64,
}

/// Changements de tempo d'une carte au plus.
pub const MAX_TEMPO_CHANGES: usize = 16;

/// Changements de tempo, triés par beat (tableau fixe : [`Tempo`] reste `Copy`).
#[derive(Clone, Copy, PartialEq, Default)]
pub struct TempoChanges {
    len: u8,
    items: [TempoChange; MAX_TEMPO_CHANGES],
}

impl TempoChanges {
    /// Changements valides de `v` (beat > 0, BPM > 0), triés, sans doublon de beat, au plus
    /// [`MAX_TEMPO_CHANGES`].
    pub fn from_slice(v: &[TempoChange]) -> Self {
        let mut list: Vec<TempoChange> = v
            .iter()
            .copied()
            .filter(|c| c.beat > 0.0 && c.bpm > 0.0 && c.beat.is_finite() && c.bpm.is_finite())
            .collect();
        list.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        list.dedup_by(|b, a| (b.beat - a.beat).abs() < 1e-9);
        let mut out = Self::default();
        for c in list.into_iter().take(MAX_TEMPO_CHANGES) {
            out.items[out.len as usize] = c;
            out.len += 1;
        }
        out
    }

    pub fn as_slice(&self) -> &[TempoChange] {
        &self.items[..self.len as usize]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl std::fmt::Debug for TempoChanges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.as_slice()).finish()
    }
}

impl Serialize for TempoChanges {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(s)
    }
}

impl<'de> Deserialize<'de> for TempoChanges {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Vec::<TempoChange>::deserialize(d)?;
        Ok(Self::from_slice(&v))
    }
}

/// Tempo musical d'une composition, éventuellement variable (carte de tempo).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tempo {
    /// Battements par minute (avant le premier changement).
    pub bpm: f64,
    /// Temps de comp (s) du beat 0.
    #[serde(default)]
    pub offset: f64,
    /// Beats par mesure.
    #[serde(default = "default_beats_per_bar")]
    pub beats_per_bar: u8,
    /// Carte de tempo : changements de BPM à des beats donnés. Les temps absolus (grille,
    /// in/out, marqueurs, keyframes de calques en beats ramenées au temps de comp) la suivent ;
    /// les durées relatives sans position (`beats_to_duration`) gardent le tempo de base.
    #[serde(default, skip_serializing_if = "TempoChanges::is_empty")]
    pub changes: TempoChanges,
}

fn default_beats_per_bar() -> u8 {
    4
}

impl Default for Tempo {
    /// 120 BPM, 4/4, beat 0 à t = 0 : utilisé si des temps en beats existent sans tempo.
    fn default() -> Self {
        Self {
            bpm: 120.0,
            offset: 0.0,
            beats_per_bar: 4,
            changes: TempoChanges::default(),
        }
    }
}

impl Tempo {
    pub fn new(bpm: f64, offset: f64, beats_per_bar: u8) -> Self {
        Self {
            bpm,
            offset,
            beats_per_bar,
            changes: TempoChanges::default(),
        }
    }

    /// Même tempo avec la carte `changes`.
    pub fn with_changes(mut self, changes: &[TempoChange]) -> Self {
        self.changes = TempoChanges::from_slice(changes);
        self
    }

    /// BPM en vigueur au beat absolu `beats`.
    pub fn bpm_at_beat(&self, beats: f64) -> f64 {
        self.changes
            .as_slice()
            .iter()
            .take_while(|c| c.beat <= beats)
            .last()
            .map_or(self.bpm, |c| c.bpm)
    }

    /// Durée d'un beat (s) à l'instant de comp `secs`.
    pub fn beat_duration_at(&self, secs: f64) -> f64 {
        60.0 / self.bpm_at_beat(self.secs_to_beats(secs)).max(1e-6)
    }

    /// Durée d'un beat (s).
    pub fn beat_duration(&self) -> f64 {
        60.0 / self.bpm.max(1e-6)
    }

    /// Durée d'une mesure (s).
    pub fn bar_duration(&self) -> f64 {
        self.beat_duration() * f64::from(self.beats_per_bar.max(1))
    }

    /// Beat absolu → temps de comp (s), offset inclus, carte de tempo comprise.
    pub fn beats_to_secs(&self, beats: f64) -> f64 {
        let (mut secs, mut beat, mut bpm) = (self.offset, 0.0, self.bpm.max(1e-6));
        for c in self.changes.as_slice() {
            if beats <= c.beat {
                break;
            }
            secs += (c.beat - beat) * 60.0 / bpm;
            beat = c.beat;
            bpm = c.bpm.max(1e-6);
        }
        secs + (beats - beat) * 60.0 / bpm
    }

    /// Temps de comp (s) → beat absolu (inverse de [`Tempo::beats_to_secs`]).
    pub fn secs_to_beats(&self, secs: f64) -> f64 {
        let (mut at, mut beat, mut bpm) = (self.offset, 0.0, self.bpm.max(1e-6));
        for c in self.changes.as_slice() {
            let end = at + (c.beat - beat) * 60.0 / bpm;
            if secs <= end {
                break;
            }
            at = end;
            beat = c.beat;
            bpm = c.bpm.max(1e-6);
        }
        beat + (secs - at) * bpm / 60.0
    }

    /// Durée en beats → durée en secondes (sans offset).
    pub fn beats_to_duration(&self, beats: f64) -> f64 {
        beats * self.beat_duration()
    }

    /// Durée en secondes → durée en beats.
    pub fn duration_to_beats(&self, secs: f64) -> f64 {
        secs / self.beat_duration()
    }

    /// Position musicale d'un beat absolu : `(mesure, beat dans la mesure)`, mesure 0-indexée.
    pub fn bar_and_beat(&self, beats: f64) -> (i64, f64) {
        let per_bar = f64::from(self.beats_per_bar.max(1));
        let bar = (beats / per_bar + 1e-9).floor();
        (bar as i64, (beats - bar * per_bar).max(0.0))
    }

    /// Magnétisme : temps de comp le plus proche sur la grille `1/subdivision` de beat
    /// (`subdivision = 4` → doubles-croches en 4/4, le « magnétisme 1/16 »).
    pub fn snap(&self, secs: f64, subdivision: u32) -> f64 {
        let sub = f64::from(subdivision.max(1));
        self.beats_to_secs((self.secs_to_beats(secs) * sub).round() / sub)
    }
}

/// Résout un temps décrit en secondes et/ou en beats (les beats font foi s'ils existent).
/// `absolute` : appliquer l'offset du tempo (temps de comp) ou non (durée relative).
pub fn resolve_time(
    secs: Option<f64>,
    beats: Option<f64>,
    tempo: Option<&Tempo>,
    absolute: bool,
) -> Option<f64> {
    match beats {
        Some(b) => {
            let tempo = tempo.copied().unwrap_or_default();
            Some(if absolute {
                tempo.beats_to_secs(b)
            } else {
                tempo.beats_to_duration(b)
            })
        }
        None => secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn frame_rate_conversions() {
        let r = FrameRate::FPS_30;
        assert!(close(r.fps(), 30.0));
        assert!(close(r.frame_to_time(45), 1.5));
        assert_eq!(r.time_to_frame(1.5), 45);
        assert_eq!(r.time_to_frame(1.533), 45);
        let ntsc = FrameRate::NTSC_30;
        assert!(close(ntsc.frame_to_time(30), 1.001));
        for n in [0, 1, 29, 30, 1799, 107_892] {
            assert_eq!(ntsc.time_to_frame(ntsc.frame_to_time(n)), n);
        }
        assert!(close(FrameRate(0, 0).fps(), 1.0)); // pas de division par zéro
    }

    #[test]
    fn tempo_reference_117_bpm() {
        // Référence NIGHT DANCER : 117 BPM, 40 beats ≈ 20,513 s (docs/engine/format-projet.md).
        let t = Tempo::new(117.0, 0.0, 4);
        assert!(close(t.beat_duration(), 60.0 / 117.0));
        assert!(close(t.beats_to_secs(40.0), 20.512_820_512_820_513));
        assert!(close(t.bar_duration(), 4.0 * 60.0 / 117.0));
        assert!(close(t.secs_to_beats(t.beats_to_secs(13.25)), 13.25));
    }

    /// Carte de tempo : 120 BPM, puis 60 BPM à partir du beat 8, puis 240 au beat 12.
    #[test]
    fn tempo_map_is_piecewise_and_invertible() {
        let t = Tempo::new(120.0, 1.0, 4).with_changes(&[
            TempoChange {
                beat: 12.0,
                bpm: 240.0,
            },
            TempoChange {
                beat: 8.0,
                bpm: 60.0,
            },
            // Ignorés : beat ≤ 0, BPM nul.
            TempoChange {
                beat: 0.0,
                bpm: 90.0,
            },
            TempoChange {
                beat: 9.0,
                bpm: 0.0,
            },
        ]);
        assert_eq!(t.changes.as_slice().len(), 2);
        // 8 beats à 120 (4 s) + 2 beats à 60 (2 s), décalage 1 s.
        assert!(close(t.beats_to_secs(10.0), 7.0));
        // + 4 beats à 60 (4 s) + 2 beats à 240 (0,5 s).
        assert!(close(t.beats_to_secs(14.0), 9.5));
        assert!(close(t.beats_to_secs(-2.0), 0.0));
        for b in [-3.0, 0.0, 5.5, 8.0, 10.25, 12.0, 30.0] {
            assert!(close(t.secs_to_beats(t.beats_to_secs(b)), b), "{b}");
        }
        assert!(close(t.bpm_at_beat(9.0), 60.0));
        assert!(close(t.beat_duration_at(9.0), 0.25));
        // Magnétisme sur la grille du segment lent.
        assert!(close(t.snap(6.4, 1), 6.0));
        // Sérialisé en liste, relu identique.
        let text = ron::to_string(&t).unwrap();
        assert!(text.contains("changes:[(beat:8.0,bpm:60.0)"), "{text}");
        assert_eq!(ron::from_str::<Tempo>(&text).unwrap(), t);
        // Sans carte : rien d'écrit.
        assert!(
            !ron::to_string(&Tempo::new(120.0, 0.0, 4))
                .unwrap()
                .contains("changes")
        );
    }

    #[test]
    fn tempo_offset_applies_only_to_absolute_times() {
        let t = Tempo::new(120.0, 1.25, 4);
        assert!(close(t.beats_to_secs(2.0), 2.25));
        assert!(close(t.beats_to_duration(2.0), 1.0));
        assert!(close(t.duration_to_beats(1.0), 2.0));
        assert_eq!(resolve_time(None, Some(2.0), Some(&t), true), Some(2.25));
        assert_eq!(resolve_time(None, Some(2.0), Some(&t), false), Some(1.0));
        assert_eq!(
            resolve_time(Some(9.0), Some(2.0), Some(&t), false),
            Some(1.0)
        ); // beats prioritaires
        assert_eq!(resolve_time(Some(9.0), None, Some(&t), true), Some(9.0));
        assert_eq!(resolve_time(None, Some(2.0), None, true), Some(1.0)); // 120 BPM par défaut
        assert_eq!(resolve_time(None, None, None, true), None);
    }

    #[test]
    fn bars_and_beats() {
        let t = Tempo::new(117.0, 0.0, 4);
        assert_eq!(t.bar_and_beat(0.0), (0, 0.0));
        assert_eq!(t.bar_and_beat(9.5), (2, 1.5));
        assert_eq!(t.bar_and_beat(140.0), (35, 0.0)); // 36e mesure (1-indexée) = refrain
        let waltz = Tempo::new(90.0, 0.0, 3);
        assert_eq!(waltz.bar_and_beat(7.0), (2, 1.0));
    }

    #[test]
    fn snapping_to_sixteenths() {
        let t = Tempo::new(120.0, 0.1, 4); // beat = 0,5 s, double-croche = 0,125 s
        assert!(close(t.snap(0.1 + 0.13, 4), 0.1 + 0.125));
        assert!(close(t.snap(0.1 + 0.49, 1), 0.1 + 0.5));
        assert!(close(t.snap(0.05, 4), 0.1)); // avant l'offset
    }
}
