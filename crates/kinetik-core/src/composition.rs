//! Compositions (`docs/after-effects/01-concepts-fondamentaux.md` §1, `docs/engine/format-projet.md`).

use crate::{Color, FrameRate, Layer, LayerId, Tempo, resolve_time};
use serde::{Deserialize, Serialize};

/// Réglages de motion blur de la comp (`06-motion-blur-rendu.md` §1 ; défauts AE : 180°,
/// −90°, 16 échantillons). Sous-image k sur N : `t + phase/360/fps + (k + ½)/N · angle/360/fps`,
/// pour les calques dont le switch motion blur est actif.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MotionBlur {
    #[serde(default)]
    pub enabled: bool,
    pub shutter_angle: f64,
    pub shutter_phase: f64,
    /// Nombre d'échantillons (maximum si `adaptive`).
    pub samples: u32,
    /// Nombre d'échantillons selon la vitesse des calques (1 s'ils sont immobiles).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub adaptive: bool,
}

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}

impl Default for MotionBlur {
    fn default() -> Self {
        Self {
            enabled: false,
            shutter_angle: 180.0,
            shutter_phase: -90.0,
            samples: 16,
            adaptive: true,
        }
    }
}

impl MotionBlur {
    /// Décalages (s) des `n` sous-images autour de l'instant d'une image.
    pub fn offsets(&self, fps: f64, n: u32) -> Vec<f64> {
        let n = n.max(1);
        let frame = 1.0 / fps.max(1e-9);
        let start = self.shutter_phase / 360.0 * frame;
        let window = self.shutter_angle / 360.0 * frame;
        (0..n)
            .map(|k| start + (f64::from(k) + 0.5) / f64::from(n) * window)
            .collect()
    }
}

/// Piste audio de la comp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompAudio {
    /// Identifiant d'asset du projet.
    pub asset: String,
    /// Position dans le fichier (s) qui correspond au temps 0 de la comp.
    #[serde(default)]
    pub start_in_file: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_in: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_out: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Marqueur de comp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_beats: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl Marker {
    /// Temps de comp (s).
    pub fn time(&self, tempo: Option<&Tempo>) -> f64 {
        resolve_time(self.t, self.t_beats, tempo, true).unwrap_or(0.0)
    }
}

fn is_default_mb(m: &MotionBlur) -> bool {
    *m == MotionBlur::default()
}

/// Une composition : une timeline de calques. `layers[0]` est dessiné **au-dessus**.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Composition {
    pub name: String,
    /// Taille en pixels `(largeur, hauteur)`.
    pub size: (u32, u32),
    pub fps: FrameRate,
    /// Durée (s).
    pub duration: f64,
    pub bg: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo: Option<Tempo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<CompAudio>,
    #[serde(default, skip_serializing_if = "is_default_mb")]
    pub motion_blur: MotionBlur,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    /// Pistes de frappes de la musique (`docs/engine/frappes-et-pistes.md` §3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<HitTrack>,
}

/// Type de frappe détectée dans la musique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HitKind {
    Kick,
    Snare,
    Hat,
    Bass,
    Voice,
}

impl HitKind {
    pub const ALL: [HitKind; 5] = [
        HitKind::Kick,
        HitKind::Snare,
        HitKind::Hat,
        HitKind::Bass,
        HitKind::Voice,
    ];

    /// Nom affiché.
    pub fn label(self) -> &'static str {
        match self {
            HitKind::Kick => "Grosse caisse",
            HitKind::Snare => "Caisse claire",
            HitKind::Hat => "Charleston",
            HitKind::Bass => "Basse",
            HitKind::Voice => "Voix",
        }
    }

    /// Nom dans les expressions (`onKick()`, `hits.kick`…).
    pub fn key(self) -> &'static str {
        match self {
            HitKind::Kick => "kick",
            HitKind::Snare => "snare",
            HitKind::Hat => "hat",
            HitKind::Bass => "bass",
            HitKind::Voice => "voice",
        }
    }
}

