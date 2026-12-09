//! Compositions (`docs/after-effects/01-concepts-fondamentaux.md` §1, `docs/engine/format-projet.md`).

use crate::{Color, FrameRate, Layer, LayerId, Tempo, resolve_time};
use serde::{Deserialize, Serialize};

/// Réglages de motion blur de la comp (défauts AE : 180°, −90°, 16 échantillons).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MotionBlur {
    #[serde(default)]
    pub enabled: bool,
    pub shutter_angle: f64,
    pub shutter_phase: f64,
    pub samples: u32,
}

impl Default for MotionBlur {
    fn default() -> Self {
        Self {
            enabled: false,
            shutter_angle: 180.0,
            shutter_phase: -90.0,
            samples: 16,
        }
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
