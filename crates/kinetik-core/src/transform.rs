//! Groupe Transform d'un calque (`docs/after-effects/01-concepts-fondamentaux.md` §2).
//!
//! 2D pour l'instant (la 3D arrive en phase 7 avec des champs supplémentaires par défaut).
//! Unités AE : position et point d'ancrage en pixels, échelle en %, rotation en degrés
//! (sens horaire à l'écran, axe Y vers le bas), opacité en %.

use crate::Property;
use glam::DVec2;
use serde::{Deserialize, Serialize};

fn zero2() -> Property<DVec2> {
    Property::Static(DVec2::ZERO)
}
fn hundred2() -> Property<DVec2> {
    Property::Static(DVec2::splat(100.0))
}
fn zero() -> Property<f64> {
    Property::Static(0.0)
}
fn hundred() -> Property<f64> {
    Property::Static(100.0)
}
fn is_zero2(p: &Property<DVec2>) -> bool {
    *p == zero2()
}
fn is_hundred2(p: &Property<DVec2>) -> bool {
    *p == hundred2()
}
fn is_zero(p: &Property<f64>) -> bool {
    *p == zero()
}
fn is_hundred(p: &Property<f64>) -> bool {
    *p == hundred()
}

/// Transform d'un calque. Les champs à leur valeur par défaut sont omis à l'écriture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    /// Point de pivot, en coordonnées du calque.
    #[serde(default = "zero2", skip_serializing_if = "is_zero2")]
    pub anchor: Property<DVec2>,
    /// Position, en coordonnées de la comp (ou du parent).
    #[serde(default = "zero2", skip_serializing_if = "is_zero2")]
    pub position: Property<DVec2>,
    /// Échelle en % (100 = taille réelle).
    #[serde(default = "hundred2", skip_serializing_if = "is_hundred2")]
    pub scale: Property<DVec2>,
    /// Rotation en degrés (au-delà de 360 = tours).
    #[serde(default = "zero", skip_serializing_if = "is_zero")]
    pub rotation: Property<f64>,
    /// Opacité en % (0–100), non héritée par les enfants.
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub opacity: Property<f64>,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            anchor: zero2(),
            position: zero2(),
            scale: hundred2(),
            rotation: zero(),
            opacity: hundred(),
        }
    }
}

impl Transform {
    /// Vrai si toutes les propriétés sont à leur valeur par défaut.
    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    /// Transform statique positionné en `position`.
    pub fn at(position: DVec2) -> Self {
        Self {
            position: Property::Static(position),
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_identity() {
        let t = Transform::default();
        assert!(t.is_identity());
        assert_eq!(t.scale, Property::Static(DVec2::splat(100.0)));
        assert_eq!(t.opacity, Property::Static(100.0));
        assert!(!Transform::at(DVec2::new(1.0, 2.0)).is_identity());
    }
}