/// Piste de marqueurs de frappes d'un type : instants en temps de comp (s), croissants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HitTrack {
    pub kind: HitKind,
    #[serde(default)]
    pub times: Vec<f64>,
}

impl Composition {
    /// Instants des frappes de type `kind` (vide sans détection).
    pub fn hit_times(&self, kind: HitKind) -> &[f64] {
        self.hits
            .iter()
            .find(|h| h.kind == kind)
            .map_or(&[], |h| h.times.as_slice())
    }
}

impl Composition {
    pub fn new(name: impl Into<String>, size: (u32, u32), fps: FrameRate, duration: f64) -> Self {
        Self {
            name: name.into(),
            size,
            fps,
            duration,
            bg: Color::BLACK,
            tempo: None,
            audio: None,
            motion_blur: MotionBlur::default(),
            layers: Vec::new(),
            markers: Vec::new(),
            hits: Vec::new(),
        }
    }

    /// Nombre d'images de la comp.
    pub fn frame_count(&self) -> i64 {
        self.fps.time_to_frame(self.duration).max(0)
    }

    /// Indice du calque d'identifiant `id`.
    pub fn layer_index(&self, id: LayerId) -> Option<usize> {
        self.layers.iter().position(|l| l.id == Some(id))
    }

    /// Calque d'identifiant `id`.
    pub fn layer(&self, id: LayerId) -> Option<&Layer> {
        self.layer_index(id).map(|i| &self.layers[i])
    }

    /// Prochain identifiant libre.
    pub fn next_layer_id(&self) -> LayerId {
        LayerId(
            self.layers
                .iter()
                .filter_map(|l| l.id)
                .map(|id| id.0 + 1)
                .max()
                .unwrap_or(1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutter_offsets_follow_ae() {
        // 180°, −90° à 30 i/s : fenêtre [−1/120, +1/120] centrée sur l'image.
        let o = MotionBlur::default().offsets(30.0, 2);
        assert!((o[0] + 1.0 / 240.0).abs() < 1e-12 && (o[1] - 1.0 / 240.0).abs() < 1e-12);
        // Référence : 4 sous-images, 270° centrés (phase −135°).
        let mb = MotionBlur {
            enabled: true,
            shutter_angle: 270.0,
            shutter_phase: -135.0,
            samples: 4,
            adaptive: false,
        };
        let r: Vec<f64> = (0..4)
            .map(|k| ((k as f64 + 0.5) / 4.0 - 0.5) * (0.75 / 30.0))
            .collect();
        for (a, b) in mb.offsets(30.0, 4).iter().zip(&r) {
            assert!((a - b).abs() < 1e-12);
        }
    }
    use crate::LayerKind;

    #[test]
    fn layers_by_id() {
        let mut c = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 10.0);
        assert_eq!(c.next_layer_id(), LayerId(1));
        c.layers.push(Layer::new("a", LayerKind::Null).with_id(4));
        c.layers.push(Layer::new("b", LayerKind::Null));
        c.layers.push(Layer::new("c", LayerKind::Null).with_id(2));
        assert_eq!(c.layer_index(LayerId(2)), Some(2));
        assert_eq!(c.layer(LayerId(4)).map(|l| l.name.as_str()), Some("a"));
        assert!(c.layer(LayerId(9)).is_none());
        assert_eq!(c.next_layer_id(), LayerId(5));
    }

    #[test]
    fn frame_count_and_markers() {
        let c = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 20.513);
        assert_eq!(c.frame_count(), 615);
        let tempo = Tempo::new(117.0, 1.0, 4);
        let m = Marker {
            t: None,
            t_beats: Some(4.0),
            label: "drop".into(),
        };
        assert!((m.time(Some(&tempo)) - (1.0 + 4.0 * 60.0 / 117.0)).abs() < 1e-12);
        assert_eq!(MotionBlur::default().shutter_angle, 180.0);
    }
}
