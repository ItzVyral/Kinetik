//! Construction de la scène Vello d'une composition à l'instant `t` : fonction **pure** du projet
//! et du temps (aucun état de lecture), cf. `CLAUDE.md` (déterminisme).
//!
//! Espace de composition : les couleurs du modèle sont linéaires ; elles sont converties en sRGB à
//! l'entrée de Vello, qui fusionne en sRGB — le comportement par défaut d'After Effects (« blend
//! colors using 1.0 gamma » désactivé) et des navigateurs, donc de la vidéo de référence. Une
//! option de fusion linéaire viendra avec les effets (phase 8).

use crate::canvas::Canvas;
use crate::project::{Plane, Projected, Projection, depth_order};
use crate::text::{TextCtx, draw_text};
use kinetik_anim::{active_camera, evaluate_transform, world_matrices, world_matrices_with};
use kinetik_core::{
    BlendMode, BlurDimensions, Color, Composition, EchoOperator, Effect, FillRule, FrameBlend,
    Gradient, Layer, LayerKind, LineJoin, Mask, MaskMode, MatteMode, Project, Tempo,
};
use kinetik_shapes::{Brush, DrawOp, PaintStyle, affine_from_mat4, evaluate_shape};
use kinetik_text::FontDb;
use vello::Scene;
use vello::kurbo::{Affine, Rect};
use vello::peniko::{self, BlendMode as PenikoBlend, Compose, Fill, Mix};

/// Profondeur maximale d'imbrication de précompositions (protège des cycles).
pub const MAX_PRECOMP_DEPTH: u32 = 16;

/// Couleur linéaire → couleur Vello (sRGB), alpha multiplié par `opacity`.
pub fn to_peniko(c: Color, opacity: f64) -> peniko::Color {
    let [r, g, b, a] = c.to_srgb();
    let a = (f64::from(a) * opacity).clamp(0.0, 1.0) as f32;
    peniko::Color::new([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), a])
}

fn gradient_stops(g: &Gradient, opacity: f64) -> Vec<(f32, peniko::Color)> {
    g.0.iter()
        .map(|(o, c)| (*o as f32, to_peniko(*c, opacity)))
        .collect()
}

fn blend_mode(b: BlendMode) -> PenikoBlend {
    let mix = match b {
        BlendMode::Normal | BlendMode::Add => Mix::Normal,
        BlendMode::Darken => Mix::Darken,
        BlendMode::Multiply => Mix::Multiply,
        BlendMode::ColorBurn => Mix::ColorBurn,
        BlendMode::Lighten => Mix::Lighten,
        BlendMode::Screen => Mix::Screen,
        BlendMode::ColorDodge => Mix::ColorDodge,
        BlendMode::Overlay => Mix::Overlay,
        BlendMode::SoftLight => Mix::SoftLight,
        BlendMode::HardLight => Mix::HardLight,
        BlendMode::Difference => Mix::Difference,
        BlendMode::Exclusion => Mix::Exclusion,
        BlendMode::Hue => Mix::Hue,
        BlendMode::Saturation => Mix::Saturation,
        BlendMode::Color => Mix::Color,
        BlendMode::Luminosity => Mix::Luminosity,
        // Stencil / Silhouette : composition seule ; modes calculés sur le GPU (`gpu_blend`) :
        // le calque y arrive déjà fusionné.
        BlendMode::StencilAlpha
        | BlendMode::StencilLuma
        | BlendMode::SilhouetteAlpha
        | BlendMode::SilhouetteLuma
        | BlendMode::LinearBurn
        | BlendMode::LinearDodge
        | BlendMode::VividLight
        | BlendMode::LinearLight
        | BlendMode::PinLight
        | BlendMode::HardMix
        | BlendMode::Subtract
        | BlendMode::Divide
        | BlendMode::DarkerColor
        | BlendMode::LighterColor
        | BlendMode::Dissolve => Mix::Normal,
    };
    let compose = match b {
        BlendMode::Add => Compose::Plus,
        // Le calque découpe (Stencil) ou perce (Silhouette) tout ce qui est dessous.
        BlendMode::StencilAlpha | BlendMode::StencilLuma => Compose::DestIn,
        BlendMode::SilhouetteAlpha | BlendMode::SilhouetteLuma => Compose::DestOut,
        _ => Compose::SrcOver,
    };
    PenikoBlend::new(mix, compose)
}

fn fill_rule(r: FillRule) -> Fill {
    match r {
        FillRule::NonZero => Fill::NonZero,
        FillRule::EvenOdd => Fill::EvenOdd,
    }
}

fn draw_op(scene: &mut dyn Canvas, layer_affine: Affine, op: &DrawOp) {
    let transform = layer_affine * op.transform;
    let brush: peniko::Brush = match &op.brush {
        Brush::Solid(c) => to_peniko(*c, op.opacity).into(),
        Brush::Linear { start, end, stops } => peniko::Gradient::new_linear(*start, *end)
            .with_stops(gradient_stops(stops, op.opacity).as_slice())
            .into(),
        Brush::Radial {
            center,
            radius,
            stops,
        } => peniko::Gradient::new_radial(*center, *radius as f32)
            .with_stops(gradient_stops(stops, op.opacity).as_slice())
            .into(),
    };
    match &op.style {
        PaintStyle::Fill(rule) => scene.fill(fill_rule(*rule), transform, &brush, None, &op.path),
        PaintStyle::Stroke(stroke) => scene.stroke(stroke, transform, &brush, None, &op.path),
    }
}

fn compose(c: Compose) -> PenikoBlend {
    PenikoBlend::new(Mix::Normal, c)
}

/// Applique les masques actifs au contenu déjà dessiné dans la couche isolée courante :
/// leur couverture combinée (modes, inversion, opacité, expansion, contour progressif) est
/// composée en `DestIn` (`01-concepts-fondamentaux.md` §5). Lighten, Darken et Difference
/// sont l'union, l'intersection et le ou exclusif des couvertures (exacts pour des masques
/// opaques). Un contour progressif floute la couverture du masque hors écran (sauf dans un
/// plan projeté).
#[allow(clippy::too_many_arguments, reason = "contexte de rendu d'une comp")]
fn apply_masks(
    scene: &mut dyn Canvas,
    masks: &[Mask],
    t: f64,
    tempo: Option<&Tempo>,
    layer_affine: Affine,
    base: Affine,
    bounds: &Rect,
    ctx: &mut TextCtx<'_>,
) {
    let white = peniko::Color::WHITE;
    let projective = scene.is_projective();
    scene.push_layer(compose(Compose::DestIn), 1.0, base, bounds);
    if kinetik_core::mask::starts_full(masks) {
        scene.fill(Fill::NonZero, base, white, None, bounds);
    }
    let det = |a: Affine| {
        let c = a.as_coeffs();
        (c[0] * c[3] - c[1] * c[2]).abs().sqrt()
    };
    for m in masks.iter().filter(|m| m.mode != MaskMode::None) {
        let op = (kinetik_anim::value_at(&m.opacity, t, tempo) / 100.0).clamp(0.0, 1.0) as f32;
        let mut path = kinetik_shapes::to_bez_path(&kinetik_anim::value_at(&m.path, t, tempo));
        let expansion = kinetik_anim::value_at(&m.expansion, t, tempo);
        if expansion != 0.0 {
            path = kinetik_shapes::modifiers::offset(&path, expansion, LineJoin::Round, 4.0);
        }
        let mode = match m.mode {
            MaskMode::Add | MaskMode::Lighten | MaskMode::None => Compose::SrcOver,
            MaskMode::Subtract => Compose::DestOut,
            MaskMode::Intersect | MaskMode::Darken => Compose::DestIn,
            MaskMode::Difference => Compose::Xor,
        };
        let feather = kinetik_anim::value_at(&m.feather, t, tempo);
        let sigma = (
            feather.x.max(0.0) / 2.0 * det(layer_affine),
            feather.y.max(0.0) / 2.0 * det(layer_affine),
        );
        scene.push_layer(compose(mode), op, base, bounds);
        if (sigma.0 > 0.1 || sigma.1 > 0.1) && !projective {
            if let Some(off) = feathered_mask(&path, m.inverted, layer_affine, base, bounds, sigma)
            {
                let at = Affine::translate((f64::from(off.x), f64::from(off.y)));
                scene.draw_image(&off.image, at);
                ctx.offscreen.push(off);
            }
        } else if m.inverted {
            scene.fill(Fill::NonZero, base, white, None, bounds);
            scene.push_layer(compose(Compose::DestOut), 1.0, base, bounds);
            scene.fill(Fill::NonZero, layer_affine, white, None, &path);
            scene.pop_layer();
        } else {
            scene.fill(Fill::NonZero, layer_affine, white, None, &path);
        }
        scene.pop_layer();
    }
    scene.pop_layer();
}

/// Couverture d'un masque à contour progressif : rendue hors écran (repère du canevas) et
/// floutée sur le GPU.
fn feathered_mask(
    path: &vello::kurbo::BezPath,
    inverted: bool,
    layer_affine: Affine,
    base: Affine,
    bounds: &Rect,
    sigma: (f64, f64),
) -> Option<Offscreen> {
    use vello::kurbo::Shape as _;
    let (mx, my) = (3.0 * sigma.0 + 2.0, 3.0 * sigma.1 + 2.0);
    let limit = base.transform_rect_bbox(*bounds);
    let area = if inverted {
        limit
    } else {
        layer_affine.transform_rect_bbox(path.bounding_box())
    };
    let zone = area.inflate(mx, my).intersect(limit.inflate(mx, my));
    if zone.width() < 1.0 || zone.height() < 1.0 {
        return None;
    }
    let (x0, y0) = (zone.x0.floor(), zone.y0.floor());
    let (width, height) = ((zone.x1.ceil() - x0) as u32, (zone.y1.ceil() - y0) as u32);
    let shift = Affine::translate((-x0, -y0));
    let white = peniko::Color::WHITE;
    let mut sub = Scene::new();
    if inverted {
        // Hors de la comp, le masque inversé couvre tout : marge comprise.
        let full = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        sub.fill(Fill::NonZero, Affine::IDENTITY, white, None, &full);
        sub.push_layer(
            Fill::NonZero,
            compose(Compose::DestOut),
            1.0,
            Affine::IDENTITY,
            &full,
        );
        sub.fill(Fill::NonZero, shift * layer_affine, white, None, path);
        sub.pop_layer();
    } else {
        sub.fill(Fill::NonZero, shift * layer_affine, white, None, path);
    }
    Some(Offscreen {
        scene: sub,
        x: x0 as i32,
        y: y0 as i32,
        width,
        height,
        sigma,
        image: Offscreen::placeholder(width, height),
        paint: None,
        luma: None,
        blend: None,
        passes: Vec::new(),
    })
}

