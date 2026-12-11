//! Calques (`docs/after-effects/01-concepts-fondamentaux.md` §1 et §4).

use crate::TextLayer;
use crate::{Color, Effect, Mask, Property, ShapeLayer, Tempo, Transform, resolve_time};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// Identifiant stable d'un calque dans sa composition (cible du parentage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LayerId(pub u32);

/// Modes de fusion d'AE (rendus en phase 2 pour les modes de base, phase 8 pour le reste).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BlendMode {
    #[default]
    Normal,
    Darken,
    Multiply,
    ColorBurn,
    Add,
    Lighten,
    Screen,
    ColorDodge,
    Overlay,
    SoftLight,
    HardLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    LinearBurn,
    /// Somme bornée (identique à Add pour les couleurs, alpha en source-over).
    LinearDodge,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Subtract,
    Divide,
    /// Couleur entière la plus sombre (luminance).
    DarkerColor,
    /// Couleur entière la plus claire (luminance).
    LighterColor,
    /// Pixels tirés au hasard selon l'opacité (déterministe).
    Dissolve,
    /// Le calque découpe tout ce qui est dessous selon son alpha (Stencil Alpha).
    StencilAlpha,
    /// Le calque perce tout ce qui est dessous selon son alpha (Silhouette Alpha).
    SilhouetteAlpha,
    /// Comme Stencil Alpha, avec la luminance du calque.
    StencilLuma,
    /// Comme Silhouette Alpha, avec la luminance du calque.
    SilhouetteLuma,
}

/// Source d'un cache de piste (track matte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MatteMode {
    /// Alpha du cache.
    #[default]
    Alpha,
    AlphaInverted,
    /// Luminance du cache (prémultipliée par son alpha : transparent = noir).
    Luma,
    LumaInverted,
}

/// Cache de piste d'un calque (`01-concepts-fondamentaux.md` §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackMatte {
    #[serde(default, skip_serializing_if = "is_default_matte")]
    pub mode: MatteMode,
    /// Calque du cache ; absent : le calque juste au-dessus, qui n'est alors pas dessiné
    /// lui-même (comportement classique d'AE).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<LayerId>,
}

fn is_default_matte(m: &MatteMode) -> bool {
    *m == MatteMode::Alpha
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}

/// Interrupteurs (switches) d'un calque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switches {
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solo: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shy: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub motion_blur: bool,
    /// Calque 3D (profondeur, orientation, rotations X/Y ; vu par la caméra de la comp).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub three_d: bool,
    /// Fusion d'images d'un métrage ralenti (`06-motion-blur-rendu.md` §5).
    #[serde(default, skip_serializing_if = "is_default")]
    pub frame_blend: FrameBlend,
}

/// Coup de pinceau du Roto Brush (AE : Roto Brush, Alt+W) sur une image d'un métrage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RotoStroke {
    /// Instant du média (s) de l'image peinte.
    pub t: f64,
    /// Premier plan (vert) ou arrière-plan (rouge, Alt dans AE).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub foreground: bool,
    /// Rayon du pinceau (px du média).
    pub radius: f64,
    /// Tracé, en px du média.
    pub points: Vec<(f64, f64)>,
}

/// Fusion d'images (Frame Blending d'AE, `06-motion-blur-rendu.md` §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FrameBlend {
    /// Image source exacte.
    #[default]
    Off,
    /// Fondu des deux images qui encadrent l'instant (Frame Mix).
    Mix,
    /// Interpolation par flux optique (Pixel Motion).
    PixelMotion,
}

impl Default for Switches {
    fn default() -> Self {
        Self {
            visible: true,
            solo: false,
            locked: false,
            shy: false,
            motion_blur: false,
            three_d: false,
            frame_blend: FrameBlend::Off,
        }
    }
}

/// Calque Solid : rectangle de couleur (taille de la comp par défaut).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolidLayer {
    pub color: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<(u32, u32)>,
}

