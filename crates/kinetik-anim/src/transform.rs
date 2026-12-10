//! Matrices de transform et parentage.
//!
//! Implémente `docs/after-effects/01-concepts-fondamentaux.md` §2 :
//! `M = Translate(position) · Rotate(orientation) · RotateX · RotateY · RotateZ · Scale(scale) ·
//! Translate(−anchor)`, puis `M_monde = M_parent · M`. En 2D, orientation et X/Y valent zéro.
//!
//! Repère AE : X vers la droite, **Y vers le bas** ; une rotation positive tourne donc dans le
//! sens horaire à l'écran. Chaque calque évalue son transform à **son propre** temps local.
//!
//! 3D (`05-3d-camera.md`) : Z vers le fond ; orientation puis rotations X, Y, Z (règle de la
//! main droite) ; les champs 3D d'un calque 2D sont ignorés. La caméra active (la plus haute
//! caméra visible, sinon la caméra par défaut d'AE) donne la vue ; la projection est
//! `centre + zoom · (x, y) / z` en repère caméra.

use crate::eval::value_at;
use glam::{DMat4, DVec2, DVec3};
use kinetik_core::{CameraLayer, Composition, Layer, LayerKind, Tempo, Transform};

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
    pub anchor_z: f64,
    pub position_z: f64,
    /// En %.
    pub scale_z: f64,
    /// En degrés.
    pub orientation: DVec3,
    pub rotation_x: f64,
    pub rotation_y: f64,
}

/// Rotation X·Y·Z (degrés), ordre AE.
fn rotation_xyz(r: DVec3) -> DMat4 {
    DMat4::from_rotation_x(r.x.to_radians())
        * DMat4::from_rotation_y(r.y.to_radians())
        * DMat4::from_rotation_z(r.z.to_radians())
}

impl EvaluatedTransform {
    /// Matrice locale, ordre AE :
    /// `T(position) · R(orientation) · Rx · Ry · Rz · S(échelle) · T(−ancrage)`.
    pub fn matrix(&self) -> DMat4 {
        DMat4::from_translation(self.position.extend(self.position_z))
            * self.rotation_matrix()
            * DMat4::from_scale(DVec3::new(
                self.scale.x / 100.0,
                self.scale.y / 100.0,
                self.scale_z / 100.0,
            ))
            * DMat4::from_translation(-self.anchor.extend(self.anchor_z))
    }

    /// Orientation puis rotations X, Y, Z.
    pub fn rotation_matrix(&self) -> DMat4 {
        rotation_xyz(self.orientation)
            * rotation_xyz(DVec3::new(self.rotation_x, self.rotation_y, self.rotation))
    }

    /// Le même transform sans ses composantes 3D (calque 2D).
    pub fn flattened(mut self) -> Self {
        self.anchor_z = 0.0;
        self.position_z = 0.0;
        self.scale_z = 100.0;
        self.orientation = DVec3::ZERO;
        self.rotation_x = 0.0;
        self.rotation_y = 0.0;
        self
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
        anchor_z: value_at(&tr.anchor_z, local_t, tempo),
        position_z: value_at(&tr.position_z, local_t, tempo),
        scale_z: value_at(&tr.scale_z, local_t, tempo),
        orientation: value_at(&tr.orientation, local_t, tempo),
        rotation_x: value_at(&tr.rotation_x, local_t, tempo),
        rotation_y: value_at(&tr.rotation_y, local_t, tempo),
    }
}

/// Modification des transforms évalués : expressions (`kinetik-expr`), sans que cette crate
/// dépende du moteur JavaScript.
pub trait TransformHook {
    /// Ajuste le transform du calque `layer` de `comp` au temps de comp `comp_t`.
    fn adjust(&self, comp: &Composition, layer: usize, comp_t: f64, e: &mut EvaluatedTransform);
}

/// Transform évalué d'un calque de `comp` (expressions comprises si `hook`).
pub fn layer_transform(
    comp: &Composition,
    layer: usize,
    comp_t: f64,
    hook: Option<&dyn TransformHook>,
) -> EvaluatedTransform {
    let tempo = comp.tempo.as_ref();
    let l = &comp.layers[layer];
    let mut e = evaluate_transform(&l.transform, l.local_time(comp_t, tempo), tempo);
    if let Some(h) = hook.filter(|_| !l.expressions.is_empty()) {
        h.adjust(comp, layer, comp_t, &mut e);
    }
    e
}

