//! Évaluation d'un calque de forme en liste d'opérations de dessin
//! (`docs/after-effects/04-shape-layers.md` §1, règle d'évaluation AE).
//!
//! - Chaque générateur produit un chemin (« slot »).
//! - Un modificateur (Trim Paths) agit sur **tous** les slots listés au-dessus de lui dans son
//!   groupe, sous-groupes compris, dans le repère de son groupe.
//! - Une peinture dessine tous les slots au-dessus d'elle, avec leur géométrie **finale** (après
//!   tous les modificateurs du groupe, même placés plus bas — comportement d'AE et de lottie-web :
//!   Path, Stroke puis Trim Paths donne un trait coupé). Les slots sont réunis en un seul chemin
//!   composé (une zone recouverte deux fois n'est pas remplie deux fois).
//! - L'élément le plus haut est dessiné au-dessus.
//! - L'opacité d'un groupe multiplie celle de ses peintures.

use crate::generators::{self, Polystar};
use crate::geometry::{affine_from_mat4, to_bez_path};
use crate::modifiers;
use crate::trim::{trim_paths, trim_range};
use kinetik_anim::{evaluate_transform, value_at};
use kinetik_core::{
    Color, FillRule, Gradient, GradientKind, LineCap, LineJoin, Property, RepeaterComposite,
    ShapeItem, ShapeLayer, Tempo, TrimMode,
};
use kurbo::{Affine, BezPath, Cap, Join, Point, Stroke, Vec2};
use std::ops::Range;

/// Pinceau, en couleurs **linéaires**, coordonnées dans le repère de l'opération.
#[derive(Debug, Clone, PartialEq)]
pub enum Brush {
    Solid(Color),
    Linear {
        start: Point,
        end: Point,
        stops: Gradient,
    },
    Radial {
        center: Point,
        radius: f64,
        stops: Gradient,
    },
}

/// Remplissage ou trait.
#[derive(Debug, Clone, PartialEq)]
pub enum PaintStyle {
    Fill(FillRule),
    Stroke(Stroke),
}

/// Opération de dessin : `path` et `brush` sont exprimés dans un repère local, placé dans le calque
/// par `transform` (l'épaisseur des traits suit donc l'échelle des groupes, comme AE).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawOp {
    pub transform: Affine,
    pub path: BezPath,
    pub brush: Brush,
    /// Opacité 0–1 (peinture × groupes).
    pub opacity: f64,
    pub style: PaintStyle,
}

struct Slot {
    path: BezPath,
    to_layer: Affine,
}

struct PendingPaint {
    transform: Affine,
    slots: Range<usize>,
    brush: Brush,
    opacity: f64,
    style: PaintStyle,
}

struct Ctx<'a> {
    t: f64,
    tempo: Option<&'a Tempo>,
    slots: Vec<Slot>,
    paints: Vec<PendingPaint>,
}

impl Ctx<'_> {
    fn f(&self, p: &Property<f64>) -> f64 {
        value_at(p, self.t, self.tempo)
    }
    fn v(&self, p: &Property<glam::DVec2>) -> glam::DVec2 {
        value_at(p, self.t, self.tempo)
    }
    fn pt(&self, p: &Property<glam::DVec2>) -> Point {
        let v = self.v(p);
        Point::new(v.x, v.y)
    }
}

fn invertible(a: Affine) -> bool {
    a.determinant().abs() > 1e-12
}

fn stroke_style(
    width: f64,
    cap: LineCap,
    join: LineJoin,
    miter: f64,
    dashes: &[f64],
    offset: f64,
) -> Stroke {
    let mut s = Stroke::new(width)
        .with_caps(match cap {
            LineCap::Butt => Cap::Butt,
            LineCap::Round => Cap::Round,
            LineCap::Square => Cap::Square,
        })
        .with_join(match join {
            LineJoin::Miter => Join::Miter,
            LineJoin::Round => Join::Round,
            LineJoin::Bevel => Join::Bevel,
        })
        .with_miter_limit(miter.max(1.0));
    if dashes.iter().any(|d| *d > 0.0) && dashes.iter().all(|d| *d >= 0.0) {
        s = s.with_dashes(offset, dot_dashes(dashes, cap));
    }
    s
}

/// Longueur donnée aux tirets nuls pour qu'ils restent dessinés (px).
const DOT_DASH: f64 = 1e-3;

