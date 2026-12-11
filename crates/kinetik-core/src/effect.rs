//! Pile d'effets d'un calque (`docs/after-effects/01-concepts-fondamentaux.md` §6) :
//! appliquée de haut en bas, après les masques.

use crate::{Color, Property};
use glam::DVec2;
use serde::{Deserialize, Serialize};

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Axes d'un flou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BlurDimensions {
    #[default]
    Both,
    Horizontal,
    Vertical,
}

/// Facteur Blurriness d'AE → écart type en px (convention de lottie-web, `kBlurrinessToSigma`).
pub const BLURRINESS_TO_SIGMA: f64 = 0.3;

/// Effet de calque.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    /// Flou gaussien (Gaussian Blur d'AE). `blurriness` en unités d'AE : σ = 0,3 × blurriness.
    GaussianBlur {
        blurriness: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        dimensions: BlurDimensions,
    },
    /// Bruit de Perlin de SVG `feTurbulence` (Filter Effects, algorithme de référence) : remplace
    /// le contenu du calque dans sa boîte. Généré en RVB linéaire (défaut
    /// `color-interpolation-filters`). Avec `tile`, motif raccordé de cette taille, répété ;
    /// `offset` décale le motif (le `background-position` du grain de la référence).
    Turbulence {
        base_frequency: f64,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        octaves: u32,
        #[serde(default, skip_serializing_if = "is_default")]
        seed: i64,
        /// `fractalNoise` (vrai) ou `turbulence`.
        #[serde(default, skip_serializing_if = "is_default")]
        fractal: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tile: Option<(u32, u32)>,
        #[serde(default = "zero", skip_serializing_if = "is_zero")]
        offset: Property<DVec2>,
    },
    /// Flou directionnel : gaussien le long de `direction` (degrés, 0 = vertical comme AE),
    /// `length` en px (σ = longueur / 2).
    DirectionalBlur {
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        direction: Property<f64>,
        length: Property<f64>,
    },
    /// Glow : les zones plus claires que `threshold` (%) sont floutées (`radius` px) et ajoutées
    /// (mode Add) avec `intensity`.
    Glow {
        #[serde(default = "f60", skip_serializing_if = "is_f60")]
        threshold: Property<f64>,
        #[serde(default = "f10", skip_serializing_if = "is_f10")]
        radius: Property<f64>,
        #[serde(default = "f1", skip_serializing_if = "is_f1")]
        intensity: Property<f64>,
    },
    /// Ombre portée : silhouette de `color` (opacité %), décalée de `distance` px dans la
    /// direction `direction` (degrés, 0 = vers le haut comme AE, 135 par défaut), floutée de
    /// `softness` px, sous le calque.
    DropShadow {
        #[serde(default = "black", skip_serializing_if = "is_black")]
        color: Property<Color>,
        #[serde(default = "f50", skip_serializing_if = "is_f50")]
        opacity: Property<f64>,
        #[serde(default = "f135", skip_serializing_if = "is_f135")]
        direction: Property<f64>,
        #[serde(default = "f5", skip_serializing_if = "is_f5")]
        distance: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        softness: Property<f64>,
    },
    /// Fill : remplace la couleur du calque (alpha conservé), opacité en %.
    Fill {
        color: Property<Color>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        opacity: Property<f64>,
    },
    /// Tint : la luminance va de `black` à `white` ; `amount` en %.
    Tint {
        #[serde(default = "black", skip_serializing_if = "is_black")]
        black: Property<Color>,
        #[serde(default = "white", skip_serializing_if = "is_white")]
        white: Property<Color>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        amount: Property<f64>,
    },
    /// Gradient Ramp : dégradé linéaire (ou radial) de `start` à `end` (repère du calque) qui
    /// remplace le calque dans sa boîte ; `blend` (%) le mélange à l'original.
    GradientRamp {
        start: Property<DVec2>,
        #[serde(default = "black", skip_serializing_if = "is_black")]
        start_color: Property<Color>,
        end: Property<DVec2>,
        #[serde(default = "white", skip_serializing_if = "is_white")]
        end_color: Property<Color>,
        #[serde(default, skip_serializing_if = "is_default")]
        radial: bool,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        blend: Property<f64>,
    },
    /// Turbulent Displace : déplacement par un bruit fractal (`amount` px, `size` px de motif,
    /// `complexity` octaves, `evolution` en degrés).
    TurbulentDisplace {
        #[serde(default = "f50", skip_serializing_if = "is_f50")]
        amount: Property<f64>,
        #[serde(default = "f100", skip_serializing_if = "is_f100")]
        size: Property<f64>,
        #[serde(default = "zero", skip_serializing_if = "is_zero")]
        offset: Property<DVec2>,
        #[serde(default = "f1", skip_serializing_if = "is_f1")]
        complexity: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        evolution: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        seed: u32,
    },
    /// Echo : copies du calque à des instants antérieurs (`time` s, négatif = passé), d'intensité
    /// `start_intensity` puis multipliée par `decay` à chaque écho.
    Echo {
        #[serde(default = "minus_frame", skip_serializing_if = "is_minus_frame")]
        time: Property<f64>,
        #[serde(default = "f1", skip_serializing_if = "is_f1")]
        count: Property<f64>,
        #[serde(default = "f1", skip_serializing_if = "is_f1")]
        start_intensity: Property<f64>,
        #[serde(default = "f1", skip_serializing_if = "is_f1")]
        decay: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        operator: EchoOperator,
    },
    /// Linear Wipe : `completion` (%) du calque effacé, bord perpendiculaire à `angle` (degrés,
    /// 90 = de gauche à droite comme AE), adouci de `feather` px.
    LinearWipe {
        completion: Property<f64>,
        #[serde(default = "f90", skip_serializing_if = "is_f90")]
        angle: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        feather: Property<f64>,
    },
    /// Radial Wipe : effacement en secteur autour de `center` depuis `start_angle` (degrés,
    /// 0 = midi), sens horaire sauf `counterclockwise`, adouci de `feather` degrés.
    RadialWipe {
        completion: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        start_angle: Property<f64>,
        center: Property<DVec2>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        feather: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        counterclockwise: bool,
    },
    /// Deep Glow (lueur physique, `06-motion-blur-rendu.md` §6) : les zones plus claires que
    /// `threshold` (%) diffusent sur plusieurs rayons doublés jusqu'à `radius` px, additionnés ;
    /// `exposure` en diaphragmes, teinte `color` mélangée à `tint` (%).
    DeepGlow {
        #[serde(default = "f60", skip_serializing_if = "is_f60")]
        radius: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        exposure: Property<f64>,
        #[serde(default = "f50", skip_serializing_if = "is_f50")]
        threshold: Property<f64>,
        #[serde(default = "white", skip_serializing_if = "is_white")]
        color: Property<Color>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        tint: Property<f64>,
    },
    /// Aberration chromatique (`06-motion-blur-rendu.md` §7) : rouge et bleu décalés en sens
    /// opposés de `amount` px dans la direction `angle` (degrés, 0 = horizontal) ; `radial` :
    /// décalage depuis le centre, `amount` aux coins, comme un objectif.
    ChromaticAberration {
        #[serde(default = "f5", skip_serializing_if = "is_f5")]
        amount: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        angle: Property<f64>,
        #[serde(default, skip_serializing_if = "is_default")]
        radial: bool,
    },
    /// Niveaux (Levels d'AE, `09-couleur.md` §2), en niveaux 0–255.
    Levels {
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        input_black: Property<f64>,
        #[serde(default = "f255", skip_serializing_if = "is_f255")]
        input_white: Property<f64>,
        #[serde(default = "f1", skip_serializing_if = "is_f1")]
        gamma: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        output_black: Property<f64>,
        #[serde(default = "f255", skip_serializing_if = "is_f255")]
        output_white: Property<f64>,
    },
    /// Courbes (Curves d'AE, `09-couleur.md` §3) : points (entrée, sortie) 0–1 de la courbe RVB
    /// et de chaque canal ; sans point, identité.
    Curves {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rgb: Vec<(f64, f64)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        red: Vec<(f64, f64)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        green: Vec<(f64, f64)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        blue: Vec<(f64, f64)>,
    },
    /// Exposition (Exposure d'AE, `09-couleur.md` §4) : diaphragmes, décalage et gamma, en
    /// lumière linéaire.
    Exposure {
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        exposure: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        offset: Property<f64>,
        #[serde(default = "f1", skip_serializing_if = "is_f1")]
        gamma: Property<f64>,
    },
    /// Teinte et saturation (Hue/Saturation d'AE, canal maître, `09-couleur.md` §6).
    HueSaturation {
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        hue: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        saturation: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        lightness: Property<f64>,
    },
    /// Luminosité et contraste (Brightness & Contrast d'AE, `09-couleur.md` §5).
    BrightnessContrast {
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        brightness: Property<f64>,
        #[serde(default = "f0", skip_serializing_if = "is_f0")]
        contrast: Property<f64>,
    },
    /// Contrôle Slider (expressions : `effect("nom")("Slider")`), sans rendu.
    SliderControl { name: String, value: Property<f64> },
    /// Contrôle Point (`effect("nom")("Point")`), sans rendu.
    PointControl {
        name: String,
        value: Property<DVec2>,
    },
    /// Contrôle Checkbox (`effect("nom")("Checkbox")` : 0 ou 1), sans rendu.
    CheckboxControl { name: String, value: bool },
}

