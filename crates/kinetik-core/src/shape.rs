//! Contenu des calques de forme (`docs/after-effects/04-shape-layers.md` §1–4).
//!
//! Règle d'évaluation AE : dans un groupe, de haut en bas, chaque modificateur agit sur tous les
//! chemins listés au-dessus de lui, chaque peinture dessine tous les chemins au-dessus d'elle, et
//! l'élément le plus haut est dessiné au-dessus. Les valeurs par défaut sont celles d'AE ; elles
//! sont omises à l'écriture.

use crate::{Color, Gradient, Path, Property, Transform};
use glam::DVec2;
use serde::{Deserialize, Serialize};

// --- Valeurs par défaut (serde) -------------------------------------------------------------

fn f(v: f64) -> Property<f64> {
    Property::Static(v)
}
fn v2(x: f64, y: f64) -> Property<DVec2> {
    Property::Static(DVec2::new(x, y))
}
fn f0() -> Property<f64> {
    f(0.0)
}
fn f2() -> Property<f64> {
    f(2.0)
}
fn f4() -> Property<f64> {
    f(4.0)
}
fn f5() -> Property<f64> {
    f(5.0)
}
fn f50() -> Property<f64> {
    f(50.0)
}
fn f100() -> Property<f64> {
    f(100.0)
}
fn v0() -> Property<DVec2> {
    v2(0.0, 0.0)
}
fn v100() -> Property<DVec2> {
    v2(100.0, 100.0)
}
fn v100x() -> Property<DVec2> {
    v2(100.0, 0.0)
}
fn white() -> Property<Color> {
    Property::Static(Color::WHITE)
}
fn is_f0(p: &Property<f64>) -> bool {
    *p == f0()
}
fn is_f2(p: &Property<f64>) -> bool {
    *p == f2()
}
fn is_f4(p: &Property<f64>) -> bool {
    *p == f4()
}
fn is_f5(p: &Property<f64>) -> bool {
    *p == f5()
}
fn is_f50(p: &Property<f64>) -> bool {
    *p == f50()
}
fn is_f100(p: &Property<f64>) -> bool {
    *p == f100()
}
fn is_v0(p: &Property<DVec2>) -> bool {
    *p == v0()
}
fn is_v100(p: &Property<DVec2>) -> bool {
    *p == v100()
}
fn is_v100x(p: &Property<DVec2>) -> bool {
    *p == v100x()
}
fn f3() -> Property<f64> {
    Property::Static(3.0)
}
fn f10() -> Property<f64> {
    Property::Static(10.0)
}
fn is_f3(p: &Property<f64>) -> bool {
    *p == f3()
}
fn is_f10(p: &Property<f64>) -> bool {
    *p == f10()
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
fn not(b: &bool) -> bool {
    !*b
}

// --- Énumérations ---------------------------------------------------------------------------

/// Extrémités de trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

/// Jointures de trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// Règle de remplissage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}

/// Type de dégradé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
}

/// Type de polystar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PolystarKind {
    #[default]
    Star,
    Polygon,
}

/// Ordre des copies d'un Repeater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum RepeaterComposite {
    /// Chaque copie passe sous la précédente (défaut d'AE).
    #[default]
    Below,
    /// Chaque copie passe au-dessus de la précédente.
    Above,
}

/// Opération de Merge Paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MergeMode {
    /// Un seul chemin composé (union).
    #[default]
    Merge,
    Add,
    /// Le premier chemin moins les suivants.
    Subtract,
    Intersect,
    /// Zones couvertes un nombre impair de fois.
    Exclude,
}

/// Mode de Trim Paths quand il s'applique à plusieurs chemins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TrimMode {
    /// Chaque chemin est coupé indépendamment avec les mêmes paramètres.
    #[default]
    Simultaneous,
    /// Les chemins sont traités comme un seul tracé mis bout à bout.
    Individual,
}

// --- Éléments -------------------------------------------------------------------------------