fn comp_rect(comp: &Composition) -> Rect {
    Rect::new(0.0, 0.0, f64::from(comp.size.0), f64::from(comp.size.1))
}

fn layer_is_drawn(layer: &Layer, comp: &Composition, t: f64, any_solo: bool) -> bool {
    layer.switches.visible
        && (!any_solo || layer.switches.solo)
        && layer.is_active(t, comp.tempo.as_ref(), comp.duration)
        && matches!(
            layer.kind,
            LayerKind::Solid(_)
                | LayerKind::Shape(_)
                | LayerKind::Text(_)
                | LayerKind::Comp(_)
                | LayerKind::Footage(_)
                | LayerKind::Adjustment
                | LayerKind::Particles(_)
        )
}

/// Indice d'un mode de fusion calculé sur le GPU (`blend.wgsl`), absent si Vello le fait.
fn gpu_blend(b: BlendMode) -> Option<u32> {
    Some(match b {
        BlendMode::LinearBurn => 0,
        BlendMode::LinearDodge => 1,
        BlendMode::VividLight => 2,
        BlendMode::LinearLight => 3,
        BlendMode::PinLight => 4,
        BlendMode::HardMix => 5,
        BlendMode::Subtract => 6,
        BlendMode::Divide => 7,
        BlendMode::DarkerColor => 8,
        BlendMode::LighterColor => 9,
        BlendMode::Dissolve => 10,
        _ => return None,
    })
}

/// Calque à dessiner : son repère et son éventuel cache de piste.
#[derive(Clone, Copy)]
struct Entry<'a> {
    index: usize,
    layer: &'a Layer,
    space: Space,
    matte: Option<(&'a Layer, Space, bool, MatteMode)>,
}

impl Entry<'_> {
    /// Même calque, repère décalé dans le canevas (rendu hors écran).
    fn shifted(self, shift: Affine) -> Self {
        let s = |sp: Space| match sp {
            Space::Flat(a) => Space::Flat(shift * a),
            p @ Space::Projected(_) => p,
        };
        Self {
            space: s(self.space),
            matte: self.matte.map(|(l, sp, a, m)| (l, s(sp), a, m)),
            ..self
        }
    }
}

/// Dessine `comp` à l'instant `t`. Motion blur : les calques dont le switch est actif sont
/// évalués à `t + delta` (sous-image dans la fenêtre d'obturation), les autres à `t`. `bg` : fond
/// à dessiner sous les calques (comp racine).
#[allow(clippy::too_many_arguments, reason = "contexte de rendu d'une comp")]
fn build_comp(
    project: &Project,
    comp: &Composition,
    t: f64,
    delta: f64,
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
    base: Affine,
    depth: u32,
) {
    let blurs = |l: &Layer| delta != 0.0 && l.switches.motion_blur;
    let world_now = world_matrices_with(comp, t, ctx.hook);
    let world_later = if comp.layers.iter().any(blurs) {
        world_matrices_with(comp, t + delta, ctx.hook)
    } else {
        world_now.clone()
    };
    let world = |i: usize| {
        if blurs(&comp.layers[i]) {
            world_later[i]
        } else {
            world_now[i]
        }
    };
    let any_solo = comp.layers.iter().any(|l| l.switches.solo);
    let bounds = comp_rect(comp);
    // Cache implicite (calque juste au-dessus d'un calque caché) : pas dessiné lui-même.
    let implicit_matte = |j: usize| {
        comp.layers
            .get(j + 1)
            .and_then(|l| l.matte)
            .is_some_and(|m| m.layer.is_none())
    };
    // layers[0] est au-dessus : on dessine du dernier au premier.
    let drawn: Vec<usize> = (0..comp.layers.len())
        .rev()
        .filter(|&i| layer_is_drawn(&comp.layers[i], comp, t, any_solo) && !implicit_matte(i))
        .collect();
    let three_d = comp.layers.iter().any(|l| l.switches.three_d);
    let camera_now = three_d.then(|| active_camera(comp, t, &world_now));
    let camera_later = three_d.then(|| active_camera(comp, t + delta, &world_later));
    let space_of = |i: usize| {
        let l = &comp.layers[i];
        let cam = if blurs(l) { camera_later } else { camera_now };
        match cam.filter(|_| l.switches.three_d) {
            Some(cam) => Space::Projected(Projection::new(&cam, world(i), bounds)),
            None => Space::Flat(base * affine_from_mat4(world(i))),
        }
    };
    // Cache de piste d'un calque : (calque source, repère, actif à cet instant, mode).
    let matte_of = |i: usize| {
        let m = comp.layers[i].matte?;
        let j = match m.layer {
            Some(id) => comp.layer_index(id)?,
            None => i.checked_sub(1)?,
        };
        let source = &comp.layers[j];
        let active = source.is_active(t, comp.tempo.as_ref(), comp.duration)
            && !matches!(
                source.kind,
                LayerKind::Null | LayerKind::Audio(_) | LayerKind::Camera(_)
            );
        (j != i).then(|| (source, space_of(j), active, m.mode))
    };
    let entries: Vec<Entry<'_>> = drawn
        .iter()
        .map(|&i| Entry {
            index: i,
            layer: &comp.layers[i],
            space: space_of(i),
            matte: matte_of(i),
        })
        .collect();
    let cx = CompCtx {
        project,
        comp,
        t,
        delta,
        base,
        bounds,
        depth,
    };
    let bg = (depth == 0).then_some(comp.bg);
    draw_layers(&cx, &entries, bg, scene, ctx);
}

/// Dessine des calques de bas en haut (fond `bg` dessous). Un mode de fusion calculé sur le GPU
/// (le plus haut d'abord) reçoit en arrière-plan le rendu de tout ce qui est dessous.
fn draw_layers(
    cx: &CompCtx<'_>,
    entries: &[Entry<'_>],
    bg: Option<Color>,
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
) {
    let custom = entries
        .iter()
        .rposition(|e| gpu_blend(e.layer.blend).is_some());
    let adjust = entries
        .iter()
        .rposition(|e| matches!(e.layer.kind, LayerKind::Adjustment));
    if let Some(k) = adjust.filter(|&k| custom.is_none_or(|c| k > c))
        && !scene.is_projective()
    {
        adjustment_layer(cx, entries, k, bg, scene, ctx);
        return;
    }
    if let Some(k) = custom.filter(|_| !scene.is_projective()) {
        let e = entries[k];
        let zone = cx.base.transform_rect_bbox(cx.bounds);
        let zone = if cx.depth == 0 {
            zone.intersect(ctx.out)
        } else {
            zone
        };
        if zone.width() >= 1.0 && zone.height() >= 1.0 {
            let (x0, y0) = (zone.x0.floor(), zone.y0.floor());
            let (width, height) = ((zone.x1.ceil() - x0) as u32, (zone.y1.ceil() - y0) as u32);
            let shift = Affine::translate((-x0, -y0));
            let shifted = CompCtx {
                base: shift * cx.base,
                ..*cx
            };
            let below: Vec<Entry<'_>> = entries[..k].iter().map(|e| e.shifted(shift)).collect();
            let mut backdrop = Scene::new();
            draw_layers(&shifted, &below, bg, &mut backdrop, ctx);
            let mut plain = e.layer.clone();
            plain.blend = BlendMode::Normal;
            let mut source = Scene::new();
            let one = Entry {
                layer: &plain,
                ..e.shifted(shift)
            };
            draw_entry(&shifted, one.layer, one.space, one.matte, &mut source, ctx);
            let image = Offscreen::placeholder(width, height);
            scene.draw_image(&image, Affine::translate((x0, y0)));
            ctx.offscreen.push(Offscreen {
                scene: source,
                x: x0 as i32,
                y: y0 as i32,
                width,
                height,
                sigma: (0.0, 0.0),
                image,
                paint: None,
                luma: None,
                passes: Vec::new(),
                blend: gpu_blend(e.layer.blend).map(|mode| BlendJob {
                    mode,
                    seed: (e.index as u32).wrapping_mul(2_654_435_761),
                    backdrop,
                }),
            });
            draw_layers(cx, &entries[k + 1..], None, scene, ctx);
            return;
        }
    }
    if let Some(c) = bg {
        scene.fill(Fill::NonZero, cx.base, to_peniko(c, 1.0), None, &cx.bounds);
    }
    let mut k = 0;
    while k < entries.len() {
        let e = entries[k];
        if !matches!(e.space, Space::Projected(_)) {
            draw_echoed(cx, e, scene, ctx);
            k += 1;
            continue;
        }
        // Calques 3D consécutifs : triés ensemble en profondeur (un calque 2D les sépare).
        let mut run: Vec<(Entry<'_>, Projection)> = Vec::new();
        while let Some(e) = entries.get(k)
            && let Space::Projected(p) = e.space
        {
            run.push((*e, p));
            k += 1;
        }
        let rects: Vec<Rect> = run
            .iter()
            .map(|(e, _)| {
                layer_bounds(
                    cx.project,
                    cx.comp,
                    e.layer,
                    cx.layer_time(e.layer),
                    ctx.fonts,
                )
                .unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0))
            })
            .collect();
        let planes: Vec<Plane> = run
            .iter()
            .zip(&rects)
            .map(|((_, p), r)| Plane::new(p, *r))
            .collect();
        let screen: Vec<Option<Rect>> = run
            .iter()
            .zip(&rects)
            .map(|((_, p), r)| p.rect_bbox(*r))
            .collect();
        for j in depth_order(&planes, &screen) {
            let (e, _) = run[j];
            draw_entry(cx, e.layer, e.space, e.matte, scene, ctx);
        }
    }
}

