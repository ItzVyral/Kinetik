//! Groupe Transform d'un calque (`docs/after-effects/01-concepts-fondamentaux.md` §2).
//!
//! Unités AE : position et point d'ancrage en pixels, échelle en %, rotation en degrés
//! (sens horaire à l'écran, axe Y vers le bas), opacité en %.
//!
//! 3D (`docs/after-effects/05-3d-camera.md` §1) : un calque dont le switch 3D est actif utilise
//! aussi la profondeur (Z, vers le fond), l'orientation et les rotations X/Y. Ces champs sont
//! séparés de leurs homologues 2D (le fichier d'un projet 2D ne change pas) et ignorés pour un
//! calque 2D. Rotations selon la règle de la main droite dans le repère AE (X à droite, Y vers
//! le bas, Z vers le fond) : la rotation 2D est la rotation Z.

use crate::Property;
use glam::{DVec2, DVec3};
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
fn zero3() -> Property<DVec3> {
    Property::Static(DVec3::ZERO)
}
fn is_zero3(p: &Property<DVec3>) -> bool {
    *p == zero3()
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
    /// Profondeur du point d'ancrage (3D).
    #[serde(default = "zero", skip_serializing_if = "is_zero")]
    pub anchor_z: Property<f64>,
    /// Position Z (3D), vers le fond.
    #[serde(default = "zero", skip_serializing_if = "is_zero")]
    pub position_z: Property<f64>,
    /// Échelle Z en % (3D).
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub scale_z: Property<f64>,
    /// Orientation X/Y/Z en degrés (3D), appliquée avant les rotations.
    #[serde(default = "zero3", skip_serializing_if = "is_zero3")]
    pub orientation: Property<DVec3>,
    /// Rotation X en degrés (3D).
    #[serde(default = "zero", skip_serializing_if = "is_zero")]
    pub rotation_x: Property<f64>,
    /// Rotation Y en degrés (3D).
    #[serde(default = "zero", skip_serializing_if = "is_zero")]
    pub rotation_y: Property<f64>,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            anchor: zero2(),
            position: zero2(),
            scale: hundred2(),
            rotation: zero(),
            opacity: hundred(),
            anchor_z: zero(),
            position_z: zero(),
            scale_z: hundred(),
            orientation: zero3(),
            rotation_x: zero(),
            rotation_y: zero(),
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

    #[test]
    fn three_d_fields_are_optional_in_files() {
        // Un transform 2D s'écrit sans les champs 3D, et un fichier 2D se relit tel quel.
        let t = Transform::at(DVec2::new(1.0, 2.0));
        let s = ron::to_string(&t).unwrap();
        assert!(!s.contains("_z") && !s.contains("orientation"), "{s}");
        assert_eq!(ron::from_str::<Transform>(&s).unwrap(), t);
        let t3: Transform =
            ron::from_str("(position_z: 500.0, rotation_x: -90.0, orientation: (0.0, 45.0, 0.0))")
                .unwrap();
        assert_eq!(t3.position_z, Property::Static(500.0));
        assert_eq!(t3.orientation, Property::Static(DVec3::new(0.0, 45.0, 0.0)));
        assert_eq!(t3.scale_z, Property::Static(100.0));
    }
}