/// Matrice locale d'un calque au temps de comp `comp_t`. Une caméra n'a ni échelle ni point
/// d'ancrage, et s'oriente vers son point d'intérêt s'il en a un.
pub fn layer_matrix(layer: &Layer, comp_t: f64, tempo: Option<&Tempo>) -> DMat4 {
    let local_t = layer.local_time(comp_t, tempo);
    let e = evaluate_transform(&layer.transform, local_t, tempo);
    matrix_of(layer, e, local_t, tempo)
}

fn matrix_of(layer: &Layer, e: EvaluatedTransform, local_t: f64, tempo: Option<&Tempo>) -> DMat4 {
    if let LayerKind::Camera(cam) = &layer.kind {
        return camera_matrix(cam, &e, local_t, tempo);
    }
    let e = if layer.switches.three_d {
        e
    } else {
        e.flattened()
    };
    e.matrix()
}

fn camera_matrix(
    cam: &CameraLayer,
    e: &EvaluatedTransform,
    t: f64,
    tempo: Option<&Tempo>,
) -> DMat4 {
    let pos = e.position.extend(e.position_z);
    let aim = match &cam.point_of_interest {
        Some(poi) => look_at(pos, value_at(poi, t, tempo)),
        None => DMat4::IDENTITY,
    };
    DMat4::from_translation(pos) * aim * e.rotation_matrix()
}

/// Rotation qui tourne l'axe +Z vers `target`, Y restant vers le bas autant que possible.
fn look_at(from: DVec3, target: DVec3) -> DMat4 {
    let f = (target - from).normalize_or_zero();
    if f == DVec3::ZERO {
        return DMat4::IDENTITY;
    }
    let mut x = DVec3::Y.cross(f);
    if x.length_squared() < 1e-12 {
        x = DVec3::X;
    }
    let x = x.normalize();
    let y = f.cross(x);
    DMat4::from_cols(x.extend(0.0), y.extend(0.0), f.extend(0.0), glam::DVec4::W)
}

/// Vue d'une caméra : repère monde → repère caméra, zoom et centre de projection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraView {
    pub view: DMat4,
    pub zoom: f64,
    pub center: DVec2,
}

impl CameraView {
    /// Caméra par défaut d'AE : centrée, reculée de son zoom (un calque à Z = 0 garde sa taille).
    pub fn default_for(comp: &Composition) -> Self {
        let (w, h) = (f64::from(comp.size.0), f64::from(comp.size.1));
        let zoom = CameraLayer::default_zoom(comp.size.0);
        Self {
            view: DMat4::from_translation(-DVec3::new(w / 2.0, h / 2.0, -zoom)),
            zoom,
            center: DVec2::new(w / 2.0, h / 2.0),
        }
    }

    /// Point du repère caméra projeté à l'écran (`None` derrière la caméra).
    pub fn project(&self, q: DVec3) -> Option<DVec2> {
        (q.z > 1e-6).then(|| self.center + q.truncate() * (self.zoom / q.z))
    }
}

/// Caméra active d'une comp au temps `comp_t` : la plus haute caméra visible et dans sa durée
/// (`world` : matrices monde de [`world_matrices`]).
pub fn active_camera(comp: &Composition, comp_t: f64, world: &[DMat4]) -> CameraView {
    let tempo = comp.tempo.as_ref();
    for (layer, m) in comp.layers.iter().zip(world) {
        let LayerKind::Camera(cam) = &layer.kind else {
            continue;
        };
        if !layer.switches.visible || !layer.is_active(comp_t, tempo, comp.duration) {
            continue;
        }
        let zoom = value_at(&cam.zoom, layer.local_time(comp_t, tempo), tempo);
        return CameraView {
            view: m.inverse(),
            zoom: zoom.max(1e-3),
            center: DVec2::new(f64::from(comp.size.0) / 2.0, f64::from(comp.size.1) / 2.0),
        };
    }
    CameraView::default_for(comp)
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
    world_matrices_with(comp, comp_t, None)
}

