//! Masques de calque (`docs/after-effects/01-concepts-fondamentaux.md` §5).
//!
//! Chaque masque est un chemin Bézier fermé, dans le repère du calque, combiné aux précédents
//! dans l'ordre de la liste selon son mode. Comme dans AE, si le premier masque actif est en
//! Subtract ou Intersect, la combinaison part du calque entier.
//!
//! Lighten, Darken et Difference combinent les couvertures par maximum, minimum et écart :
//! exacts pour des masques opaques (union, intersection, ou exclusif), approchés en semi-
//! transparence. L'expansion décale le chemin (joints ronds) ; le contour progressif (feather)
//! est un flou gaussien de la couverture du masque, d'écart type feather / 2 par axe.

use crate::{Path, Property};
use glam::DVec2;
use serde::{Deserialize, Serialize};

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
fn f100() -> Property<f64> {
    Property::Static(100.0)
}
fn is_f100(p: &Property<f64>) -> bool {
    *p == Property::Static(100.0)
}

/// Mode de combinaison d'un masque avec ceux qui le précèdent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MaskMode {
    /// Ajoute la zone du masque.
    #[default]
    Add,
    /// Retire la zone du masque.
    Subtract,
    /// Ne garde que l'intersection avec la zone du masque.
    Intersect,
    /// Maximum de la zone du masque et des précédents.
    Lighten,
    /// Minimum de la zone du masque et des précédents.
    Darken,
    /// Écart entre la zone du masque et les précédents.
    Difference,
    /// Masque inactif (chemin seulement, pour les effets).
    None,
}

fn v0() -> Property<DVec2> {
    Property::Static(DVec2::ZERO)
}
fn is_v0(p: &Property<DVec2>) -> bool {
    *p == v0()
}
fn f0() -> Property<f64> {
    Property::Static(0.0)
}
fn is_f0(p: &Property<f64>) -> bool {
    *p == f0()
}

/// Masque de calque.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mask {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub path: Property<Path>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub mode: MaskMode,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inverted: bool,
    /// Opacité du masque en %.
    #[serde(default = "f100", skip_serializing_if = "is_f100")]
    pub opacity: Property<f64>,
    /// Contour progressif (px, horizontal et vertical).
    #[serde(default = "v0", skip_serializing_if = "is_v0")]
    pub feather: Property<DVec2>,
    /// Expansion du chemin (px, négatif : contraction).
    #[serde(default = "f0", skip_serializing_if = "is_f0")]
    pub expansion: Property<f64>,
}

impl Mask {
    /// Masque en mode Add, opaque, non inversé.
    pub fn new(path: Property<Path>) -> Self {
        Self {
            name: None,
            path,
            mode: MaskMode::Add,
            inverted: false,
            opacity: f100(),
            feather: v0(),
            expansion: f0(),
        }
    }

    pub fn with_mode(mut self, mode: MaskMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn inverted(mut self) -> Self {
        self.inverted = true;
        self
    }
}

/// Vrai si la combinaison des masques part du calque entier (premier masque actif en
/// Subtract ou Intersect, comportement d'AE).
pub fn starts_full(masks: &[Mask]) -> bool {
    masks
        .iter()
        .find(|m| m.mode != MaskMode::None)
        .is_some_and(|m| {
            matches!(
                m.mode,
                MaskMode::Subtract | MaskMode::Intersect | MaskMode::Darken
            )
        })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;
    use glam::DVec2;

    fn square() -> Property<Path> {
        Property::Static(Path::polyline(
            [
                DVec2::ZERO,
                DVec2::new(10.0, 0.0),
                DVec2::new(10.0, 10.0),
                DVec2::new(0.0, 10.0),
            ],
            true,
        ))
    }

    #[test]
    fn first_active_mask_decides_the_start() {
        let add = Mask::new(square());
        let sub = Mask::new(square()).with_mode(MaskMode::Subtract);
        let none = Mask::new(square()).with_mode(MaskMode::None);
        assert!(!starts_full(&[add.clone(), sub.clone()]));
        assert!(starts_full(&[sub.clone(), add.clone()]));
        assert!(starts_full(&[none, sub]));
        assert!(!starts_full(&[]));
    }

    #[test]
    fn defaults_are_omitted_in_ron() {
        let m = Mask::new(square());
        let s = ron::to_string(&m).unwrap();
        assert!(
            !s.contains("mode") && !s.contains("opacity") && !s.contains("inverted"),
            "{s}"
        );
        let back: Mask = ron::from_str(&s).unwrap();
        assert_eq!(back, m);
    }
}