/// Combinaison des échos avec le calque (Echo Operator d'AE).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EchoOperator {
    #[default]
    Add,
    Screen,
    /// Échos derrière le calque.
    CompositeInBack,
    /// Échos devant le calque.
    CompositeInFront,
}

macro_rules! constant {
    ($f:ident, $is:ident, $v:expr) => {
        fn $f() -> Property<f64> {
            Property::Static($v)
        }
        fn $is(p: &Property<f64>) -> bool {
            *p == $f()
        }
    };
}
constant!(f0, is_f0, 0.0);
constant!(f1, is_f1, 1.0);
constant!(f5, is_f5, 5.0);
constant!(f10, is_f10, 10.0);
constant!(f50, is_f50, 50.0);
constant!(f255, is_f255, 255.0);
constant!(f60, is_f60, 60.0);
constant!(f90, is_f90, 90.0);
constant!(f100, is_f100, 100.0);
constant!(f135, is_f135, 135.0);
constant!(minus_frame, is_minus_frame, -1.0 / 30.0);

fn black() -> Property<Color> {
    Property::Static(Color::linear(0.0, 0.0, 0.0, 1.0))
}
fn is_black(p: &Property<Color>) -> bool {
    *p == black()
}
fn white() -> Property<Color> {
    Property::Static(Color::linear(1.0, 1.0, 1.0, 1.0))
}
fn is_white(p: &Property<Color>) -> bool {
    *p == white()
}