/// Un calque avec son effet Echo : copies à `t + k · time` (k = 1 … count), d'intensité
/// `start × decay^k`, derrière (Composite In Back), devant (In Front) ou ajoutées (Add, Screen).
/// Calque d'effets (Adjustment Layer d'AE) : tout ce qui est dessous (`entries[..k]`) est rendu
/// hors écran, ses effets y sont appliqués sur le GPU (flous, Tint, Turbulent Displace, Glow),
/// et le résultat est posé par-dessus à travers la silhouette du calque — un solide de la taille
/// de la comp qui porte son transform et ses masques — à son opacité. Sans effet, il ne change
/// rien.
fn adjustment_layer(
    cx: &CompCtx<'_>,
    entries: &[Entry<'_>],
    k: usize,
    bg: Option<Color>,
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
) {
    let e = entries[k];
    let layer = e.layer;
    draw_layers(cx, &entries[..k], bg, scene, ctx);
    let tempo = cx.comp.tempo.as_ref();
    let local_t = layer.local_time(cx.layer_time(layer), tempo);
    let opacity =
        (evaluate_transform(&layer.transform, local_t, tempo).opacity / 100.0).clamp(0.0, 1.0);
    // Échelle comp → canevas (résolution réduite comprise) pour les rayons des effets.
    let scale = {
        let c = cx.base.as_coeffs();
        (c[0] * c[3] - c[1] * c[2]).abs().sqrt()
    };
    let sigma = blur_sigma(layer, local_t, tempo, scale);
    let (passes, _) = pixel_passes(layer, local_t, tempo, scale);
    let glows = glow_layers(layer, local_t, tempo, scale);
    let blurred = sigma.0 > 0.05 || sigma.1 > 0.05;
    if opacity <= 0.0 || (!blurred && passes.is_empty() && glows.is_empty()) {
        draw_layers(cx, &entries[k + 1..], None, scene, ctx);
        return;
    }
    let zone = cx.base.transform_rect_bbox(cx.bounds);
    let zone = if cx.depth == 0 {
        zone.intersect(ctx.out)
    } else {
        zone
    };
    if zone.width() >= 1.0 && zone.height() >= 1.0 {
        let (x0, y0) = (zone.x0.floor(), zone.y0.floor());
        let (width, height) = ((zone.x1.ceil() - x0) as u32, (zone.y1.ceil() - y0) as u32);
        let shift = Affine::translate((-x0, -y0));
        let shifted = CompCtx {
            base: shift * cx.base,
            ..*cx
        };
        let below: Vec<Entry<'_>> = entries[..k].iter().map(|e| e.shifted(shift)).collect();
        let backdrop = |ctx: &mut TextCtx<'_>| {
            let mut sub = Scene::new();
            draw_layers(&shifted, &below, bg, &mut sub, ctx);
            sub
        };
        // Silhouette du calque : solide blanc avec son transform et ses masques.
        let mut footprint = layer.clone();
        footprint.kind = LayerKind::Solid(kinetik_core::SolidLayer {
            color: Color::WHITE,
            size: None,
        });
        footprint.effects.clear();
        footprint.blend = BlendMode::Normal;
        footprint.transform.opacity = kinetik_core::Property::Static(100.0);
        footprint.matte = None;
        let at = Affine::translate((x0, y0));
        let origin = [x0 as f32, y0 as f32];
        let fixed: Vec<Pass> = passes
            .into_iter()
            .map(|p| match p {
                Pass::Displace {
                    amount,
                    size,
                    offset,
                    evolution,
                    octaves,
                    seed,
                    ..
                } => Pass::Displace {
                    amount,
                    size,
                    origin,
                    offset,
                    evolution,
                    octaves,
                    seed,
                },
                p => p,
            })
            .collect();
        scene.push_layer(PenikoBlend::default(), opacity as f32, cx.base, &cx.bounds);
        if blurred || !fixed.is_empty() {
            let processed = Offscreen {
                scene: backdrop(ctx),
                x: x0 as i32,
                y: y0 as i32,
                width,
                height,
                sigma,
                image: Offscreen::placeholder(width, height),
                paint: None,
                luma: None,
                blend: None,
                passes: fixed,
            };
            scene.draw_image(&processed.image, at);
            ctx.offscreen.push(processed);
        }
        for g in &glows {
            let light = Offscreen {
                scene: backdrop(ctx),
                x: x0 as i32,
                y: y0 as i32,
                width,
                height,
                sigma: (g.sigma, g.sigma),
                image: Offscreen::placeholder(width, height),
                paint: None,
                luma: None,
                blend: None,
                passes: g.passes(),
            };
            let mut left = g.weight;
            while left > 1e-3 {
                let a = left.min(1.0);
                scene.push_layer(compose(Compose::Plus), a as f32, cx.base, &cx.bounds);
                scene.draw_image(&light.image, at);
                scene.pop_layer();
                left -= a;
            }
            ctx.offscreen.push(light);
        }
        scene.push_layer(compose(Compose::DestIn), 1.0, cx.base, &cx.bounds);
        draw_one(cx, &footprint, e.space, scene, ctx);
        scene.pop_layer();
        scene.pop_layer();
    }
    draw_layers(cx, &entries[k + 1..], None, scene, ctx);
}

fn draw_echoed(cx: &CompCtx<'_>, e: Entry<'_>, scene: &mut dyn Canvas, ctx: &mut TextCtx<'_>) {
    let tempo = cx.comp.tempo.as_ref();
    let t = e.layer.local_time(cx.layer_time(e.layer), tempo);
    let echo = e.layer.effects.iter().find_map(|f| match f {
        Effect::Echo {
            time,
            count,
            start_intensity,
            decay,
            operator,
        } => Some((
            kinetik_anim::value_at(time, t, tempo),
            kinetik_anim::value_at(count, t, tempo)
                .round()
                .clamp(0.0, 64.0) as usize,
            kinetik_anim::value_at(start_intensity, t, tempo).clamp(0.0, 1.0),
            kinetik_anim::value_at(decay, t, tempo).clamp(0.0, 1.0),
            *operator,
        )),
        _ => None,
    });
    let Some((tau, n, i0, decay, operator)) = echo else {
        draw_entry(cx, e.layer, e.space, e.matte, scene, ctx);
        return;
    };
    let mut plain = e.layer.clone();
    plain.effects.retain(|f| !matches!(f, Effect::Echo { .. }));
    let blend = match operator {
        EchoOperator::Add => compose(Compose::Plus),
        EchoOperator::Screen => PenikoBlend::new(Mix::Screen, Compose::SrcOver),
        _ => PenikoBlend::default(),
    };
    let echoes = |scene: &mut dyn Canvas, ctx: &mut TextCtx<'_>| {
        for k in (1..=n).rev() {
            let tk = cx.t + k as f64 * tau;
            let at = CompCtx { t: tk, ..*cx };
            let space = match e.space {
                Space::Flat(_) => {
                    Space::Flat(cx.base * affine_from_mat4(world_matrices(cx.comp, tk)[e.index]))
                }
                p => p,
            };
            let a = (i0 * decay.powi(k as i32)) as f32;
            scene.push_layer(blend, a, cx.base, &cx.bounds);
            draw_entry(&at, &plain, space, e.matte, scene, ctx);
            scene.pop_layer();
        }
    };
    let current = |scene: &mut dyn Canvas, ctx: &mut TextCtx<'_>| {
        scene.push_layer(PenikoBlend::default(), i0 as f32, cx.base, &cx.bounds);
        draw_entry(cx, &plain, e.space, e.matte, scene, ctx);
        scene.pop_layer();
    };
    if operator == EchoOperator::CompositeInBack {
        echoes(scene, ctx);
        current(scene, ctx);
    } else {
        current(scene, ctx);
        echoes(scene, ctx);
    }
}

/// Un calque et son éventuel cache de piste : dans une couche isolée, le calque puis le cache
/// en `DestIn` (alpha, luminance) ou `DestOut` (alpha inversé). Un cache hors de sa durée
/// masque tout (sauf inversé).
fn draw_entry(
    cx: &CompCtx<'_>,
    layer: &Layer,
    space: Space,
    matte: Option<(&Layer, Space, bool, MatteMode)>,
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
) {
    let Some((source, mspace, active, mode)) = matte else {
        draw_one(cx, layer, space, scene, ctx);
        return;
    };
    scene.push_layer(PenikoBlend::default(), 1.0, cx.base, &cx.bounds);
    draw_one(cx, layer, space, scene, ctx);
    let inverted = matches!(mode, MatteMode::AlphaInverted | MatteMode::LumaInverted);
    match mode {
        MatteMode::Alpha | MatteMode::AlphaInverted => {
            let c = if inverted {
                Compose::DestOut
            } else {
                Compose::DestIn
            };
            scene.push_layer(compose(c), 1.0, cx.base, &cx.bounds);
            if active {
                draw_one(cx, source, mspace, scene, ctx);
            }
            scene.pop_layer();
        }
        MatteMode::Luma | MatteMode::LumaInverted => {
            scene.push_layer(compose(Compose::DestIn), 1.0, cx.base, &cx.bounds);
            let projective = scene.is_projective();
            let src = active.then_some(source);
            if let Some(off) = luma_offscreen(cx, src, mspace, inverted, projective, ctx) {
                let at = Affine::translate((f64::from(off.x), f64::from(off.y)));
                scene.draw_image(&off.image, at);
                ctx.offscreen.push(off);
            }
            scene.pop_layer();
        }
    }
    scene.pop_layer();
}

/// Rendu hors écran d'un calque (ou de rien) converti en cache de luminance sur le GPU.
fn luma_offscreen(
    cx: &CompCtx<'_>,
    layer: Option<&Layer>,
    space: Space,
    inverted: bool,
    projective: bool,
    ctx: &mut TextCtx<'_>,
) -> Option<Offscreen> {
    let limit = if projective {
        cx.base.transform_rect_bbox(cx.bounds)
    } else {
        ctx.out
    };
    // Inversé : la zone entière (hors du calque, le cache vaut 1).
    let zone = match layer {
        Some(l) if !inverted => {
            let local = layer_bounds(cx.project, cx.comp, l, cx.layer_time(l), ctx.fonts)?;
            space
                .bbox(local, cx.base)?
                .inflate(2.0, 2.0)
                .intersect(limit)
        }
        _ => limit,
    };
    if zone.width() < 1.0 || zone.height() < 1.0 {
        return None;
    }
    let (x0, y0) = (zone.x0.floor(), zone.y0.floor());
    let (width, height) = ((zone.x1.ceil() - x0) as u32, (zone.y1.ceil() - y0) as u32);
    let shift = Affine::translate((-x0, -y0));
    let mut sub = Scene::new();
    if let Some(l) = layer {
        let shifted = CompCtx {
            base: shift * cx.base,
            ..*cx
        };
        let space = match space {
            Space::Flat(a) => Space::Flat(shift * a),
            p @ Space::Projected(_) => p,
        };
        draw_one(&shifted, l, space, &mut sub, ctx);
    }
    Some(Offscreen {
        scene: sub,
        x: x0 as i32,
        y: y0 as i32,
        width,
        height,
        sigma: (0.0, 0.0),
        image: Offscreen::placeholder(width, height),
        paint: None,
        luma: Some(inverted),
        blend: None,
        passes: Vec::new(),
    })
}

