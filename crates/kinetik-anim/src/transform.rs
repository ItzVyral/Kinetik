//! Matrices de transform et parentage.
//!
//! Implémente `docs/after-effects/01-concepts-fondamentaux.md` §2 :
//! `M = Translate(position) · Rotate(orientation) · RotateX · RotateY · RotateZ · Scale(scale) ·
//! Translate(−anchor)`, puis `M_monde = M_parent · M`. En 2D, orientation et X/Y valent zéro.
//!
//! Repère AE : X vers la droite, **Y vers le bas** ; une rotation positive tourne donc dans le
//! sens horaire à l'écran. Chaque calque évalue son transform à **son propre** temps local.

use crate::eval::value_at;
use glam::{DMat4, DVec2, DVec3};
use kinetik_core::{Composition, Layer, Tempo, Transform};

/// Valeurs du transform à un instant donné.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EvaluatedTransform {
    pub anchor: DVec2,
    pub position: DVec2,
    /// En %.
    pub scale: DVec2,
    /// En degrés.
    pub rotation: f64,
    /// En % (non hérité).
    pub opacity: f64,
}

impl EvaluatedTransform {
    /// Matrice locale, ordre AE.
    pub fn matrix(&self) -> DMat4 {
        DMat4::from_translation(self.position.extend(0.0))
            * DMat4::from_rotation_z(self.rotation.to_radians())
            * DMat4::from_scale(DVec3::new(self.scale.x / 100.0, self.scale.y / 100.0, 1.0))
            * DMat4::from_translation(-self.anchor.extend(0.0))
    }
}

/// Évalue un transform à l'instant local `t`.
pub fn evaluate_transform(
    tr: &Transform,
    local_t: f64,
    tempo: Option<&Tempo>,
) -> EvaluatedTransform {
    EvaluatedTransform {
        anchor: value_at(&tr.anchor, local_t, tempo),
        position: value_at(&tr.position, local_t, tempo),
        scale: value_at(&tr.scale, local_t, tempo),
        rotation: value_at(&tr.rotation, local_t, tempo),
        opacity: value_at(&tr.opacity, local_t, tempo),
    }
}

/// Matrice locale d'un calque au temps de comp `comp_t`.
pub fn layer_matrix(layer: &Layer, comp_t: f64, tempo: Option<&Tempo>) -> DMat4 {
    evaluate_transform(&layer.transform, layer.local_time(comp_t, tempo), tempo).matrix()
}

#[derive(Clone, Copy)]
enum Visit {
    Todo,
    InProgress,
    Done,
}