/// Motif de tirets prêt pour le traceur. Un tiret de longueur nulle avec terminaison ronde ou
/// carrée dessine un point dans AE (technique classique des pointillés `[0, écart]`) ; kurbo et
/// Vello les ignorent : ils reçoivent une longueur infime, prise sur l'écart suivant pour garder la
/// période. Un motif de longueur impaire est doublé (sémantique SVG, celle d'AE).
fn dot_dashes(dashes: &[f64], cap: LineCap) -> Vec<f64> {
    let mut d = dashes.to_vec();
    if d.len() % 2 == 1 {
        d.extend_from_slice(dashes);
    }
    if cap != LineCap::Butt {
        for i in (0..d.len()).step_by(2) {
            if d[i] < DOT_DASH && d[i + 1] >= DOT_DASH {
                d[i + 1] -= DOT_DASH - d[i];
                d[i] = DOT_DASH;
            }
        }
    }
    d
}

fn gradient_brush(kind: GradientKind, start: Point, end: Point, stops: Gradient) -> Brush {
    match kind {
        GradientKind::Linear => Brush::Linear { start, end, stops },
        GradientKind::Radial => Brush::Radial {
            center: start,
            radius: start.distance(end),
            stops,
        },
    }
}

/// Matrice de la copie d'indice `idx` d'un Repeater (repère du groupe) :
/// `M^⌊idx⌋ · P(fract)`, avec `M = T(position) · T(ancrage) · R · S · T(−ancrage)` et `P` la même
/// transformation partielle (fraction de la position, de la rotation, puissance de l'échelle).
fn repeater_matrix(anchor: Point, position: Vec2, scale: Vec2, rotation: f64, idx: f64) -> Affine {
    let step = |f: f64| {
        Affine::translate(position * f)
            * Affine::translate(anchor.to_vec2())
            * Affine::rotate((rotation * f).to_radians())
            * Affine::scale_non_uniform(
                (scale.x / 100.0).abs().powf(f) * (scale.x / 100.0).signum(),
                (scale.y / 100.0).abs().powf(f) * (scale.y / 100.0).signum(),
            )
            * Affine::translate(-anchor.to_vec2())
    };
    let m = step(1.0);
    let k = idx.floor();
    let f = idx - k;
    let mut out = Affine::IDENTITY;
    let unit = if k >= 0.0 {
        m
    } else if invertible(m) {
        m.inverse()
    } else {
        return Affine::scale(0.0);
    };
    for _ in 0..(k.abs() as usize).min(10_000) {
        out *= unit;
    }
    if f > 0.0 { out * step(f) } else { out }
}