/// Élément de contenu d'un calque de forme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ShapeItem {
    /// Sous-groupe avec son propre transform.
    Group(ShapeGroup),
    /// Rectangle centré sur `position`, coins arrondis de rayon `roundness` (px).
    Rect {
        #[serde(default = "v100", skip_serializing_if = "is_v100")]
        size: Property<DVec2>,
        #[serde(default = "v0", skip_serializing_if = "is_v0")]
        position: Property<DVec2>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        roundness: Property<f64>,
        #[serde(default, skip_serializing_if = "not")]
        reversed: bool,
    },
    /// Ellipse centrée sur `position`.
    Ellipse {
        #[serde(default = "v100", skip_serializing_if = "is_v100")]
        size: Property<DVec2>,
        #[serde(default = "v0", skip_serializing_if = "is_v0")]
        position: Property<DVec2>,
        #[serde(default, skip_serializing_if = "not")]
        reversed: bool,
    },
    /// Étoile ou polygone régulier. Arrondis en %.
    Polystar {
        #[serde(default, skip_serializing_if = "is_default")]
        kind: PolystarKind,
        #[serde(default = "f5", skip_serializing_if = "is_f5")]
        points: Property<f64>,
        #[serde(default = "v0", skip_serializing_if = "is_v0")]
        position: Property<DVec2>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        rotation: Property<f64>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        outer_radius: Property<f64>,
        #[serde(default = "f50", skip_serializing_if = "is_f50")]
        inner_radius: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        outer_roundness: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        inner_roundness: Property<f64>,
        #[serde(default, skip_serializing_if = "not")]
        reversed: bool,
    },
    /// Chemin Bézier libre (`points:` accepté en lecture, cf. `format-projet.md`).
    Path {
        #[serde(alias = "points")]
        path: Property<Path>,
    },
    /// Remplissage uni. Opacité en %.
    Fill {
        #[serde(default = "white")]
        color: Property<Color>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        opacity: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        rule: FillRule,
    },
    /// Trait uni. Largeur en px, tirets en px (alternance trait/espace).
    Stroke {
        #[serde(default = "white")]
        color: Property<Color>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        opacity: Property<f64>,
        #[serde(default = "f2", skip_serializing_if = "is_f2")]
        width: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        cap: LineCap,
        #[serde(default, skip_serializing_if = "is_default")]
        join: LineJoin,
        #[serde(default = "f4", skip_serializing_if = "is_f4")]
        miter_limit: Property<f64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        dashes: Vec<Property<f64>>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        dash_offset: Property<f64>,
    },
    /// Remplissage dégradé. `start`/`end` : points du dégradé linéaire, ou centre/rayon (radial).
    GradientFill {
        #[serde(default, skip_serializing_if = "is_default")]
        kind: GradientKind,
        #[serde(default = "v0", skip_serializing_if = "is_v0")]
        start: Property<DVec2>,
        #[serde(default = "v100x", skip_serializing_if = "is_v100x")]
        end: Property<DVec2>,
        #[serde(default)]
        stops: Property<Gradient>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        opacity: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        rule: FillRule,
    },
    /// Trait dégradé.
    GradientStroke {
        #[serde(default, skip_serializing_if = "is_default")]
        kind: GradientKind,
        #[serde(default = "v0", skip_serializing_if = "is_v0")]
        start: Property<DVec2>,
        #[serde(default = "v100x", skip_serializing_if = "is_v100x")]
        end: Property<DVec2>,
        #[serde(default)]
        stops: Property<Gradient>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        opacity: Property<f64>,
        #[serde(default = "f2", skip_serializing_if = "is_f2")]
        width: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        cap: LineCap,
        #[serde(default, skip_serializing_if = "is_default")]
        join: LineJoin,
        #[serde(default = "f4", skip_serializing_if = "is_f4")]
        miter_limit: Property<f64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        dashes: Vec<Property<f64>>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        dash_offset: Property<f64>,
    },
    /// Repeater : copies de tout ce qui est au-dessus dans le groupe (chemins **et** peintures).
    /// La copie k (k = 0 … copies − 1, plus `offset`) reçoit k fois la transformation
    /// `T(position) · T(ancrage) · R · S · T(−ancrage)` ; son opacité va de `start_opacity`
    /// (première) à `end_opacity` (dernière), en %.
    Repeater {
        #[serde(default = "f3", skip_serializing_if = "is_f3")]
        copies: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        offset: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        composite: RepeaterComposite,
        #[serde(default = "v0", skip_serializing_if = "is_v0")]
        anchor: Property<DVec2>,
        #[serde(default = "v100x", skip_serializing_if = "is_v100x")]
        position: Property<DVec2>,
        #[serde(default = "v100", skip_serializing_if = "is_v100")]
        scale: Property<DVec2>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        rotation: Property<f64>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        start_opacity: Property<f64>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        end_opacity: Property<f64>,
    },
    /// Offset Paths : grossit (montant positif) ou rétrécit les chemins fermés, avec joints.
    OffsetPaths {
        amount: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        join: LineJoin,
        #[serde(default = "f4", skip_serializing_if = "is_f4")]
        miter_limit: Property<f64>,
    },
    /// Round Corners : arrondit les sommets anguleux (rayon en px).
    RoundCorners { radius: Property<f64> },
    /// Zig Zag : `ridges` dents par segment, d'amplitude `size` ; `smooth` : points lisses.
    ZigZag {
        #[serde(default = "f10", skip_serializing_if = "is_f10")]
        size: Property<f64>,
        #[serde(default = "f5", skip_serializing_if = "is_f5")]
        ridges: Property<f64>,
        #[serde(default, skip_serializing_if = "not")]
        smooth: bool,
    },
    /// Pucker & Bloat (%) : négatif creuse, positif gonfle.
    PuckerBloat { amount: Property<f64> },
    /// Twist : rotation proportionnelle à la distance au centre (`angle` en degrés au point le
    /// plus éloigné).
    Twist {
        angle: Property<f64>,
        #[serde(default = "v0", skip_serializing_if = "is_v0")]
        center: Property<DVec2>,
    },
    /// Wiggle Paths : bruit déterministe sur les sommets (après subdivision en `detail` parties
    /// par segment), `speed` ondulations par seconde, `correlation` en %.
    WigglePaths {
        #[serde(default = "f10", skip_serializing_if = "is_f10")]
        size: Property<f64>,
        #[serde(default = "f3", skip_serializing_if = "is_f3")]
        detail: Property<f64>,
        #[serde(default = "f2", skip_serializing_if = "is_f2")]
        speed: Property<f64>,
        #[serde(default = "f50", skip_serializing_if = "is_f50")]
        correlation: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        temporal_phase: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        spatial_phase: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        seed: u32,
        #[serde(default, skip_serializing_if = "not")]
        smooth: bool,
    },
    /// Merge Paths : combine les chemins au-dessus en un seul (booléens).
    MergePaths {
        #[serde(default, skip_serializing_if = "is_default")]
        mode: MergeMode,
    },
    /// Trim Paths : `start`/`end` en %, `offset` en degrés (360° = un tour).
    TrimPaths {
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        start: Property<f64>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        end: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        offset: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        mode: TrimMode,
    },
}