/// Nature d'un calque.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LayerKind {
    Solid(SolidLayer),
    Null,
    Text(Box<TextLayer>),
    Shape(ShapeLayer),
    /// Média importé (identifiant d'asset du projet).
    Footage(String),
    /// Précomposition (identifiant de comp du projet).
    Comp(String),
    Adjustment,
    /// Audio (identifiant d'asset du projet).
    Audio(String),
    /// Caméra (`05-3d-camera.md` §2) : son transform la place et l'oriente ; elle regarde vers
    /// +Z de son repère. La caméra active d'une comp est la plus haute caméra visible.
    Camera(CameraLayer),
    /// Système de particules (`docs/engine/particules.md`).
    Particles(Box<crate::ParticleLayer>),
}

/// Réglages d'une caméra.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraLayer {
    /// Distance focale en pixels (champ de vision : `2·atan(hauteur / (2·zoom))`).
    pub zoom: Property<f64>,
    /// Point d'intérêt (caméra à deux nœuds) : la caméra est orientée vers lui, puis son
    /// orientation et ses rotations s'ajoutent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_of_interest: Option<Property<DVec3>>,
}

impl CameraLayer {
    /// Zoom de la caméra par défaut d'AE (préréglage 50 mm) : largeur de la comp × 1,39.
    pub fn default_zoom(comp_width: u32) -> f64 {
        f64::from(comp_width) * 1.3889
    }
}

fn default_stretch() -> f64 {
    100.0
}
fn is_default_stretch(s: &f64) -> bool {
    *s == 100.0
}

/// Calque d'une composition.
///
/// Temps : `in`/`out`/`start` sont en **temps de comp**, en secondes ou en beats (les beats font
/// foi et incluent l'offset du tempo). `in` absent = début de la comp, `out` absent = fin de la
/// comp, `start` absent = 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<LayerId>,
    pub name: String,
    pub kind: LayerKind,
    #[serde(default, skip_serializing_if = "Transform::is_identity")]
    pub transform: Transform,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_point: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_beats: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_point: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_beats: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_beats: Option<f64>,
    /// Étirement temporel en % (200 = deux fois plus lent, négatif = lecture inversée).
    #[serde(
        default = "default_stretch",
        skip_serializing_if = "is_default_stretch"
    )]
    pub stretch: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<LayerId>,
    /// Remappage temporel (Time Remap d'AE, métrage et précomp) : à chaque temps du calque,
    /// l'instant du média (ou de la précomp) affiché, en secondes. Les keyframes du calque
    /// lui-même restent en temps de calque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_remap: Option<Property<f64>>,
    /// Coups du Roto Brush (métrage) : à propager pour obtenir le masque du sujet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roto: Vec<RotoStroke>,
    /// Masques, combinés dans l'ordre (repère du calque).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<Mask>,
    /// Effets, appliqués de haut en bas après les masques.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub blend: BlendMode,
    /// Cache de piste.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matte: Option<TrackMatte>,
    /// Expressions (JavaScript compatible AE, `07-expressions.md`), par chemin de propriété :
    /// `transform.position`, `transform.anchor`, `transform.scale`, `transform.rotation`,
    /// `transform.opacity`, `transform.position_z`, `transform.rotation_x`,
    /// `transform.rotation_y`, `transform.orientation`. La valeur de l'expression remplace celle
    /// des keyframes (`value` dans l'expression).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub expressions: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub switches: Switches,
}

impl Layer {
    /// Calque visible sur toute la comp, transform identité.
    pub fn new(name: impl Into<String>, kind: LayerKind) -> Self {
        Self {
            id: None,
            name: name.into(),
            kind,
            transform: Transform::default(),
            in_point: None,
            in_beats: None,
            out_point: None,
            out_beats: None,
            start: None,
            start_beats: None,
            stretch: 100.0,
            parent: None,
            time_remap: None,
            roto: Vec::new(),
            masks: Vec::new(),
            effects: Vec::new(),
            matte: None,
            expressions: Default::default(),
            blend: BlendMode::Normal,
            switches: Switches::default(),
        }
    }

    pub fn with_id(mut self, id: u32) -> Self {
        self.id = Some(LayerId(id));
        self
    }