/// Comme [`world_matrices`], expressions comprises (`hook`).
pub fn world_matrices_with(
    comp: &Composition,
    comp_t: f64,
    hook: Option<&dyn TransformHook>,
) -> Vec<DMat4> {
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
            let l = &comp.layers[i];
            let local_t = l.local_time(comp_t, tempo);
            let local = match hook.filter(|_| !l.expressions.is_empty()) {
                Some(_) => matrix_of(l, layer_transform(comp, i, comp_t, hook), local_t, tempo),
                None => layer_matrix(l, comp_t, tempo),
            };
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
    use kinetik_core::{Ease, EasingFn, FrameRate, Keyframe, Property};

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
            anchor_z: 0.0,
            position_z: 0.0,
            scale_z: 100.0,
            orientation: DVec3::ZERO,
            rotation_x: 0.0,
            rotation_y: 0.0,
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

    fn three_d(t: Transform) -> Layer {
        let mut l = Layer::new("3d", LayerKind::Null).with_transform(t);
        l.switches.three_d = true;
        l
    }

    #[test]
    fn depth_and_rotations_follow_the_ae_order() {
        // Rotation Y de 90° : +X part vers −Z (règle de la main droite, Z vers le fond).
        let l = three_d(Transform {
            rotation_y: Property::Static(90.0),
            position_z: Property::Static(500.0),
            ..Transform::default()
        });
        let p = layer_matrix(&l, 0.0, None).transform_point3(DVec3::X * 10.0);
        assert!(p.abs_diff_eq(DVec3::new(0.0, 0.0, 490.0), 1e-9), "{p}");
        // Orientation appliquée après les rotations (plus à l'extérieur) : X 90° puis Y 90°.
        let l = three_d(Transform {
            orientation: Property::Static(DVec3::new(90.0, 0.0, 0.0)),
            rotation_y: Property::Static(90.0),
            ..Transform::default()
        });
        let p = layer_matrix(&l, 0.0, None).transform_point3(DVec3::X);
        // Ry(90) : X → −Z ; Rx(90) : −Z → +Y.
        assert!(p.abs_diff_eq(DVec3::Y, 1e-9), "{p}");
        // Calque 2D : les champs 3D sont ignorés.
        let mut flat = l.clone();
        flat.switches.three_d = false;
        assert!(layer_matrix(&flat, 0.0, None).abs_diff_eq(DMat4::IDENTITY, 1e-12));
    }

    #[test]
    fn default_camera_keeps_z0_at_scale_one() {
        let comp = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 1.0);
        let cam = active_camera(&comp, 0.0, &[]);
        let at = |p: DVec3| cam.project(cam.view.transform_point3(p)).unwrap();
        assert!(at(DVec3::new(100.0, 50.0, 0.0)).abs_diff_eq(DVec2::new(100.0, 50.0), 1e-9));
        // Plus loin (Z > 0) : rapproché du centre, d'un facteur zoom / (zoom + z).
        let z = cam.zoom;
        let p = at(DVec3::new(0.0, 540.0, z));
        assert!(p.abs_diff_eq(DVec2::new(480.0, 540.0), 1e-9), "{p}");
        assert!(cam.project(DVec3::new(0.0, 0.0, -1.0)).is_none());
    }

    #[test]
    fn camera_layer_and_point_of_interest() {
        let mut comp = Composition::new("c", (1000, 1000), FrameRate::FPS_30, 1.0);
        let mut cam = Layer::new(
            "caméra",
            LayerKind::Camera(CameraLayer {
                zoom: Property::Static(1000.0),
                point_of_interest: Some(Property::Static(DVec3::new(500.0, 500.0, 0.0))),
            }),
        )
        .with_transform(Transform {
            position: Property::Static(DVec2::new(1500.0, 500.0)),
            position_z: Property::Static(-1000.0),
            ..Transform::default()
        });
        cam.switches.three_d = true;
        comp.layers = vec![cam];
        let w = world_matrices(&comp, 0.0);
        let v = active_camera(&comp, 0.0, &w);
        // Le point d'intérêt est au centre de l'écran.
        let c = v
            .project(v.view.transform_point3(DVec3::new(500.0, 500.0, 0.0)))
            .unwrap();
        assert!(c.abs_diff_eq(DVec2::new(500.0, 500.0), 1e-9), "{c}");
        // Caméra à droite, regardant vers la gauche et le fond : un point à sa gauche dans la
        // scène (x plus petit, même profondeur que la cible) reste à gauche à l'écran.
        let l = v
            .project(v.view.transform_point3(DVec3::new(400.0, 500.0, 0.0)))
            .unwrap();
        assert!(l.x < 500.0 && (l.y - 500.0).abs() < 1e-9, "{l}");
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