fn one() -> u32 {
    1
}
fn is_one(v: &u32) -> bool {
    *v == 1
}
fn zero() -> Property<DVec2> {
    Property::Static(DVec2::ZERO)
}
fn is_zero(p: &Property<DVec2>) -> bool {
    *p == zero()
}

impl Effect {
    /// Flou gaussien d'écart type `sigma` px (le `blur(σ)` CSS de la référence).
    pub fn gaussian_sigma(sigma: f64) -> Self {
        Effect::GaussianBlur {
            blurriness: Property::Static(sigma / BLURRINESS_TO_SIGMA),
            dimensions: BlurDimensions::Both,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    fn css_sigma_maps_to_blurriness() {
        let Effect::GaussianBlur { blurriness, .. } = Effect::gaussian_sigma(6.0) else {
            panic!()
        };
        assert_eq!(blurriness, Property::Static(20.0));
    }

    #[test]
    fn turbulence_syntax() {
        let e: Effect = ron::from_str(
            "Turbulence(base_frequency: 0.9, octaves: 2, fractal: true, tile: Some((240, 240)))",
        )
        .unwrap();
        let Effect::Turbulence {
            octaves,
            tile,
            offset,
            seed,
            ..
        } = e
        else {
            panic!()
        };
        assert_eq!((octaves, tile, seed), (2, Some((240, 240)), 0));
        assert_eq!(offset, zero());
    }

    #[test]
    fn ron_syntax() {
        let e: Effect =
            ron::from_str("GaussianBlur(blurriness: 10.0, dimensions: Horizontal)").unwrap();
        assert_eq!(
            e,
            Effect::GaussianBlur {
                blurriness: Property::Static(10.0),
                dimensions: BlurDimensions::Horizontal
            }
        );
    }
}