fn walk(items: &[ShapeItem], acc: Affine, opacity: f64, ctx: &mut Ctx<'_>) {
    let scope = ctx.slots.len();
    let paint_scope = ctx.paints.len();
    // Applique `f` à chaque chemin au-dessus (repère du groupe).
    let modify = |ctx: &mut Ctx<'_>, f: &dyn Fn(BezPath, usize) -> BezPath| {
        if !invertible(acc) {
            return;
        }
        let to_group = acc.inverse();
        for (k, slot) in ctx.slots[scope..].iter_mut().enumerate() {
            let local = (to_group * slot.to_layer) * std::mem::take(&mut slot.path);
            *slot = Slot {
                path: f(local, k),
                to_layer: acc,
            };
        }
    };
    for item in items {
        let paint =
            |ctx: &Ctx<'_>, brush: Brush, op: &Property<f64>, style: PaintStyle| PendingPaint {
                transform: acc,
                slots: scope..ctx.slots.len(),
                brush,
                opacity: opacity * (ctx.f(op) / 100.0).clamp(0.0, 1.0),
                style,
            };
        match item {
            ShapeItem::Group(g) => {
                let e = evaluate_transform(&g.transform, ctx.t, ctx.tempo);
                let local = acc * affine_from_mat4(e.matrix());
                walk(
                    &g.items,
                    local,
                    opacity * (e.opacity / 100.0).clamp(0.0, 1.0),
                    ctx,
                );
            }
            ShapeItem::Rect {
                size,
                position,
                roundness,
                reversed,
            } => {
                let p = generators::rect(ctx.v(size), ctx.v(position), ctx.f(roundness), *reversed);
                ctx.slots.push(Slot {
                    path: to_bez_path(&p),
                    to_layer: acc,
                });
            }
            ShapeItem::Ellipse {
                size,
                position,
                reversed,
            } => {
                let p = generators::ellipse(ctx.v(size), ctx.v(position), *reversed);
                ctx.slots.push(Slot {
                    path: to_bez_path(&p),
                    to_layer: acc,
                });
            }
            ShapeItem::Polystar {
                kind,
                points,
                position,
                rotation,
                outer_radius,
                inner_radius,
                outer_roundness,
                inner_roundness,
                reversed,
            } => {
                let s = Polystar {
                    kind: *kind,
                    points: ctx.f(points),
                    center: ctx.v(position),
                    rotation: ctx.f(rotation),
                    outer_radius: ctx.f(outer_radius),
                    inner_radius: ctx.f(inner_radius),
                    outer_roundness: ctx.f(outer_roundness),
                    inner_roundness: ctx.f(inner_roundness),
                };
                let p = generators::polystar(&s, *reversed);
                ctx.slots.push(Slot {
                    path: to_bez_path(&p),
                    to_layer: acc,
                });
            }
            ShapeItem::Path { path } => {
                let p = value_at(path, ctx.t, ctx.tempo);
                ctx.slots.push(Slot {
                    path: to_bez_path(&p),
                    to_layer: acc,
                });
            }
            ShapeItem::TrimPaths {
                start,
                end,
                offset,
                mode,
            } => {
                if !invertible(acc) {
                    continue;
                }
                let range = trim_range(ctx.f(start), ctx.f(end), ctx.f(offset));
                let to_group = acc.inverse();
                let local: Vec<BezPath> = ctx.slots[scope..]
                    .iter()
                    .map(|s| (to_group * s.to_layer) * s.path.clone())
                    .collect();
                let trimmed = trim_paths(&local, &range, *mode == TrimMode::Individual);
                for (slot, path) in ctx.slots[scope..].iter_mut().zip(trimmed) {
                    *slot = Slot {
                        path,
                        to_layer: acc,
                    };
                }
            }
            ShapeItem::Repeater {
                copies,
                offset,
                composite,
                anchor,
                position,
                scale,
                rotation,
                start_opacity,
                end_opacity,
            } => {
                if !invertible(acc) {
                    continue;
                }
                let n = ctx.f(copies).round().clamp(0.0, 10_000.0) as usize;
                let off = ctx.f(offset);
                let (a, p, sc, r) = (
                    ctx.pt(anchor),
                    ctx.v(position),
                    ctx.v(scale),
                    ctx.f(rotation),
                );
                let (so, eo) = (ctx.f(start_opacity) / 100.0, ctx.f(end_opacity) / 100.0);
                let base_slots: Vec<Slot> = ctx.slots.drain(scope..).collect();
                let base_paints: Vec<PendingPaint> = ctx.paints.drain(paint_scope..).collect();
                let to_group = acc.inverse();
                let mut per_copy: Vec<Vec<PendingPaint>> = Vec::with_capacity(n);
                for k in 0..n {
                    let m = repeater_matrix(
                        a,
                        Vec2::new(p.x, p.y),
                        Vec2::new(sc.x, sc.y),
                        r,
                        k as f64 + off,
                    );
                    let w = acc * m * to_group;
                    let start = ctx.slots.len();
                    for sl in &base_slots {
                        ctx.slots.push(Slot {
                            path: sl.path.clone(),
                            to_layer: w * sl.to_layer,
                        });
                    }
                    let op = if n > 1 {
                        so + (eo - so) * k as f64 / (n - 1) as f64
                    } else {
                        so
                    }
                    .clamp(0.0, 1.0);
                    per_copy.push(
                        base_paints
                            .iter()
                            .map(|pp| PendingPaint {
                                transform: w * pp.transform,
                                slots: pp.slots.start - scope + start..pp.slots.end - scope + start,
                                brush: pp.brush.clone(),
                                opacity: pp.opacity * op,
                                style: pp.style.clone(),
                            })
                            .collect(),
                    );
                }
                // Une peinture ajoutée plus tôt est dessinée au-dessus : « Below » met la
                // première copie au-dessus, « Above » la dernière.
                if *composite == RepeaterComposite::Above {
                    per_copy.reverse();
                }
                ctx.paints.extend(per_copy.into_iter().flatten());
            }
            ShapeItem::OffsetPaths {
                amount,
                join,
                miter_limit,
            } => {
                let (d, m) = (ctx.f(amount), ctx.f(miter_limit));
                modify(ctx, &|p, _| modifiers::offset(&p, d, *join, m));
            }
            ShapeItem::RoundCorners { radius } => {
                let r = ctx.f(radius);
                modify(ctx, &|p, _| modifiers::round_corners(&p, r));
            }
            ShapeItem::ZigZag {
                size,
                ridges,
                smooth,
            } => {
                let (sz, rg) = (ctx.f(size), ctx.f(ridges));
                modify(ctx, &|p, _| modifiers::zig_zag(&p, sz, rg, *smooth));
            }
            ShapeItem::PuckerBloat { amount } => {
                let a = ctx.f(amount);
                modify(ctx, &|p, _| modifiers::pucker_bloat(&p, a));
            }
            ShapeItem::Twist { angle, center } => {
                let (a, c) = (ctx.f(angle), ctx.pt(center));
                modify(ctx, &|p, _| modifiers::twist(&p, a, c));
            }
            ShapeItem::WigglePaths {
                size,
                detail,
                speed,
                correlation,
                temporal_phase,
                spatial_phase,
                seed,
                smooth,
            } => {
                let w = modifiers::Wiggle {
                    size: ctx.f(size),
                    detail: ctx.f(detail),
                    speed: ctx.f(speed),
                    correlation: (ctx.f(correlation) / 100.0).clamp(0.0, 1.0),
                    temporal_phase: ctx.f(temporal_phase),
                    spatial_phase: ctx.f(spatial_phase),
                    seed: *seed,
                    smooth: *smooth,
                };
                let t = ctx.t;
                modify(ctx, &|p, k| {
                    let w = modifiers::Wiggle {
                        seed: w.seed.wrapping_add(k as u32 * 7919),
                        ..w
                    };
                    modifiers::wiggle(&p, &w, t)
                });
            }
            ShapeItem::MergePaths { mode } => {
                if !invertible(acc) || ctx.slots.len() <= scope {
                    continue;
                }
                let to_group = acc.inverse();
                let local: Vec<BezPath> = ctx.slots[scope..]
                    .iter()
                    .map(|s| (to_group * s.to_layer) * s.path.clone())
                    .collect();
                let merged = modifiers::merge(&local, *mode);
                // Un seul chemin résultant ; les autres places restent vides (les peintures
                // au-dessus gardent leurs plages).
                for (k, slot) in ctx.slots[scope..].iter_mut().enumerate() {
                    *slot = Slot {
                        path: if k == 0 {
                            merged.clone()
                        } else {
                            BezPath::new()
                        },
                        to_layer: acc,
                    };
                }
            }
            ShapeItem::Fill {
                color,
                opacity: op,
                rule,
            } => {
                let brush = Brush::Solid(value_at(color, ctx.t, ctx.tempo));
                let p = paint(ctx, brush, op, PaintStyle::Fill(*rule));
                ctx.paints.push(p);
            }
            ShapeItem::GradientFill {
                kind,
                start,
                end,
                stops,
                opacity: op,
                rule,
            } => {
                let brush = gradient_brush(
                    *kind,
                    ctx.pt(start),
                    ctx.pt(end),
                    value_at(stops, ctx.t, ctx.tempo),
                );
                let p = paint(ctx, brush, op, PaintStyle::Fill(*rule));
                ctx.paints.push(p);
            }
            ShapeItem::Stroke {
                color,
                opacity: op,
                width,
                cap,
                join,
                miter_limit,
                dashes,
                dash_offset,
            } => {
                let w = ctx.f(width);
                if w <= 0.0 {
                    continue;
                }
                let d: Vec<f64> = dashes.iter().map(|x| ctx.f(x)).collect();
                let style =
                    stroke_style(w, *cap, *join, ctx.f(miter_limit), &d, ctx.f(dash_offset));
                let brush = Brush::Solid(value_at(color, ctx.t, ctx.tempo));
                let p = paint(ctx, brush, op, PaintStyle::Stroke(style));
                ctx.paints.push(p);
            }
            ShapeItem::GradientStroke {
                kind,
                start,
                end,
                stops,
                opacity: op,
                width,
                cap,
                join,
                miter_limit,
                dashes,
                dash_offset,
            } => {
                let w = ctx.f(width);
                if w <= 0.0 {
                    continue;
                }
                let d: Vec<f64> = dashes.iter().map(|x| ctx.f(x)).collect();
                let style =
                    stroke_style(w, *cap, *join, ctx.f(miter_limit), &d, ctx.f(dash_offset));
                let brush = gradient_brush(
                    *kind,
                    ctx.pt(start),
                    ctx.pt(end),
                    value_at(stops, ctx.t, ctx.tempo),
                );
                let p = paint(ctx, brush, op, PaintStyle::Stroke(style));
                ctx.paints.push(p);
            }
        }
    }
}

