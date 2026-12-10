//! Pile d'effets d'un calque (`docs/after-effects/01-concepts-fondamentaux.md` §6) :
//! appliquée de haut en bas, après les masques.

use crate::Property;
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
