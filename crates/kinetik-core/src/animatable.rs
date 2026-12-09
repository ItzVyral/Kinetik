//! Types de valeurs animables par keyframes.
//!
//! L'évaluation (`kinetik-anim`) calcule d'abord une **progression** `u` sur le segment (easing,
//! Bézier temporelle AE, ressort…), puis appelle [`Animatable::lerp`]. `u` peut sortir de [0, 1]
//! (dépassement d'un `outBack`, d'un ressort) : les implémentations extrapolent alors linéairement.

use crate::{Color, Path, Vertex};
use glam::{DVec2, DVec3};

/// Valeur interpolable entre deux keyframes.
pub trait Animatable: Clone + PartialEq + std::fmt::Debug {
    /// Interpolation (ou extrapolation si `u ∉ [0, 1]`) de `a` vers `b`.
    fn lerp(a: &Self, b: &Self, u: f64) -> Self;

    /// « Distance » de `a` à `b`, en unités de la propriété : **signée** pour les scalaires,
    /// norme pour les vecteurs. Sert à convertir la vitesse des poignées AE (unités/s) en pente
    /// de progression normalisée (cf. `docs/after-effects/03-graph-editor-easing.md` §2).
    fn span(a: &Self, b: &Self) -> f64;
}

impl Animatable for f64 {
    fn lerp(a: &Self, b: &Self, u: f64) -> Self {
        a + (b - a) * u
    }
    fn span(a: &Self, b: &Self) -> f64 {
        b - a
    }
}

impl Animatable for f32 {
    fn lerp(a: &Self, b: &Self, u: f64) -> Self {
        (f64::from(*a) + (f64::from(*b) - f64::from(*a)) * u) as f32
    }
    fn span(a: &Self, b: &Self) -> f64 {
        f64::from(*b) - f64::from(*a)
    }
}

impl Animatable for DVec2 {
    fn lerp(a: &Self, b: &Self, u: f64) -> Self {
        *a + (*b - *a) * u
    }
    fn span(a: &Self, b: &Self) -> f64 {
        a.distance(*b)
    }
}

impl Animatable for DVec3 {
    fn lerp(a: &Self, b: &Self, u: f64) -> Self {
        *a + (*b - *a) * u
    }
    fn span(a: &Self, b: &Self) -> f64 {
        a.distance(*b)
    }
}

impl Animatable for Color {
    /// Interpolation composante par composante **en linéaire** (alpha compris).
    fn lerp(a: &Self, b: &Self, u: f64) -> Self {
        let l = |x: f32, y: f32| f32::lerp(&x, &y, u);
        Color::linear(l(a.r, b.r), l(a.g, b.g), l(a.b, b.b), l(a.a, b.a))
    }
    fn span(a: &Self, b: &Self) -> f64 {
        let d = |x: f32, y: f32| f64::from(y - x).powi(2);
        (d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b) + d(a.a, b.a)).sqrt()
    }
}

impl Animatable for Path {
    /// Morphing sommet par sommet si les topologies sont identiques ; sinon le chemin est tenu
    /// (`a` jusqu'à `u = 1`, puis `b`), comme AE quand les nombres de sommets diffèrent.
    fn lerp(a: &Self, b: &Self, u: f64) -> Self {
        if !a.same_topology(b) {
            return if u >= 1.0 { b.clone() } else { a.clone() };
        }
        let vertices = a
            .vertices
            .iter()
            .zip(&b.vertices)
            .map(|(va, vb)| Vertex {
                point: <DVec2 as Animatable>::lerp(&va.point, &vb.point, u),
                in_tangent: <DVec2 as Animatable>::lerp(&va.in_tangent, &vb.in_tangent, u),
                out_tangent: <DVec2 as Animatable>::lerp(&va.out_tangent, &vb.out_tangent, u),
            })
            .collect();
        Path::new(vertices, a.closed)
    }
    /// Les vitesses de chemin s'expriment en % de la forme par seconde (comme AE).
    fn span(_a: &Self, _b: &Self) -> f64 {
        100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_lerp_and_span() {
        assert_eq!(f64::lerp(&10.0, &20.0, 0.25), 12.5);
        assert_eq!(f64::lerp(&10.0, &20.0, 1.5), 25.0); // extrapolation (dépassement)
        assert_eq!(f64::span(&10.0, &4.0), -6.0); // signée
        assert_eq!(f32::lerp(&0.0, &1.0, 0.5), 0.5);
        assert_eq!(f32::span(&1.0, &3.0), 2.0);
    }

    #[test]
    fn vector_lerp_and_span() {
        let a = DVec2::new(0.0, 0.0);
        let b = DVec2::new(30.0, 40.0);
        assert_eq!(
            <DVec2 as Animatable>::lerp(&a, &b, 0.5),
            DVec2::new(15.0, 20.0)
        );
        assert_eq!(DVec2::span(&a, &b), 50.0);
        let c = DVec3::new(1.0, 2.0, 2.0);
        assert_eq!(DVec3::span(&DVec3::ZERO, &c), 3.0);
        assert_eq!(
            <DVec3 as Animatable>::lerp(&DVec3::ZERO, &c, 2.0),
            DVec3::new(2.0, 4.0, 4.0)
        );
    }

    #[test]
    fn color_lerps_in_linear_space() {
        let black = Color::BLACK;
        let white = Color::WHITE;
        let mid = Color::lerp(&black, &white, 0.5);
        assert_eq!(mid, Color::linear(0.5, 0.5, 0.5, 1.0));
        // 0,5 linéaire ≈ #BCBCBC en sRGB (et non #808080) : preuve que l'on travaille en linéaire.
        assert_eq!(mid.to_hex(), "#BCBCBC");
        assert_eq!(
            Color::span(&Color::TRANSPARENT, &Color::linear(1.0, 0.0, 0.0, 0.0)),
            1.0
        );
    }

    #[test]
    fn path_morph_and_hold() {
        let a = Path::polyline([DVec2::ZERO, DVec2::new(10.0, 0.0)], false);
        let b = Path::polyline([DVec2::new(0.0, 10.0), DVec2::new(20.0, 0.0)], false);
        let m = Path::lerp(&a, &b, 0.5);
        assert_eq!(m.vertices[0].point, DVec2::new(0.0, 5.0));
        assert_eq!(m.vertices[1].point, DVec2::new(15.0, 0.0));

        let c = Path::polyline([DVec2::ZERO, DVec2::X, DVec2::Y], false);
        assert_eq!(Path::lerp(&a, &c, 0.99), a);
        assert_eq!(Path::lerp(&a, &c, 1.0), c);
    }
}