/// Opérations de dessin d'un calque de forme à l'instant local `t`, **dans l'ordre de dessin**
/// (la première est dessinée en premier, donc en dessous).
pub fn evaluate_shape(layer: &ShapeLayer, t: f64, tempo: Option<&Tempo>) -> Vec<DrawOp> {
    let mut ctx = Ctx {
        t,
        tempo,
        slots: Vec::new(),
        paints: Vec::new(),
    };
    // Les groupes de premier niveau sont des groupes ordinaires d'un contenu racine.
    let root: Vec<ShapeItem> = layer.groups.iter().cloned().map(ShapeItem::Group).collect();
    walk(&root, Affine::IDENTITY, 1.0, &mut ctx);

    let mut ops = Vec::with_capacity(ctx.paints.len());
    for p in ctx.paints.into_iter().rev() {
        if p.opacity <= 0.0 || !invertible(p.transform) {
            continue;
        }
        let to_paint = p.transform.inverse();
        let mut path = BezPath::new();
        for slot in &ctx.slots[p.slots.clone()] {
            let local = (to_paint * slot.to_layer) * slot.path.clone();
            for el in local.elements() {
                path.push(*el);
            }
        }
        if path.elements().is_empty() {
            continue;
        }
        ops.push(DrawOp {
            transform: p.transform,
            path,
            brush: p.brush,
            opacity: p.opacity,
            style: p.style,
        });
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trim::path_length;
    use glam::DVec2;
    use kinetik_core::{Keyframe, Path, ShapeGroup, Transform};
    use kurbo::Shape;

    fn shape(groups: Vec<ShapeGroup>) -> ShapeLayer {
        ShapeLayer { groups }
    }

    fn line_path() -> ShapeItem {
        ShapeItem::Path {
            path: Path::polyline([DVec2::ZERO, DVec2::new(100.0, 0.0)], false).into(),
        }
    }

    const RED: Color = Color::linear(1.0, 0.0, 0.0, 1.0);
    const BLUE: Color = Color::linear(0.0, 0.0, 1.0, 1.0);

    #[test]
    fn repeater_copies_paths_and_paints() {
        // Rectangle rempli, 3 copies décalées de 20 px, opacité 100 % → 40 %.
        let layer = shape(vec![ShapeGroup::new(vec![
            ShapeItem::rect(DVec2::new(10.0, 10.0), DVec2::ZERO, 0.0),
            ShapeItem::fill(RED),
            ShapeItem::Repeater {
                copies: 3.0.into(),
                offset: 0.0.into(),
                composite: RepeaterComposite::Below,
                anchor: DVec2::ZERO.into(),
                position: DVec2::new(20.0, 0.0).into(),
                scale: DVec2::splat(100.0).into(),
                rotation: 0.0.into(),
                start_opacity: 100.0.into(),
                end_opacity: 40.0.into(),
            },
        ])]);
        let ops = evaluate_shape(&layer, 0.0, None);
        assert_eq!(ops.len(), 3);
        // « Below » : la première copie est au-dessus, donc dessinée en dernier.
        let xs: Vec<f64> = ops
            .iter()
            .map(|o| {
                o.transform
                    .transform_rect_bbox(o.path.bounding_box())
                    .center()
                    .x
            })
            .collect();
        assert_eq!(xs, vec![40.0, 20.0, 0.0]);
        let ops_op: Vec<f64> = ops.iter().map(|o| o.opacity).collect();
        assert!((ops_op[0] - 0.4).abs() < 1e-9 && (ops_op[2] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn repeater_powers_rotate_the_offset() {
        // Rotation 90° par copie autour de l'origine : la copie 2 est à l'opposé.
        let m = repeater_matrix(
            Point::ZERO,
            Vec2::new(10.0, 0.0),
            Vec2::new(100.0, 100.0),
            90.0,
            2.0,
        );
        let p = m * Point::new(1.0, 0.0);
        // M(p) = R90·p + (10, 0) ; M²(1,0) = R90(R90(1,0) + (10,0)) + (10,0) = (−1, 10) + (10, 0).
        assert!((p - Point::new(9.0, 10.0)).hypot() < 1e-9, "{p:?}");
        // Offset fractionnaire : la moitié de la transformation.
        let h = repeater_matrix(
            Point::ZERO,
            Vec2::new(10.0, 0.0),
            Vec2::new(400.0, 100.0),
            0.0,
            0.5,
        );
        assert!((h * Point::new(1.0, 0.0) - Point::new(7.0, 0.0)).hypot() < 1e-9);
    }

    #[test]
    fn upper_paints_are_drawn_last() {
        let s = shape(vec![ShapeGroup::new(vec![
            ShapeItem::rect(DVec2::splat(10.0), DVec2::ZERO, 0.0),
            ShapeItem::stroke(RED, 2.0),
            ShapeItem::fill(BLUE),
        ])]);
        let ops = evaluate_shape(&s, 0.0, None);
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0].brush, Brush::Solid(BLUE)); // fill dessous
        assert_eq!(ops[1].brush, Brush::Solid(RED)); // stroke dessus
        assert!(matches!(ops[1].style, PaintStyle::Stroke(ref st) if st.width == 2.0));
    }

    #[test]
    fn paints_only_see_paths_above_them() {
        let s = shape(vec![ShapeGroup::new(vec![
            ShapeItem::rect(DVec2::splat(10.0), DVec2::ZERO, 0.0),
            ShapeItem::fill(RED),
            ShapeItem::ellipse(DVec2::splat(50.0), DVec2::ZERO),
            ShapeItem::fill(BLUE),
        ])]);
        let ops = evaluate_shape(&s, 0.0, None);
        let area = |o: &DrawOp| o.path.area().abs();
        assert_eq!(ops[1].brush, Brush::Solid(RED));
        assert!((area(&ops[1]) - 100.0).abs() < 1e-9); // seulement le rectangle
        assert!(area(&ops[0]) > 100.0); // rectangle + ellipse
    }

    #[test]
    fn trim_below_stroke_still_trims_it() {
        // Ordre AE par défaut : Path, Stroke, Trim Paths → le trait est coupé.
        let s = shape(vec![ShapeGroup::new(vec![
            line_path(),
            ShapeItem::stroke(RED, 4.0),
            ShapeItem::trim(0.0, 25.0, 0.0),
        ])]);
        let ops = evaluate_shape(&s, 0.0, None);
        assert!((path_length(&ops[0].path) - 25.0).abs() < 1e-9);
    }

    #[test]
    fn trim_animation_draws_on() {
        let trim = ShapeItem::TrimPaths {
            start: 0.0.into(),
            end: Property::Animated(vec![Keyframe::at(0.0, 0.0), Keyframe::at(1.0, 100.0)]),
            offset: 0.0.into(),
            mode: TrimMode::Simultaneous,
        };
        let s = shape(vec![ShapeGroup::new(vec![
            line_path(),
            trim,
            ShapeItem::stroke(RED, 4.0),
        ])]);
        assert!(evaluate_shape(&s, 0.0, None).is_empty()); // 0 % : rien
        let half = evaluate_shape(&s, 0.5, None);
        assert!((path_length(&half[0].path) - 50.0).abs() < 1e-9);
        let full = evaluate_shape(&s, 1.0, None);
        assert!((path_length(&full[0].path) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn group_transform_and_opacity() {
        let mut g = ShapeGroup::new(vec![
            ShapeItem::rect(DVec2::splat(10.0), DVec2::ZERO, 0.0),
            ShapeItem::fill(RED),
        ]);
        g.transform = Transform {
            position: DVec2::new(100.0, 50.0).into(),
            scale: DVec2::splat(200.0).into(),
            opacity: 50.0.into(),
            ..Transform::default()
        };
        let mut outer = ShapeGroup::new(vec![ShapeItem::Group(g)]);
        outer.transform.opacity = 50.0.into();
        let ops = evaluate_shape(&shape(vec![outer]), 0.0, None);
        assert_eq!(ops.len(), 1);
        assert!((ops[0].opacity - 0.25).abs() < 1e-12);
        let bb = (ops[0].transform * ops[0].path.clone()).bounding_box();
        assert_eq!((bb.x0, bb.y0, bb.x1, bb.y1), (90.0, 40.0, 110.0, 60.0));
    }

    #[test]
    fn parent_paint_uses_child_group_paths_in_parent_space() {
        let mut child =
            ShapeGroup::new(vec![ShapeItem::rect(DVec2::splat(10.0), DVec2::ZERO, 0.0)]);
        child.transform.position = DVec2::new(30.0, 0.0).into();
        let s = shape(vec![ShapeGroup::new(vec![
            ShapeItem::Group(child),
            ShapeItem::fill(RED),
        ])]);
        let ops = evaluate_shape(&s, 0.0, None);
        assert_eq!(ops[0].transform, Affine::IDENTITY);
        let bb = ops[0].path.bounding_box();
        assert_eq!((bb.x0, bb.x1), (25.0, 35.0));
    }

    #[test]
    fn zero_length_dashes_become_dots() {
        assert_eq!(
            dot_dashes(&[0.0, 18.0], LineCap::Round),
            [DOT_DASH, 18.0 - DOT_DASH]
        );
        assert_eq!(dot_dashes(&[0.0, 18.0], LineCap::Butt), [0.0, 18.0]);
        assert_eq!(
            dot_dashes(&[5.0, 2.0, 0.0], LineCap::Square),
            [5.0, 2.0, DOT_DASH, 5.0 - DOT_DASH, 2.0, 0.0]
        );
        let period: f64 = dot_dashes(&[0.0, 7.0, 3.0, 1.0], LineCap::Round)
            .iter()
            .sum();
        assert!((period - 11.0).abs() < 1e-12);
    }

    #[test]
    fn stroke_width_follows_group_scale_and_dashes() {
        let mut g = ShapeGroup::new(vec![
            line_path(),
            ShapeItem::Stroke {
                color: RED.into(),
                opacity: 100.0.into(),
                width: 3.0.into(),
                cap: LineCap::Round,
                join: LineJoin::Bevel,
                miter_limit: 4.0.into(),
                dashes: vec![6.0.into(), 2.0.into()],
                dash_offset: 1.0.into(),
            },
        ]);
        g.transform.scale = DVec2::splat(300.0).into();
        let ops = evaluate_shape(&shape(vec![g]), 0.0, None);
        let PaintStyle::Stroke(st) = &ops[0].style else {
            panic!()
        };
        assert_eq!(st.width, 3.0); // la mise à l'échelle passe par transform
        assert_eq!(ops[0].transform.as_coeffs()[0], 3.0);
        assert_eq!(st.dash_pattern.as_slice(), [6.0, 2.0]);
        assert_eq!(st.dash_offset, 1.0);
        assert_eq!((st.start_cap, st.join), (Cap::Round, Join::Bevel));
    }

    #[test]
    fn gradients_and_invisible_paints() {
        let s = shape(vec![ShapeGroup::new(vec![
            ShapeItem::ellipse(DVec2::splat(10.0), DVec2::ZERO),
            ShapeItem::GradientFill {
                kind: GradientKind::Radial,
                start: DVec2::new(1.0, 2.0).into(),
                end: DVec2::new(4.0, 6.0).into(),
                stops: Gradient::default().into(),
                opacity: 100.0.into(),
                rule: FillRule::EvenOdd,
            },
            ShapeItem::Fill {
                color: RED.into(),
                opacity: 0.0.into(),
                rule: FillRule::NonZero,
            },
            ShapeItem::stroke(RED, 0.0),
        ])]);
        let ops = evaluate_shape(&s, 0.0, None);
        assert_eq!(ops.len(), 1);
        assert!(
            matches!(&ops[0].brush, Brush::Radial { radius, .. } if (*radius - 5.0).abs() < 1e-12)
        );
        assert_eq!(ops[0].style, PaintStyle::Fill(FillRule::EvenOdd));
    }

    #[test]
    fn modifier_in_parent_applies_to_child_group_paths() {
        let child = ShapeGroup::new(vec![line_path(), ShapeItem::stroke(RED, 1.0)]);
        let s = shape(vec![ShapeGroup::new(vec![
            ShapeItem::Group(child),
            ShapeItem::trim(0.0, 10.0, 0.0),
        ])]);
        let ops = evaluate_shape(&s, 0.0, None);
        assert!((path_length(&ops[0].path) - 10.0).abs() < 1e-9);
    }
}