impl ShapeItem {
    /// Vrai pour les générateurs de chemins (Rect, Ellipse, Polystar, Path).
    pub fn is_generator(&self) -> bool {
        matches!(
            self,
            ShapeItem::Rect { .. }
                | ShapeItem::Ellipse { .. }
                | ShapeItem::Polystar { .. }
                | ShapeItem::Path { .. }
        )
    }

    /// Vrai pour les peintures (Fill, Stroke, dégradés).
    pub fn is_paint(&self) -> bool {
        matches!(
            self,
            ShapeItem::Fill { .. }
                | ShapeItem::Stroke { .. }
                | ShapeItem::GradientFill { .. }
                | ShapeItem::GradientStroke { .. }
        )
    }

    /// Rectangle statique centré sur `position`.
    pub fn rect(size: DVec2, position: DVec2, roundness: f64) -> Self {
        ShapeItem::Rect {
            size: size.into(),
            position: position.into(),
            roundness: roundness.into(),
            reversed: false,
        }
    }

    /// Ellipse statique centrée sur `position`.
    pub fn ellipse(size: DVec2, position: DVec2) -> Self {
        ShapeItem::Ellipse {
            size: size.into(),
            position: position.into(),
            reversed: false,
        }
    }

    /// Remplissage uni statique.
    pub fn fill(color: Color) -> Self {
        ShapeItem::Fill {
            color: color.into(),
            opacity: f100(),
            rule: FillRule::NonZero,
        }
    }

    /// Trait uni statique.
    pub fn stroke(color: Color, width: f64) -> Self {
        ShapeItem::Stroke {
            color: color.into(),
            opacity: f100(),
            width: width.into(),
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: f4(),
            dashes: Vec::new(),
            dash_offset: f0(),
        }
    }

    /// Trim Paths statique (start/end en %, offset en degrés).
    pub fn trim(start: f64, end: f64, offset: f64) -> Self {
        ShapeItem::TrimPaths {
            start: start.into(),
            end: end.into(),
            offset: offset.into(),
            mode: TrimMode::Simultaneous,
        }
    }
}

/// Groupe de formes avec son transform (ancre, position, échelle, rotation, opacité).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ShapeGroup {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub items: Vec<ShapeItem>,
    #[serde(default, skip_serializing_if = "Transform::is_identity")]
    pub transform: Transform,
}

impl ShapeGroup {
    pub fn new(items: Vec<ShapeItem>) -> Self {
        Self {
            name: None,
            items,
            transform: Transform::default(),
        }
    }
}

/// Calque de formes : liste de groupes (le premier est dessiné au-dessus).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ShapeLayer {
    pub groups: Vec<ShapeGroup>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification() {
        assert!(ShapeItem::rect(DVec2::ONE, DVec2::ZERO, 0.0).is_generator());
        assert!(ShapeItem::fill(Color::WHITE).is_paint());
        assert!(!ShapeItem::trim(0.0, 50.0, 0.0).is_paint());
        assert!(!ShapeItem::Group(ShapeGroup::default()).is_generator());
    }

    #[test]
    fn ae_defaults() {
        let ShapeItem::Stroke {
            width,
            cap,
            join,
            miter_limit,
            ..
        } = ShapeItem::stroke(Color::BLACK, 2.0)
        else {
            unreachable!()
        };
        assert_eq!(
            (width, cap, join, miter_limit),
            (f2(), LineCap::Butt, LineJoin::Miter, f4())
        );
        assert_eq!(TrimMode::default(), TrimMode::Simultaneous);
    }
}