/// Contexte d'une comp en cours de dessin.
#[derive(Clone, Copy)]
struct CompCtx<'a> {
    project: &'a Project,
    comp: &'a Composition,
    /// Temps de comp.
    t: f64,
    /// Décalage de la sous-image de motion blur (calques dont le switch est actif).
    delta: f64,
    /// Repère de la comp → repère du canevas.
    base: Affine,
    bounds: Rect,
    depth: u32,
}

impl CompCtx<'_> {
    /// Temps de comp auquel évaluer `layer` (décalé s'il a le motion blur).
    fn layer_time(&self, layer: &Layer) -> f64 {
        if layer.switches.motion_blur {
            self.t + self.delta
        } else {
            self.t
        }
    }

    /// Décalage, en temps local de `layer`, transmis à son contenu (précomp).
    fn local_delta(&self, layer: &Layer) -> f64 {
        let tempo = self.comp.tempo.as_ref();
        layer.local_time(self.layer_time(layer), tempo) - layer.local_time(self.t, tempo)
    }
}

/// Repère d'un calque : affine (2D) ou projection perspective (3D).
#[derive(Debug, Clone, Copy)]
enum Space {
    Flat(Affine),
    Projected(Projection),
}

impl Space {
    /// Boîte, dans le repère du canevas, d'un rectangle du calque (`base` : repère de la
    /// comp → canevas, pour une projection).
    fn bbox(&self, r: Rect, base: Affine) -> Option<Rect> {
        match self {
            Space::Flat(a) => Some(a.transform_rect_bbox(r)),
            Space::Projected(p) => p.rect_bbox(r).map(|b| base.transform_rect_bbox(b)),
        }
    }

    /// Grossissement du calque (pour les rayons de flou).
    fn scale(&self, r: Rect, base: Affine) -> f64 {
        let det = |a: Affine| {
            let c = a.as_coeffs();
            (c[0] * c[3] - c[1] * c[2]).abs().sqrt()
        };
        match self {
            Space::Flat(a) => det(*a),
            Space::Projected(p) => p.scale_at(r) * det(base),
        }
    }
}

/// Contenu et masques d'un calque dans son repère, sur `canvas` (`base` : repère de la comp →
/// canevas).
fn draw_in_space(
    cx: &CompCtx<'_>,
    layer: &Layer,
    local_t: f64,
    space: Space,
    base: Affine,
    canvas: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
) {
    let tempo = cx.comp.tempo.as_ref();
    let masked = layer.masks.iter().any(|m| m.mode != MaskMode::None);
    match space {
        Space::Flat(a) => {
            draw_layer(
                cx.project,
                cx.comp,
                layer,
                local_t,
                cx.local_delta(layer),
                canvas,
                ctx,
                a,
                cx.depth,
            );
            if masked {
                apply_masks(
                    canvas,
                    &layer.masks,
                    local_t,
                    tempo,
                    a,
                    base,
                    &cx.bounds,
                    ctx,
                );
            }
            content_effects(cx, layer, local_t, a, canvas, ctx);
        }
        Space::Projected(proj) => {
            let mut jobs = Vec::new();
            let mut pc = Projected {
                inner: canvas,
                proj,
                base,
                jobs: &mut jobs,
            };
            let id = Affine::IDENTITY;
            draw_layer(
                cx.project,
                cx.comp,
                layer,
                local_t,
                cx.local_delta(layer),
                &mut pc,
                ctx,
                id,
                cx.depth,
            );
            if masked {
                let all = Rect::new(-1e6, -1e6, 1e6, 1e6);
                apply_masks(&mut pc, &layer.masks, local_t, tempo, id, id, &all, ctx);
            }
            content_effects(cx, layer, local_t, id, &mut pc, ctx);
            ctx.offscreen.extend(jobs);
        }
    }
}

/// Vrai si un effet du calque travaille sur son contenu dans une couche isolée.
fn has_content_effects(layer: &Layer) -> bool {
    layer.effects.iter().any(|e| {
        matches!(
            e,
            Effect::Fill { .. }
                | Effect::GradientRamp { .. }
                | Effect::LinearWipe { .. }
                | Effect::RadialWipe { .. }
        )
    })
}

/// Effets appliqués au contenu dans le repère du calque (`a` : calque → canevas), dans l'ordre
/// de la pile : Gradient Ramp (sur la boîte du calque), Fill (couleur, alpha conservé), Linear
/// Wipe et Radial Wipe (dégradés d'alpha en `DestIn`).
fn content_effects(
    cx: &CompCtx<'_>,
    layer: &Layer,
    t: f64,
    a: Affine,
    canvas: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
) {
    if !has_content_effects(layer) {
        return;
    }
    let tempo = cx.comp.tempo.as_ref();
    let v = |p: &kinetik_core::Property<f64>| kinetik_anim::value_at(p, t, tempo);
    let Some(rect) = layer_bounds(cx.project, cx.comp, layer, cx.layer_time(layer), ctx.fonts)
    else {
        return;
    };
    let big = rect.inflate(rect.width() + 1e3, rect.height() + 1e3);
    for e in &layer.effects {
        match e {
            Effect::GradientRamp {
                start,
                start_color,
                end,
                end_color,
                radial,
                blend,
            } => {
                let (p0, p1) = (
                    kinetik_anim::value_at(start, t, tempo),
                    kinetik_anim::value_at(end, t, tempo),
                );
                let op = (1.0 - v(blend) / 100.0).clamp(0.0, 1.0);
                let stops = [
                    (
                        0.0f32,
                        to_peniko(kinetik_anim::value_at(start_color, t, tempo), 1.0),
                    ),
                    (
                        1.0f32,
                        to_peniko(kinetik_anim::value_at(end_color, t, tempo), 1.0),
                    ),
                ];
                let g = if *radial {
                    peniko::Gradient::new_radial((p0.x, p0.y), p0.distance(p1) as f32)
                } else {
                    peniko::Gradient::new_linear((p0.x, p0.y), (p1.x, p1.y))
                }
                .with_stops(stops.as_slice());
                canvas.push_layer(PenikoBlend::default(), op as f32, a, &big);
                canvas.fill(Fill::NonZero, a, &g, None, &rect);
                canvas.pop_layer();
            }
            Effect::Fill { color, opacity } => {
                let c = to_peniko(kinetik_anim::value_at(color, t, tempo), 1.0);
                let op = (v(opacity) / 100.0).clamp(0.0, 1.0) as f32;
                canvas.push_layer(compose(Compose::SrcAtop), op, a, &big);
                canvas.fill(Fill::NonZero, a, c, None, &big);
                canvas.pop_layer();
            }
            Effect::LinearWipe {
                completion,
                angle,
                feather,
            } => {
                let c = (v(completion) / 100.0).clamp(0.0, 1.0);
                let ang = v(angle).to_radians();
                let d = vello::kurbo::Vec2::new(ang.sin(), -ang.cos());
                let proj: Vec<f64> = [
                    rect.origin(),
                    vello::kurbo::Point::new(rect.x1, rect.y0),
                    vello::kurbo::Point::new(rect.x1, rect.y1),
                    vello::kurbo::Point::new(rect.x0, rect.y1),
                ]
                .iter()
                .map(|p| p.to_vec2().dot(d))
                .collect();
                let (lo, hi) = (
                    proj.iter().copied().fold(f64::INFINITY, f64::min),
                    proj.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                );
                let f = v(feather).max(0.01);
                // Bord : rien d'effacé à 0 %, tout à 100 % (feather compris).
                let edge = lo - f / 2.0 + c * (hi - lo + f);
                let p0 = (d * (edge - f / 2.0)).to_point();
                let p1 = (d * (edge + f / 2.0)).to_point();
                let g = peniko::Gradient::new_linear(p0, p1).with_stops(
                    [
                        (0.0f32, peniko::Color::TRANSPARENT),
                        (1.0f32, peniko::Color::WHITE),
                    ]
                    .as_slice(),
                );
                canvas.push_layer(compose(Compose::DestIn), 1.0, a, &big);
                canvas.fill(Fill::NonZero, a, &g, None, &big);
                canvas.pop_layer();
            }
            Effect::RadialWipe {
                completion,
                start_angle,
                center,
                feather,
                counterclockwise,
            } => {
                let c = (v(completion) / 100.0).clamp(0.0, 1.0) as f32;
                let ctr = kinetik_anim::value_at(center, t, tempo);
                let f = (v(feather) / 360.0).clamp(0.0, 1.0) as f32;
                // 0° = midi, sens horaire (repère Y vers le bas : angle de Vello − 90°).
                let start = (v(start_angle) - 90.0).to_radians() as f32;
                let tau = std::f32::consts::TAU;
                let clear = peniko::Color::TRANSPARENT;
                let white = peniko::Color::WHITE;
                let (g, stops) = if *counterclockwise {
                    let e = (1.0 - c).clamp(0.0, 1.0);
                    (
                        peniko::Gradient::new_sweep((ctr.x, ctr.y), start, start + tau),
                        [
                            (0.0f32, white),
                            ((e - f).max(0.0), white),
                            (e, clear),
                            (1.0, clear),
                        ],
                    )
                } else {
                    (
                        peniko::Gradient::new_sweep((ctr.x, ctr.y), start, start + tau),
                        [
                            (0.0f32, clear),
                            (c, clear),
                            ((c + f).min(1.0), white),
                            (1.0, white),
                        ],
                    )
                };
                // Angles de l'atan2 dans [0, 2π[ : le dégradé boucle (Repeat) pour un départ
                // quelconque.
                let g = g
                    .with_stops(stops.as_slice())
                    .with_extend(peniko::Extend::Repeat);
                canvas.push_layer(compose(Compose::DestIn), 1.0, a, &big);
                if c < 1.0 {
                    canvas.fill(Fill::NonZero, a, &g, None, &big);
                }
                canvas.pop_layer();
            }
            _ => {}
        }
    }
}

/// Une lueur : zones plus claires que `threshold` (0–1), floutées de `sigma` px, ajoutées
/// avec `weight` ; `tint` : (couleur sRGB, quantité).
#[derive(Debug, Clone, Copy)]
struct GlowLayer {
    threshold: f64,
    sigma: f64,
    weight: f64,
    tint: Option<([f32; 3], f32)>,
}

impl GlowLayer {
    fn passes(&self) -> Vec<Pass> {
        let mut p = vec![Pass::Threshold(self.threshold as f32)];
        if let Some((color, amount)) = self.tint {
            p.push(Pass::Tint {
                black: [0.0; 3],
                white: color,
                amount,
            });
        }
        p
    }
}

