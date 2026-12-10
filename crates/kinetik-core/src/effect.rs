//! Pile d'effets d'un calque (`docs/after-effects/01-concepts-fondamentaux.md` §6) :
//! appliquée de haut en bas, après les masques.

use crate::Property;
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
        let Effect::GaussianBlur { blurriness, .. } = Effect::gaussian_sigma(6.0);
        assert_eq!(blurriness, Property::Static(20.0));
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