/// Matrices monde de tous les calques d'une comp au temps `comp_t` (même ordre que `layers`).
///
/// Un parent introuvable, ou un parent qui fermerait un cycle, est ignoré : le calque est alors
/// traité comme sans parent (jamais de panique ni de boucle infinie).
pub fn world_matrices(comp: &Composition, comp_t: f64) -> Vec<DMat4> {
    let tempo = comp.tempo.as_ref();
    let n = comp.layers.len();
    let mut out = vec![DMat4::IDENTITY; n];
    let mut state = vec![Visit::Todo; n];

    for root in 0..n {
        // Pile explicite : chaîne de parents à résoudre, du calque vers ses ancêtres.
        let mut chain = Vec::new();
        let mut cur = Some(root);
        while let Some(i) = cur {
            match state[i] {
                Visit::Done => break,
                Visit::InProgress => {
                    // Cycle : on coupe le lien du dernier calque empilé vers `i`.
                    cur = None;
                    continue;
                }
                Visit::Todo => {}
            }
            state[i] = Visit::InProgress;
            chain.push(i);
            cur = comp.layers[i].parent.and_then(|p| comp.layer_index(p));
        }
        // Résolution des ancêtres vers le calque.
        while let Some(i) = chain.pop() {
            let local = layer_matrix(&comp.layers[i], comp_t, tempo);
            let parent = comp.layers[i].parent.and_then(|p| comp.layer_index(p));
            out[i] = match parent {
                Some(p) if matches!(state[p], Visit::Done) => out[p] * local,
                _ => local,
            };
            state[i] = Visit::Done;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetik_core::{Ease, EasingFn, FrameRate, Keyframe, LayerKind, Property};

    fn close(a: DVec2, b: DVec2) -> bool {
        a.distance(b) < 1e-9
    }

    fn apply(m: DMat4, p: DVec2) -> DVec2 {
        m.transform_point3(p.extend(0.0)).truncate()
    }

    fn tr(anchor: (f64, f64), pos: (f64, f64), scale: (f64, f64), rot: f64) -> EvaluatedTransform {
        EvaluatedTransform {
            anchor: DVec2::new(anchor.0, anchor.1),
            position: DVec2::new(pos.0, pos.1),
            scale: DVec2::new(scale.0, scale.1),
            rotation: rot,
            opacity: 100.0,
        }
    }

    fn null(name: &str, id: u32, t: Transform) -> Layer {
        Layer::new(name, LayerKind::Null)
            .with_id(id)
            .with_transform(t)
    }

    fn static_tr(pos: (f64, f64), scale: f64, rot: f64) -> Transform {
        Transform {
            position: Property::Static(DVec2::new(pos.0, pos.1)),
            scale: Property::Static(DVec2::splat(scale)),
            rotation: Property::Static(rot),
            ..Transform::default()
        }
    }

    #[test]
    fn anchor_maps_to_position() {
        let m = tr((50.0, 50.0), (100.0, 100.0), (200.0, 200.0), 37.0).matrix();
        assert!(close(
            apply(m, DVec2::new(50.0, 50.0)),
            DVec2::new(100.0, 100.0)
        ));
    }

    #[test]
    fn positive_rotation_is_clockwise_on_screen() {
        // Y vers le bas : +X tourné de 90° pointe vers +Y (le bas), donc sens horaire.
        let m = tr((0.0, 0.0), (0.0, 0.0), (100.0, 100.0), 90.0).matrix();
        assert!(close(
            apply(m, DVec2::new(10.0, 0.0)),
            DVec2::new(0.0, 10.0)
        ));
    }

    #[test]
    fn ae_matrix_order_scale_before_rotation() {
        // Doc 01 §2 : T(pos)·R·S·T(−anchor). Échelle non uniforme puis rotation.
        let m = tr((50.0, 50.0), (100.0, 100.0), (200.0, 100.0), 90.0).matrix();
        // (60, 50) : décalage (10, 0) → ×(2, 1) = (20, 0) → rot 90° = (0, 20) → + pos.
        assert!(close(
            apply(m, DVec2::new(60.0, 50.0)),
            DVec2::new(100.0, 120.0)
        ));
        // (50, 60) : décalage (0, 10) → (0, 10) → rot 90° = (−10, 0) → + pos.
        assert!(close(
            apply(m, DVec2::new(50.0, 60.0)),
            DVec2::new(90.0, 100.0)
        ));
    }

    #[test]
    fn identity_transform() {
        let m = evaluate_transform(&Transform::default(), 0.0, None).matrix();
        assert!(m.abs_diff_eq(DMat4::IDENTITY, 1e-12));
    }

    #[test]
    fn parenting_three_levels() {
        // Grand-parent : position (100, 0), rotation 90° ; parent : (50, 0) ; enfant : (10, 0), 50 %.
        let mut comp = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 10.0);
        comp.layers = vec![
            null("enfant", 3, static_tr((10.0, 0.0), 50.0, 0.0)).with_parent(2),
            null("grand-parent", 1, static_tr((100.0, 0.0), 100.0, 90.0)),
            null("parent", 2, static_tr((50.0, 0.0), 100.0, 0.0)).with_parent(1),
        ];
        let w = world_matrices(&comp, 0.0);
        // Origine de l'enfant : (10,0) → parent (60,0) → rot 90° (0,60) → + (100,0) = (100, 60).
        assert!(close(apply(w[0], DVec2::ZERO), DVec2::new(100.0, 60.0)));
        // Un point à (20, 0) de l'enfant : ×0,5 = (10, 0), donc 10 px plus loin le long de +Y monde.
        assert!(close(
            apply(w[0], DVec2::new(20.0, 0.0)),
            DVec2::new(100.0, 70.0)
        ));
        assert!(close(apply(w[2], DVec2::ZERO), DVec2::new(100.0, 50.0)));
        assert!(close(apply(w[1], DVec2::ZERO), DVec2::new(100.0, 0.0)));
    }

    #[test]
    fn parent_animation_uses_parent_local_time() {
        let mut parent = null(
            "parent",
            1,
            Transform {
                position: Property::Animated(vec![
                    Keyframe::at(0.0, DVec2::ZERO),
                    Keyframe::at(1.0, DVec2::new(100.0, 0.0))
                        .ease_in(Ease::Named(EasingFn::Linear)),
                ]),
                ..Transform::default()
            },
        );
        parent.start = Some(2.0); // le temps local 0 du parent est à t = 2 s
        let child = null("enfant", 2, static_tr((0.0, 10.0), 100.0, 0.0)).with_parent(1);
        let mut comp = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 10.0);
        comp.layers = vec![child, parent];
        assert!(close(
            apply(world_matrices(&comp, 2.5)[0], DVec2::ZERO),
            DVec2::new(50.0, 10.0)
        ));
        assert!(close(
            apply(world_matrices(&comp, 1.0)[0], DVec2::ZERO),
            DVec2::new(0.0, 10.0)
        ));
    }

    #[test]
    fn missing_parent_and_cycles_are_ignored() {
        let mut comp = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 10.0);
        comp.layers = vec![
            null("a", 1, static_tr((1.0, 0.0), 100.0, 0.0)).with_parent(2),
            null("b", 2, static_tr((0.0, 1.0), 100.0, 0.0)).with_parent(1),
            null("orphelin", 3, static_tr((5.0, 5.0), 100.0, 0.0)).with_parent(99),
            null("auto", 4, static_tr((7.0, 0.0), 100.0, 0.0)).with_parent(4),
        ];
        let w = world_matrices(&comp, 0.0);
        // a → b → (a coupé) : b est racine, a hérite de b.
        assert!(close(apply(w[1], DVec2::ZERO), DVec2::new(0.0, 1.0)));
        assert!(close(apply(w[0], DVec2::ZERO), DVec2::new(1.0, 1.0)));
        assert!(close(apply(w[2], DVec2::ZERO), DVec2::new(5.0, 5.0)));
        assert!(close(apply(w[3], DVec2::ZERO), DVec2::new(7.0, 0.0)));
    }

    #[test]
    fn opacity_is_evaluated_but_not_in_matrix() {
        let t = Transform {
            opacity: Property::Static(40.0),
            ..Transform::default()
        };
        let e = evaluate_transform(&t, 0.0, None);
        assert_eq!(e.opacity, 40.0);
        assert!(e.matrix().abs_diff_eq(DMat4::IDENTITY, 1e-12));
    }
}