/// Lueurs d'un calque : Glow (une) et Deep Glow (six rayons doublés, 06 §6).
fn glow_layers(layer: &Layer, t: f64, tempo: Option<&Tempo>, scale: f64) -> Vec<GlowLayer> {
    let v = |p: &kinetik_core::Property<f64>| kinetik_anim::value_at(p, t, tempo);
    let mut out = Vec::new();
    for e in &layer.effects {
        match e {
            Effect::Glow {
                threshold,
                radius,
                intensity,
            } => out.push(GlowLayer {
                threshold: (v(threshold) / 100.0).clamp(0.0, 1.0),
                sigma: v(radius).max(0.0) / 2.0 * scale,
                weight: v(intensity).max(0.0),
                tint: None,
            }),
            Effect::DeepGlow {
                radius,
                exposure,
                threshold,
                color,
                tint,
            } => {
                let r = v(radius).max(0.0) * scale;
                let gain = v(exposure).exp2();
                let amount = (v(tint) / 100.0).clamp(0.0, 1.0) as f32;
                let tint = (amount > 0.0).then(|| {
                    let [cr, cg, cb, _] = kinetik_anim::value_at(color, t, tempo).to_srgb();
                    ([cr, cg, cb], amount)
                });
                for k in 0..6 {
                    out.push(GlowLayer {
                        threshold: (v(threshold) / 100.0).clamp(0.0, 1.0),
                        sigma: r / f64::from(1u32 << (5 - k)) / 2.0,
                        // Les rayons larges pèsent plus : la traîne reste visible malgré
                        // l'addition en valeurs sRGB (06 §6).
                        weight: gain * 0.5 * f64::from(k).exp2().sqrt(),
                        tint,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

/// Passes GPU d'un calque (Tint, corrections colorimétriques, flou directionnel, Turbulent
/// Displace) dans l'ordre de la pile, et la marge (px de sortie) dont elles débordent.
fn pixel_passes(layer: &Layer, t: f64, tempo: Option<&Tempo>, scale: f64) -> (Vec<Pass>, f64) {
    let v = |p: &kinetik_core::Property<f64>| kinetik_anim::value_at(p, t, tempo);
    let srgb = |c: Color| {
        let [r, g, b, _] = c.to_srgb();
        [r, g, b]
    };
    let mut passes = Vec::new();
    let mut margin: f64 = 0.0;
    for e in &layer.effects {
        match e {
            Effect::Tint {
                black,
                white,
                amount,
            } => passes.push(Pass::Tint {
                black: srgb(kinetik_anim::value_at(black, t, tempo)),
                white: srgb(kinetik_anim::value_at(white, t, tempo)),
                amount: (v(amount) / 100.0).clamp(0.0, 1.0) as f32,
            }),
            Effect::Levels {
                input_black,
                input_white,
                gamma,
                output_black,
                output_white,
            } => passes.push(Pass::Lut(Box::new(crate::color_fx::levels(
                v(input_black),
                v(input_white),
                v(gamma),
                v(output_black),
                v(output_white),
            )))),
            Effect::Curves {
                rgb,
                red,
                green,
                blue,
            } => passes.push(Pass::Lut(Box::new(crate::color_fx::curves(
                rgb, red, green, blue,
            )))),
            Effect::Exposure {
                exposure,
                offset,
                gamma,
            } => passes.push(Pass::Lut(Box::new(crate::color_fx::exposure(
                v(exposure),
                v(offset),
                v(gamma),
            )))),
            Effect::BrightnessContrast {
                brightness,
                contrast,
            } => passes.push(Pass::Lut(Box::new(crate::color_fx::brightness_contrast(
                v(brightness),
                v(contrast),
            )))),
            Effect::HueSaturation {
                hue,
                saturation,
                lightness,
            } => passes.push(Pass::HueSaturation {
                hue: v(hue) as f32,
                saturation: v(saturation).clamp(-100.0, 100.0) as f32,
                lightness: v(lightness).clamp(-100.0, 100.0) as f32,
            }),
            Effect::ChromaticAberration {
                amount,
                angle,
                radial,
            } => {
                let a = v(amount) * scale;
                if a.abs() > 0.05 {
                    let r = v(angle).to_radians();
                    passes.push(Pass::RgbSplit {
                        dir: if *radial {
                            [a as f32, 0.0]
                        } else {
                            [(a * r.cos()) as f32, (a * r.sin()) as f32]
                        },
                        radial: *radial,
                    });
                    margin += a.abs();
                }
            }
            Effect::DirectionalBlur { direction, length } => {
                let sigma = v(length).max(0.0) / 2.0 * scale;
                if sigma > 0.1 {
                    // 0° : flou vertical (AE).
                    let a = v(direction).to_radians();
                    passes.push(Pass::Directional {
                        dir: [a.sin() as f32, -a.cos() as f32],
                        sigma: sigma as f32,
                    });
                    margin += 3.0 * sigma;
                }
            }
            Effect::TurbulentDisplace {
                amount,
                size,
                offset,
                complexity,
                evolution,
                seed,
            } => {
                let off = kinetik_anim::value_at(offset, t, tempo);
                let amount = v(amount) * scale;
                passes.push(Pass::Displace {
                    amount: amount as f32,
                    size: (v(size).max(1.0) * scale) as f32,
                    origin: [0.0, 0.0],
                    offset: [(off.x / 100.0) as f32, (off.y / 100.0) as f32],
                    evolution: (v(evolution) / 360.0) as f32,
                    octaves: v(complexity).round().clamp(1.0, 8.0) as u32,
                    seed: *seed,
                });
                margin += amount.abs();
            }
            _ => {}
        }
    }
    (passes, margin)
}

/// Un calque : opacité et mode de fusion (couche isolée), flou hors écran, contenu, masques.
fn draw_one(
    cx: &CompCtx<'_>,
    layer: &Layer,
    space: Space,
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
) {
    let tempo = cx.comp.tempo.as_ref();
    let local_t = layer.local_time(cx.layer_time(layer), tempo);
    let evaluated = match ctx
        .hook
        .filter(|_| layer.expressions.contains_key("transform.opacity"))
    {
        // Expression d'opacité : évaluée avec le calque (retrouvé dans sa comp).
        Some(hook) => cx
            .comp
            .layers
            .iter()
            .position(|l| std::ptr::eq(l, layer))
            .map(|i| kinetik_anim::layer_transform(cx.comp, i, cx.layer_time(layer), Some(hook))),
        None => None,
    };
    let opacity = (evaluated
        .unwrap_or_else(|| evaluate_transform(&layer.transform, local_t, tempo))
        .opacity
        / 100.0)
        .clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    let local = layer_bounds(cx.project, cx.comp, layer, cx.layer_time(layer), ctx.fonts);
    if let (Space::Projected(p), Some(r)) = (&space, local) {
        // Entièrement hors du cadre (ou derrière la caméra) : rien à dessiner.
        if p.rect_bbox(r).is_none() {
            return;
        }
    }
    if matches!(
        layer.blend,
        BlendMode::StencilLuma | BlendMode::SilhouetteLuma
    ) {
        // Stencil / Silhouette Luma : la luminance du calque (opacité comprise) découpe ou perce
        // ce qui est dessous.
        let mut plain = layer.clone();
        plain.blend = BlendMode::Normal;
        let projective = scene.is_projective();
        scene.push_layer(blend_mode(layer.blend), 1.0, cx.base, &cx.bounds);
        if let Some(off) = luma_offscreen(cx, Some(&plain), space, false, projective, ctx) {
            let at = Affine::translate((f64::from(off.x), f64::from(off.y)));
            scene.draw_image(&off.image, at);
            ctx.offscreen.push(off);
        }
        scene.pop_layer();
        return;
    }
    let masked = layer.masks.iter().any(|m| m.mode != MaskMode::None);
    let scale = space.scale(local.unwrap_or_default(), cx.base);
    let sigma = blur_sigma(layer, local_t, tempo, scale);
    let (passes, margin) = pixel_passes(layer, local_t, tempo, scale);
    let processed = sigma.0 > 0.1 || sigma.1 > 0.1 || !passes.is_empty();
    let v = |p: &kinetik_core::Property<f64>| kinetik_anim::value_at(p, local_t, tempo);
    let shadow = layer.effects.iter().find_map(|e| match e {
        Effect::DropShadow {
            color,
            opacity,
            direction,
            distance,
            softness,
        } => Some((
            kinetik_anim::value_at(color, local_t, tempo),
            (v(opacity) / 100.0).clamp(0.0, 1.0),
            v(direction),
            v(distance) * scale,
            v(softness).max(0.0) / 2.0 * scale,
        )),
        _ => None,
    });
    let glows = glow_layers(layer, local_t, tempo, scale);
    let isolated = opacity < 1.0
        || layer.blend != BlendMode::Normal
        || masked
        || processed
        || has_content_effects(layer)
        || shadow.is_some()
        || !glows.is_empty();
    if isolated {
        scene.push_layer(blend_mode(layer.blend), opacity as f32, cx.base, &cx.bounds);
    }
    let projective = scene.is_projective();
    if let Some((color, op, dir, dist, soft)) = shadow {
        // Ombre portée : silhouette colorée, floutée, décalée, sous le calque (0° = vers le haut).
        let fx = OffscreenFx {
            silhouette: Some(color),
            ..OffscreenFx::default()
        };
        if let Some(off) = offscreen_layer(
            cx,
            layer,
            local_t,
            ctx,
            space,
            local,
            (soft, soft),
            projective,
            fx,
        ) {
            let a = dir.to_radians();
            let at = Affine::translate((
                f64::from(off.x) + a.sin() * dist,
                f64::from(off.y) - a.cos() * dist,
            ));
            scene.push_layer(PenikoBlend::default(), op as f32, cx.base, &cx.bounds);
            scene.draw_image(&off.image, at);
            scene.pop_layer();
            ctx.offscreen.push(off);
        }
    }
    if processed {
        // Flou et passes : le calque (masques compris) est rendu hors écran dans sa boîte
        // élargie, traité sur le GPU, puis posé comme une image.
        let fx = OffscreenFx {
            passes,
            margin,
            silhouette: None,
        };
        if let Some(off) =
            offscreen_layer(cx, layer, local_t, ctx, space, local, sigma, projective, fx)
        {
            let at = Affine::translate((f64::from(off.x), f64::from(off.y)));
            scene.draw_image(&off.image, at);
            ctx.offscreen.push(off);
        }
    } else {
        draw_in_space(cx, layer, local_t, space, cx.base, scene, ctx);
    }
    for g in &glows {
        // Glow : zones claires floutées, ajoutées (Add) par-dessus ; intensité > 1 : répétée.
        let (sigma, intensity) = (g.sigma, g.weight);
        let fx = OffscreenFx {
            passes: g.passes(),
            ..OffscreenFx::default()
        };
        if let Some(off) = offscreen_layer(
            cx,
            layer,
            local_t,
            ctx,
            space,
            local,
            (sigma, sigma),
            projective,
            fx,
        ) {
            let at = Affine::translate((f64::from(off.x), f64::from(off.y)));
            let mut left = intensity;
            while left > 1e-3 {
                let a = left.min(1.0);
                scene.push_layer(compose(Compose::Plus), a as f32, cx.base, &cx.bounds);
                scene.draw_image(&off.image, at);
                scene.pop_layer();
                left -= a;
            }
            ctx.offscreen.push(off);
        }
    }
    if isolated {
        scene.pop_layer();
    }
}

/// Rendu hors écran d'un calque flouté : sa scène (repère de la zone), la zone en pixels de
/// sortie et les écarts types du flou ; `image` est l'image que la scène principale dessine,
/// remplacée par la texture floutée au moment du rendu.
pub struct Offscreen {
    pub scene: Scene,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub sigma: (f64, f64),
    pub image: peniko::ImageData,
    /// Remplissage en perspective à peindre sur la couverture rendue (au lieu d'un flou).
    pub paint: Option<PaintJob>,
    /// Cache de luminance (inversé si `true`) : la luminance du rendu devient son alpha.
    pub luma: Option<bool>,
    /// Fusion avec l'arrière-plan (`blend.wgsl`) : `scene` est alors le calque seul.
    pub blend: Option<BlendJob>,
    /// Passes d'effets (`pass.wgsl`) appliquées dans l'ordre avant le flou gaussien.
    pub passes: Vec<Pass>,
}

/// Passe d'effet sur un calque rendu hors écran (couleurs sRGB de 0 à 1).
#[derive(Debug, Clone, PartialEq)]
pub enum Pass {
    Copy,
    /// Tint : la luminance va de `black` à `white`, mélangée à l'original selon `amount`.
    Tint {
        black: [f32; 3],
        white: [f32; 3],
        amount: f32,
    },
    /// Seuil du Glow (luminance 0–1).
    Threshold(f32),
    /// Flou gaussien le long de `dir` (vecteur unitaire, px), écart type `sigma`.
    Directional {
        dir: [f32; 2],
        sigma: f32,
    },
    /// Aberration chromatique (`06-motion-blur-rendu.md` §7) : décalage `dir` (px) du rouge,
    /// opposé pour le bleu ; `radial` : proportionnel à la distance au centre de la zone.
    RgbSplit {
        dir: [f32; 2],
        radial: bool,
    },
    /// Table de couleur par canal (niveaux, courbes, exposition, luminosité/contraste ;
    /// `09-couleur.md` §1).
    Lut(Box<crate::color_fx::Lut>),
    /// Teinte (degrés), saturation et luminosité (−100 à 100) ; `09-couleur.md` §6.
    HueSaturation {
        hue: f32,
        saturation: f32,
        lightness: f32,
    },
    /// Turbulent Displace : `amount` px, motif de `size` px, `origin` de la zone dans le repère
    /// du motif, `evolution` en tours.
    Displace {
        amount: f32,
        size: f32,
        origin: [f32; 2],
        offset: [f32; 2],
        evolution: f32,
        octaves: u32,
        seed: u32,
    },
}

/// Mode de fusion calculé sur le GPU : l'arrière-plan (calques de la comp en dessous) et le
/// calque sont rendus à part puis combinés.
pub struct BlendJob {
    /// Indice du mode dans `blend.wgsl`.
    pub mode: u32,
    /// Graine de Dissolve.
    pub seed: u32,
    pub backdrop: Scene,
}

impl std::fmt::Debug for BlendJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlendJob")
            .field("mode", &self.mode)
            .field("seed", &self.seed)
            .finish_non_exhaustive()
    }
}

/// Dégradé d'un remplissage en perspective, évalué par pixel sur la couverture de la forme
/// (`paint.wgsl`).
#[derive(Debug, Clone, PartialEq)]
pub struct PaintJob {
    /// Lignes de la matrice projective 3×3 : centre d'un pixel de la zone → espace du pinceau.
    pub matrix: [[f32; 3]; 3],
    /// 0 : linéaire, 1 : radial.
    pub kind: u32,
    /// 0 : Pad, 1 : Repeat, 2 : Reflect.
    pub extend: u32,
    /// Linéaire : début (x, y), fin (x, y) ; radial : centre (x, y), rayon.
    pub a: [f32; 4],
    /// (position, couleur sRGB prémultipliée).
    pub stops: Vec<(f32, [f32; 4])>,
}

impl Offscreen {
    /// Image vide de la taille de la zone : la texture calculée la remplace au rendu
    /// (`override_image`).
    pub(crate) fn placeholder(width: u32, height: u32) -> peniko::ImageData {
        peniko::ImageData {
            data: peniko::Blob::new(std::sync::Arc::new(Vec::<u8>::new())),
            format: peniko::ImageFormat::Rgba8,
            alpha_type: peniko::ImageAlphaType::Alpha,
            width,
            height,
        }
    }
}

impl std::fmt::Debug for Offscreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Offscreen")
            .field("x", &self.x)
            .field("y", &self.y)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("sigma", &self.sigma)
            .finish_non_exhaustive()
    }
}

impl From<Scene> for Frame {
    /// Scène seule, sans rendu hors écran.
    fn from(scene: Scene) -> Self {
        Self {
            scene,
            offscreen: Vec::new(),
        }
    }
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame")
            .field("offscreen", &self.offscreen)
            .finish_non_exhaustive()
    }
}

/// Écarts types (x, y) en pixels de sortie des flous gaussiens du calque : flous successifs
/// combinés (σ² additifs), mis à l'échelle du calque.
fn blur_sigma(layer: &Layer, t: f64, tempo: Option<&Tempo>, scale: f64) -> (f64, f64) {
    let (mut vx, mut vy) = (0.0, 0.0);
    for e in &layer.effects {
        let Effect::GaussianBlur {
            blurriness,
            dimensions,
        } = e
        else {
            continue;
        };
        let sigma = kinetik_anim::value_at(blurriness, t, tempo).max(0.0)
            * kinetik_core::effect::BLURRINESS_TO_SIGMA
            * scale;
        if !matches!(dimensions, BlurDimensions::Vertical) {
            vx += sigma * sigma;
        }
        if !matches!(dimensions, BlurDimensions::Horizontal) {
            vy += sigma * sigma;
        }
    }
    (f64::sqrt(vx), f64::sqrt(vy))
}

/// Prépare le rendu hors écran d'un calque flouté ; `None` s'il est vide ou hors champ. La zone
/// est dans le repère du canevas (la sortie, ou le plan d'un calque 3D englobant si
/// `projective`).
#[allow(clippy::too_many_arguments, reason = "contexte de rendu d'une comp")]
fn offscreen_layer(
    cx: &CompCtx<'_>,
    layer: &Layer,
    local_t: f64,
    ctx: &mut TextCtx<'_>,
    space: Space,
    local: Option<Rect>,
    sigma: (f64, f64),
    projective: bool,
    fx: OffscreenFx,
) -> Option<Offscreen> {
    let local = local?;
    // Zone : boîte du calque élargie de 3σ (et des débordements des passes), limitée à la
    // sortie (ou à la comp dans un plan projeté) élargie d'autant : un contenu juste hors
    // champ déborde dans l'image en se floutant.
    let (mx, my) = (
        3.0 * sigma.0 + 2.0 + fx.margin,
        3.0 * sigma.1 + 2.0 + fx.margin,
    );
    let limit = if projective {
        cx.base.transform_rect_bbox(cx.bounds)
    } else {
        ctx.out
    };
    let zone = space
        .bbox(local, cx.base)?
        .inflate(mx, my)
        .intersect(limit.inflate(mx, my));
    if zone.width() < 1.0 || zone.height() < 1.0 {
        return None;
    }
    let (x0, y0) = (zone.x0.floor(), zone.y0.floor());
    let (width, height) = ((zone.x1.ceil() - x0) as u32, (zone.y1.ceil() - y0) as u32);
    let shift = Affine::translate((-x0, -y0));
    let mut sub = Scene::new();
    let shifted = match space {
        Space::Flat(a) => Space::Flat(shift * a),
        p @ Space::Projected(_) => p,
    };
    draw_in_space(cx, layer, local_t, shifted, shift * cx.base, &mut sub, ctx);
    if let Some(c) = fx.silhouette {
        // Ombre portée : la silhouette du calque, de la couleur de l'ombre.
        let all = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        sub.push_layer(
            Fill::NonZero,
            compose(Compose::SrcIn),
            1.0,
            Affine::IDENTITY,
            &all,
        );
        sub.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            to_peniko(c, 1.0),
            None,
            &all,
        );
        sub.pop_layer();
    }
    let passes = fx
        .passes
        .into_iter()
        .map(|p| match p {
            // Motif du déplacement fixé dans le repère du canevas, pas de la zone.
            Pass::Displace {
                amount,
                size,
                offset,
                evolution,
                octaves,
                seed,
                ..
            } => Pass::Displace {
                amount,
                size,
                origin: [x0 as f32, y0 as f32],
                offset,
                evolution,
                octaves,
                seed,
            },
            p => p,
        })
        .collect();
    Some(Offscreen {
        scene: sub,
        x: x0 as i32,
        y: y0 as i32,
        width,
        height,
        sigma,
        image: Offscreen::placeholder(width, height),
        paint: None,
        luma: None,
        blend: None,
        passes,
    })
}

/// Traitements d'un rendu hors écran de calque.
#[derive(Debug, Default)]
struct OffscreenFx {
    passes: Vec<Pass>,
    /// Débordement des passes (px).
    margin: f64,
    /// Silhouette de cette couleur (ombre portée).
    silhouette: Option<Color>,
}

/// Image d'une comp : scène principale et rendus hors écran à exécuter avant elle (dans
/// l'ordre : un flou imbriqué précède celui qui le contient).
pub struct Frame {
    pub scene: Scene,
    pub offscreen: Vec<Offscreen>,
}

/// Taille de la boîte d'un calque solide ou précomposé (taille de la comp sinon).
fn layer_size(project: &Project, comp: &Composition, layer: &Layer) -> (f64, f64) {
    let (w, h) = match &layer.kind {
        LayerKind::Solid(s) => s.size.unwrap_or(comp.size),
        LayerKind::Comp(id) => project.comps.get(id).map_or(comp.size, |c| c.size),
        LayerKind::Footage(id) => footage_size(project, comp, id),
        _ => comp.size,
    };
    (f64::from(w), f64::from(h))
}

/// Taille d'un métrage : celle de son asset, sinon celle de la comp.
fn footage_size(project: &Project, comp: &Composition, asset: &str) -> (u32, u32) {
    project
        .assets
        .get(asset)
        .and_then(|a| a.size)
        .unwrap_or(comp.size)
}

/// Effet `Turbulence` : la tuile de bruit répétée remplit la boîte du calque.
fn draw_turbulence(
    scene: &mut dyn Canvas,
    effect: &Effect,
    (w, h): (f64, f64),
    t: f64,
    tempo: Option<&Tempo>,
    affine: Affine,
) {
    let Effect::Turbulence {
        base_frequency,
        octaves,
        seed,
        fractal,
        tile,
        offset,
    } = effect
    else {
        return;
    };
    let size = tile.unwrap_or((w.ceil() as u32, h.ceil() as u32));
    let image = crate::turbulence::image(&crate::turbulence::Params {
        base_frequency: (*base_frequency, *base_frequency),
        octaves: *octaves,
        seed: *seed,
        fractal: *fractal,
        size: (size.0.max(1), size.1.max(1)),
        stitch: tile.is_some(),
    });
    let brush = peniko::ImageBrush::new(image).with_extend(peniko::Extend::Repeat);
    let off = kinetik_anim::value_at(offset, t, tempo);
    scene.fill(
        Fill::NonZero,
        affine,
        &brush,
        Some(Affine::translate((off.x, off.y))),
        &Rect::new(0.0, 0.0, w, h),
    );
}

/// Contenu d'un calque (sans opacité, masques ni effets).
#[allow(clippy::too_many_arguments, reason = "contexte de rendu d'une comp")]
fn draw_layer(
    project: &Project,
    comp: &Composition,
    layer: &Layer,
    local_t: f64,
    delta: f64,
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
    affine: Affine,
    depth: u32,
) {
    let tempo = comp.tempo.as_ref();
    if let Some(e) = layer
        .effects
        .iter()
        .find(|e| matches!(e, Effect::Turbulence { .. }))
    {
        draw_turbulence(
            scene,
            e,
            layer_size(project, comp, layer),
            local_t,
            tempo,
            affine,
        );
        return;
    }
    match &layer.kind {
        LayerKind::Solid(solid) => {
            let (w, h) = solid.size.unwrap_or(comp.size);
            let rect = Rect::from_origin_size((0.0, 0.0), (f64::from(w), f64::from(h)));
            scene.fill(
                Fill::NonZero,
                affine,
                to_peniko(solid.color, 1.0),
                None,
                &rect,
            );
        }
        LayerKind::Shape(shape) => {
            for op in evaluate_shape(shape, local_t, tempo) {
                draw_op(scene, affine, &op);
            }
        }
        LayerKind::Text(text) => draw_text(scene, ctx, text, local_t, tempo, affine),
        LayerKind::Particles(p) => {
            draw_particles(project, comp, layer, p, local_t, scene, ctx, affine, depth);
        }
        LayerKind::Comp(id) => {
            if let Some(inner) = project.comps.get(id).filter(|_| depth < MAX_PRECOMP_DEPTH) {
                // Une précomposition est découpée à ses dimensions et, si un de ses calques a un
                // mode de fusion (Stencil compris), rendue à part comme dans AE : ses fusions
                // n'atteignent pas la comp parente. Une couche isolée pleine image coûte de la
                // mémoire à Vello : seulement si nécessaire.
                if inner.layers.iter().any(|l| l.blend != BlendMode::Normal) {
                    scene.push_layer(PenikoBlend::default(), 1.0, affine, &comp_rect(inner));
                } else {
                    scene.push_clip_layer(affine, &comp_rect(inner));
                }
                // Précomp : son contenu reçoit le décalage de motion blur du calque, et le
                // remappage temporel s'il existe.
                let content_t = match &layer.time_remap {
                    Some(_) => kinetik_anim::content_time(layer, local_t - delta, tempo),
                    None => local_t - delta,
                };
                build_comp(
                    project,
                    inner,
                    content_t,
                    delta,
                    scene,
                    ctx,
                    affine,
                    depth + 1,
                );
                scene.pop_layer();
            }
        }
        LayerKind::Footage(asset) => {
            // Image en pixels du média, coin haut gauche à l'origine du calque (comme AE).
            let media_t = kinetik_anim::content_time(layer, local_t, tempo);
            // Fusion d'images : seulement si le média défile à une autre vitesse que la comp
            // (06 §5).
            let mode = layer.switches.frame_blend;
            let mode = if mode != FrameBlend::Off
                && (media_speed(layer, local_t, tempo) - 1.0).abs() >= 0.01
            {
                mode
            } else {
                FrameBlend::Off
            };
            if let Some(image) = ctx
                .footage
                .and_then(|f| f.frame_blended(asset, media_t, mode))
            {
                scene.draw_image(&image, affine);
            }
        }
        _ => {}
    }
}

/// Vitesse du média d'un calque par rapport à la comp (1 : vitesse normale), d'après son
/// étirement et son remappage temporel au temps de calque `local_t`.
fn media_speed(layer: &Layer, local_t: f64, tempo: Option<&Tempo>) -> f64 {
    const H: f64 = 1e-3;
    let d = kinetik_anim::content_time(layer, local_t + H, tempo)
        - kinetik_anim::content_time(layer, local_t - H, tempo);
    let stretch = if layer.stretch.abs() < 1e-9 {
        100.0
    } else {
        layer.stretch
    };
    (d / (2.0 * H) * 100.0 / stretch).abs()
}

/// Calque de particules (`docs/engine/particules.md`) à son temps local `t`.
#[allow(clippy::too_many_arguments, reason = "contexte de rendu d'un calque")]
fn draw_particles(
    project: &Project,
    comp: &Composition,
    layer: &Layer,
    p: &kinetik_core::ParticleLayer,
    t: f64,
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
    affine: Affine,
    depth: u32,
) {
    use crate::particles as pt;
    use kinetik_core::Bursts;
    let tempo = comp.tempo.as_ref();
    // Rafales en temps du calque.
    let bursts: Vec<f64> = match &p.bursts {
        Bursts::None => Vec::new(),
        Bursts::Beats { every, .. } => {
            let tp = tempo.copied().unwrap_or_default();
            let every = every.max(0.125);
            let last = tp.secs_to_beats(comp.duration);
            (0..)
                .map(|k| f64::from(k) * every)
                .take_while(|&b| b <= last)
                .map(|b| layer.local_time(tp.beats_to_secs(b), tempo))
                .collect()
        }
        Bursts::Hits { kind, .. } => comp
            .hit_times(*kind)
            .iter()
            .map(|&h| layer.local_time(h, tempo))
            .collect(),
    };
    let mut births = pt::births(p, t, |u| kinetik_anim::value_at(&p.rate, u, tempo), &bursts);
    if births.len() > pt::MAX_ALIVE {
        births.drain(..births.len() - pt::MAX_ALIVE);
    }
    // Contours du calque émetteur, relevés au besoin (une fois par dixième de seconde).
    let emitter = match &p.emitter {
        kinetik_core::Emitter::Layer(id) => comp
            .layer_index(*id)
            .filter(|&i| !matches!(comp.layers[i].kind, LayerKind::Particles(_))),
        _ => None,
    };
    let me = layer.id.and_then(|id| comp.layer_index(id));
    let mut cache: std::collections::HashMap<i64, Option<std::rc::Rc<pt::Outline>>> =
        std::collections::HashMap::new();
    let mut outline = |q: f64| -> Option<std::rc::Rc<pt::Outline>> {
        let i = emitter?;
        cache
            .entry((q * 10.0).round() as i64)
            .or_insert_with(|| {
                let source = &comp.layers[i];
                let comp_t = layer.comp_time(q, tempo);
                let world = world_matrices(comp, comp_t);
                // Repère de l'émetteur → repère du calque de particules.
                let to_here = me
                    .and_then(|m| world.get(m))
                    .map_or(Affine::IDENTITY, |m| affine_from_mat4(*m).inverse())
                    * affine_from_mat4(*world.get(i)?);
                let mut o = pt::Outline::default();
                let local = source.local_time(comp_t, tempo);
                draw_layer(
                    project,
                    comp,
                    source,
                    local,
                    0.0,
                    &mut o,
                    ctx,
                    to_here,
                    depth + 1,
                );
                (!o.is_empty()).then(|| std::rc::Rc::new(o))
            })
            .clone()
    };
    let alive: Vec<pt::Particle> = births
        .iter()
        .filter_map(|&b| {
            let spawn = pt::spawn_point(p, b, &mut outline)?;
            pt::simulate(p, b, t, spawn)
        })
        .collect();
    for q in &alive {
        pt::draw(scene, p, q, affine);
    }
}

/// Boîte englobante d'un calque à l'instant de comp `t`, dans le repère **du calque** (avant son
/// transform) : poignées et sélection du viewer. `None` pour un calque sans contenu dessiné
/// (nul, audio…).
pub fn layer_bounds(
    project: &Project,
    comp: &Composition,
    layer: &Layer,
    t: f64,
    fonts: &mut FontDb,
) -> Option<Rect> {
    use vello::kurbo::Shape as _;
    let tempo = comp.tempo.as_ref();
    let local_t = layer.local_time(t, tempo);
    match &layer.kind {
        LayerKind::Solid(solid) => {
            let (w, h) = solid.size.unwrap_or(comp.size);
            Some(Rect::new(0.0, 0.0, f64::from(w), f64::from(h)))
        }
        LayerKind::Comp(id) => project.comps.get(id).map(comp_rect),
        // Calque d'effets : la taille de la comp, comme un solide (AE).
        LayerKind::Adjustment | LayerKind::Particles(_) => Some(comp_rect(comp)),
        LayerKind::Footage(id) => {
            let (w, h) = footage_size(project, comp, id);
            Some(Rect::new(0.0, 0.0, f64::from(w), f64::from(h)))
        }
        LayerKind::Shape(shape) => evaluate_shape(shape, local_t, tempo)
            .iter()
            .map(|op| {
                let r = (op.transform * op.path.clone()).bounding_box();
                match &op.style {
                    PaintStyle::Stroke(s) => {
                        let scale = op.transform.as_coeffs();
                        let k = (scale[0] * scale[3] - scale[1] * scale[2]).abs().sqrt();
                        r.inflate(s.width * k / 2.0, s.width * k / 2.0)
                    }
                    PaintStyle::Fill(_) => r,
                }
            })
            .reduce(|a, b| a.union(b)),
        LayerKind::Text(text) => {
            let size = kinetik_anim::value_at(&text.size, local_t, tempo);
            if size <= 0.0 || text.text.is_empty() {
                return None;
            }
            let style = kinetik_text::TextStyle {
                text: &text.text,
                font: &text.font,
                weight: text.weight,
                italic: text.italic,
                size,
                tracking: kinetik_anim::value_at(&text.tracking, local_t, tempo),
                leading: text.leading,
                align: text.align,
                vertical: text.vertical,
                box_size: text.box_size,
            };
            let b = kinetik_text::layout_text(fonts, &style).bounds();
            Some(Rect::new(b.x0, b.y0, b.x1, b.y1))
        }
        _ => None,
    }
}

/// Déplacement maximal (px, repère `base`) des calques à motion blur de `comp` entre les temps
/// de comp `t0` et `t1`, précomps comprises : sonde le point d'ancrage et quatre points à
/// 100 px autour (translation, rotation, échelle). Les calques 3D sont approchés en affine.
pub(crate) fn motion_px(
    project: &Project,
    comp: &Composition,
    t0: f64,
    t1: f64,
    base: Affine,
    depth: u32,
) -> f64 {
    let tempo = comp.tempo.as_ref();
    let (w0, w1) = (world_matrices(comp, t0), world_matrices(comp, t1));
    let mut m: f64 = 0.0;
    for (i, l) in comp.layers.iter().enumerate() {
        if !l.switches.motion_blur || !l.switches.visible {
            continue;
        }
        let a0 = base * affine_from_mat4(w0[i]);
        let a1 = base * affine_from_mat4(w1[i]);
        let anchor = kinetik_anim::value_at(&l.transform.anchor, l.local_time(t0, tempo), tempo);
        for (dx, dy) in [
            (0.0, 0.0),
            (100.0, 0.0),
            (0.0, 100.0),
            (-100.0, 0.0),
            (0.0, -100.0),
        ] {
            let p = vello::kurbo::Point::new(anchor.x + dx, anchor.y + dy);
            m = m.max((a1 * p - a0 * p).hypot());
        }
        if let LayerKind::Comp(id) = &l.kind
            && let Some(inner) = project.comps.get(id).filter(|_| depth < MAX_PRECOMP_DEPTH)
        {
            let (l0, l1) = (l.local_time(t0, tempo), l.local_time(t1, tempo));
            m = m.max(motion_px(project, inner, l0, l1, a0, depth + 1));
        }
    }
    m
}

/// Décalages (s) des sous-images de motion blur de `comp` à `t` : `[0]` sans motion blur ou
/// si rien ne bouge ; sinon selon l'obturateur, en nombre fixe ou adapté à la vitesse (2 px
/// par échantillon, au plus `samples`).
pub fn shutter_offsets(project: &Project, comp: &Composition, t: f64) -> Vec<f64> {
    let mb = comp.motion_blur;
    if !mb.enabled {
        return vec![0.0];
    }
    let fps = comp.fps.fps();
    let n = if mb.adaptive {
        let start = mb.shutter_phase / 360.0 / fps;
        let end = start + mb.shutter_angle / 360.0 / fps;
        let px = motion_px(project, comp, t + start, t + end, Affine::IDENTITY, 0);
        ((px / 2.0).ceil() as u32).clamp(1, mb.samples.max(1))
    } else {
        mb.samples.max(1)
    };
    if n <= 1 {
        vec![0.0]
    } else {
        mb.offsets(fps, n)
    }
}

/// Scène Vello de `comp` à l'instant `t` (temps de comp, s), fond de comp compris. Les
/// caractères sans glyphe rencontrés sont ajoutés à `missing` (sans doublon).
pub fn build_scene(
    project: &Project,
    comp: &Composition,
    t: f64,
    fonts: &mut FontDb,
    missing: &mut Vec<char>,
) -> Frame {
    build_scene_at(project, comp, t, 0.0, fonts, missing, None)
}

/// Sous-image de motion blur : comme [`build_scene`], les calques dont le switch motion blur est
/// actif étant évalués à `t + delta`.
pub fn build_scene_at(
    project: &Project,
    comp: &Composition,
    t: f64,
    delta: f64,
    fonts: &mut FontDb,
    missing: &mut Vec<char>,
    hook: Option<&dyn kinetik_anim::TransformHook>,
) -> Frame {
    build_scene_scaled(project, comp, t, delta, 1.0, fonts, missing, hook)
}

/// Comme [`build_scene_at`], à la résolution `scale` (1 : pleine, 0,5 : moitié…) : la scène
/// est réduite à la racine, rendus hors écran et rayons de flou compris (aperçu en résolution
/// réduite d'AE, `08-interface-et-raccourcis.md` §1). La cible fait
/// [`scaled_size`]`(comp.size, scale)`.
#[allow(clippy::too_many_arguments, reason = "paramètres du rendu d'une image")]
pub fn build_scene_scaled(
    project: &Project,
    comp: &Composition,
    t: f64,
    delta: f64,
    scale: f64,
    fonts: &mut FontDb,
    missing: &mut Vec<char>,
    hook: Option<&dyn kinetik_anim::TransformHook>,
) -> Frame {
    build_scene_with(project, comp, t, delta, scale, fonts, missing, hook, None)
}

/// Comme [`build_scene_scaled`], avec les images des calques métrage.
#[allow(clippy::too_many_arguments, reason = "paramètres du rendu d'une image")]
pub(crate) fn build_scene_with(
    project: &Project,
    comp: &Composition,
    t: f64,
    delta: f64,
    scale: f64,
    fonts: &mut FontDb,
    missing: &mut Vec<char>,
    hook: Option<&dyn kinetik_anim::TransformHook>,
    footage: Option<&dyn crate::footage::FootageSource>,
) -> Frame {
    let mut scene = Scene::new();
    let mut offscreen = Vec::new();
    let (w, h) = scaled_size(comp.size, scale);
    let mut ctx = TextCtx {
        fonts,
        missing,
        offscreen: &mut offscreen,
        out: Rect::new(0.0, 0.0, f64::from(w), f64::from(h)),
        hook,
        footage,
    };
    // Le fond fait partie de la composition (les modes de fusion s'y appliquent, comme sur le
    // fond d'une page dans la référence ; un Stencil le découpe aussi).
    build_comp(
        project,
        comp,
        t,
        delta,
        &mut scene,
        &mut ctx,
        Affine::scale(scale),
        0,
    );
    Frame { scene, offscreen }
}

/// Taille de l'image d'une comp de taille `size` rendue à la résolution `scale` (au moins
/// 1 pixel, arrondie au pixel supérieur comme AE).
pub fn scaled_size(size: (u32, u32), scale: f64) -> (u32, u32) {
    let f = |v: u32| ((f64::from(v) * scale).ceil() as u32).max(1);
    if (scale - 1.0).abs() < 1e-12 {
        size
    } else {
        (f(size.0), f(size.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_converted_to_srgb() {
        let c = to_peniko(Color::from_hex("#FF7300").unwrap(), 0.5);
        let [r, g, b, a] = c.components;
        assert!((r - 1.0).abs() < 1e-6 && (g - 115.0 / 255.0).abs() < 1e-4 && b == 0.0);
        assert!((a - 0.5).abs() < 1e-6);
        assert_eq!(
            to_peniko(Color::linear(2.0, -1.0, 0.5, 1.0), 3.0).components[3],
            1.0
        );
    }

    /// La boîte d'un calque métrage est celle de son asset (taille de la comp sinon) : sans elle,
    /// les effets hors écran (flous, caches) ne dessinaient rien.
    #[test]
    fn footage_bounds_use_asset_size() {
        use kinetik_core::{Asset, FrameRate};
        let comp = Composition::new("c", (1080, 1920), FrameRate(30, 1), 1.0);
        let mut project = Project::new();
        project.assets.insert(
            "v".into(),
            Asset {
                path: "v.mp4".into(),
                sha256: None,
                size: Some((1920, 1080)),
                ..Default::default()
            },
        );
        let mut fonts = FontDb::bundled_only().unwrap();
        let l = Layer::new("v", LayerKind::Footage("v".into()));
        assert_eq!(
            layer_bounds(&project, &comp, &l, 0.0, &mut fonts),
            Some(Rect::new(0.0, 0.0, 1920.0, 1080.0))
        );
        let other = Layer::new("w", LayerKind::Footage("absent".into()));
        assert_eq!(
            layer_bounds(&project, &comp, &other, 0.0, &mut fonts),
            Some(Rect::new(0.0, 0.0, 1080.0, 1920.0))
        );
    }

    #[test]
    fn adaptive_samples_follow_speed() {
        use kinetik_core::{FrameRate, Keyframe, Property, Transform};
        let mut comp = Composition::new("c", (100, 100), FrameRate(30, 1), 1.0);
        comp.motion_blur.enabled = true;
        let mut l = Layer::new("n", LayerKind::Null);
        l.switches.motion_blur = true;
        l.transform = Transform {
            position: Property::Animated(vec![
                Keyframe::at(0.0, glam::DVec2::ZERO),
                Keyframe::at(1.0, glam::DVec2::new(600.0, 0.0)),
            ]),
            ..Transform::default()
        };
        comp.layers.push(l);
        let project = Project::new();
        // 600 px/s, fenêtre de 1/60 s : 10 px → 5 échantillons.
        assert_eq!(shutter_offsets(&project, &comp, 0.5).len(), 5);
        // Immobile (après la dernière clé) : une seule image, à l'instant exact.
        assert_eq!(shutter_offsets(&project, &comp, 2.0), vec![0.0]);
        // Sans switch : rien ne bouge pour le motion blur.
        comp.layers[0].switches.motion_blur = false;
        assert_eq!(shutter_offsets(&project, &comp, 0.5), vec![0.0]);
    }

    #[test]
    fn blend_mode_mapping() {
        assert_eq!(
            blend_mode(BlendMode::Normal),
            PenikoBlend::new(Mix::Normal, Compose::SrcOver)
        );
        assert_eq!(
            blend_mode(BlendMode::Add),
            PenikoBlend::new(Mix::Normal, Compose::Plus)
        );
        assert_eq!(blend_mode(BlendMode::Multiply).mix, Mix::Multiply);
    }
}