    pub fn with_parent(mut self, parent: u32) -> Self {
        self.parent = Some(LayerId(parent));
        self
    }

    pub fn with_transform(mut self, transform: Transform) -> Self {
        self.transform = transform;
        self
    }

    /// Début de visibilité (temps de comp, s).
    pub fn in_time(&self, tempo: Option<&Tempo>) -> f64 {
        resolve_time(self.in_point, self.in_beats, tempo, true).unwrap_or(0.0)
    }

    /// Fin de visibilité (temps de comp, s), exclue.
    pub fn out_time(&self, tempo: Option<&Tempo>, comp_duration: f64) -> f64 {
        resolve_time(self.out_point, self.out_beats, tempo, true).unwrap_or(comp_duration)
    }

    /// Temps de comp du temps local 0.
    pub fn start_time(&self, tempo: Option<&Tempo>) -> f64 {
        resolve_time(self.start, self.start_beats, tempo, true).unwrap_or(0.0)
    }

    /// Temps local du calque : `(t − start) × 100 / stretch` (doc 01 §1).
    pub fn local_time(&self, comp_t: f64, tempo: Option<&Tempo>) -> f64 {
        let stretch = if self.stretch.abs() < 1e-9 {
            100.0
        } else {
            self.stretch
        };
        (comp_t - self.start_time(tempo)) * 100.0 / stretch
    }

    /// Temps de comp d'un temps local (inverse de [`Layer::local_time`]).
    pub fn comp_time(&self, local_t: f64, tempo: Option<&Tempo>) -> f64 {
        let stretch = if self.stretch.abs() < 1e-9 {
            100.0
        } else {
            self.stretch
        };
        self.start_time(tempo) + local_t * stretch / 100.0
    }

    /// Vrai si le calque est actif à `comp_t` (`in ≤ t < out`).
    pub fn is_active(&self, comp_t: f64, tempo: Option<&Tempo>, comp_duration: f64) -> bool {
        comp_t >= self.in_time(tempo) && comp_t < self.out_time(tempo, comp_duration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn default_times_cover_the_comp() {
        let l = Layer::new("n", LayerKind::Null);
        assert_eq!(l.in_time(None), 0.0);
        assert_eq!(l.out_time(None, 12.0), 12.0);
        assert!(l.is_active(0.0, None, 12.0));
        assert!(!l.is_active(12.0, None, 12.0)); // out exclu
    }

    #[test]
    fn local_time_with_start_and_stretch() {
        let mut l = Layer::new("n", LayerKind::Null);
        l.start = Some(2.0);
        assert!(close(l.local_time(5.0, None), 3.0));
        l.stretch = 200.0; // deux fois plus lent
        assert!(close(l.local_time(5.0, None), 1.5));
        l.stretch = -100.0; // inversé
        assert!(close(l.local_time(5.0, None), -3.0));
        for t in [0.0, 2.0, 7.25] {
            assert!(close(l.comp_time(l.local_time(t, None), None), t));
        }
        l.stretch = 0.0; // dégénéré : traité comme 100 %
        assert!(close(l.local_time(5.0, None), 3.0));
    }

    #[test]
    fn beat_times_include_tempo_offset() {
        let tempo = Tempo::new(120.0, 0.25, 4);
        let mut l = Layer::new("n", LayerKind::Null);
        l.in_beats = Some(2.0);
        l.out_beats = Some(9.25);
        l.start_beats = Some(2.0);
        assert!(close(l.in_time(Some(&tempo)), 1.25));
        assert!(close(l.out_time(Some(&tempo), 99.0), 0.25 + 9.25 * 0.5));
        assert!(close(l.local_time(1.25, Some(&tempo)), 0.0));
        assert!(!l.is_active(1.0, Some(&tempo), 99.0));
        assert!(l.is_active(1.25, Some(&tempo), 99.0));
    }

    #[test]
    fn builders() {
        let l = Layer::new("a", LayerKind::Null).with_id(3).with_parent(1);
        assert_eq!(l.id, Some(LayerId(3)));
        assert_eq!(l.parent, Some(LayerId(1)));
        assert!(Switches::default().visible);
    }
}
