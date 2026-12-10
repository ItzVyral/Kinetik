//! Construction de la scène Vello d'une composition à l'instant `t` : fonction **pure** du projet
//! et du temps (aucun état de lecture), cf. `CLAUDE.md` (déterminisme).
//!
//! Espace de composition : les couleurs du modèle sont linéaires ; elles sont converties en sRGB à
//! l'entrée de Vello, qui fusionne en sRGB — le comportement par défaut d'After Effects (« blend
//! colors using 1.0 gamma » désactivé) et des navigateurs, donc de la vidéo de référence. Une
//! option de fusion linéaire viendra avec les effets (phase 8).

use crate::text::{TextCtx, draw_text};
use kinetik_anim::{evaluate_transform, world_matrices};
use kinetik_core::{
    BlendMode, BlurDimensions, Color, Composition, Effect, FillRule, Gradient, Layer, LayerKind,
    Mask, MaskMode, Project, Tempo,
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
    };
    let compose = if b == BlendMode::Add {
        Compose::Plus
    } else {
        Compose::SrcOver
    };
    PenikoBlend::new(mix, compose)
}

fn fill_rule(r: FillRule) -> Fill {
    match r {
        FillRule::NonZero => Fill::NonZero,
        FillRule::EvenOdd => Fill::EvenOdd,
    }
}

fn draw_op(scene: &mut Scene, layer_affine: Affine, op: &DrawOp) {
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
/// leur couverture combinée (Add, Subtract, Intersect, inversion, opacité) est composée en
/// `DestIn` (`01-concepts-fondamentaux.md` §5).
fn apply_masks(
    scene: &mut Scene,
    masks: &[Mask],
    t: f64,
    tempo: Option<&Tempo>,
    layer_affine: Affine,
    base: Affine,
    bounds: &Rect,
) {
    let white = peniko::Color::WHITE;
    scene.push_layer(Fill::NonZero, compose(Compose::DestIn), 1.0, base, bounds);
    if kinetik_core::mask::starts_full(masks) {
        scene.fill(Fill::NonZero, base, white, None, bounds);
    }
    for m in masks.iter().filter(|m| m.mode != MaskMode::None) {
        let op = (kinetik_anim::value_at(&m.opacity, t, tempo) / 100.0).clamp(0.0, 1.0) as f32;
        let path = kinetik_shapes::to_bez_path(&kinetik_anim::value_at(&m.path, t, tempo));
        let mode = match m.mode {
            MaskMode::Add | MaskMode::None => Compose::SrcOver,
            MaskMode::Subtract => Compose::DestOut,
            MaskMode::Intersect => Compose::DestIn,
        };
        scene.push_layer(Fill::NonZero, compose(mode), op, base, bounds);
        if m.inverted {
            scene.fill(Fill::NonZero, base, white, None, bounds);
            scene.push_layer(Fill::NonZero, compose(Compose::DestOut), 1.0, base, bounds);
            scene.fill(Fill::NonZero, layer_affine, white, None, &path);
            scene.pop_layer();
        } else {
            scene.fill(Fill::NonZero, layer_affine, white, None, &path);
        }
        scene.pop_layer();
    }
    scene.pop_layer();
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
            LayerKind::Solid(_) | LayerKind::Shape(_) | LayerKind::Text(_) | LayerKind::Comp(_)
        )
}

fn build_comp(
    project: &Project,
    comp: &Composition,
    t: f64,
    scene: &mut Scene,
    ctx: &mut TextCtx<'_>,
    base: Affine,
    depth: u32,
) {
    let tempo = comp.tempo.as_ref();
    let world = world_matrices(comp, t);
    let any_solo = comp.layers.iter().any(|l| l.switches.solo);
    let bounds = comp_rect(comp);

    // layers[0] est au-dessus : on dessine du dernier au premier.
    for (layer, matrix) in comp.layers.iter().zip(&world).rev() {
        if !layer_is_drawn(layer, comp, t, any_solo) {
            continue;
        }
        let local_t = layer.local_time(t, tempo);
        let opacity =
            (evaluate_transform(&layer.transform, local_t, tempo).opacity / 100.0).clamp(0.0, 1.0);
        if opacity <= 0.0 {
            continue;
        }
        let affine = base * affine_from_mat4(*matrix);
        let masked = layer.masks.iter().any(|m| m.mode != MaskMode::None);
        let sigma = blur_sigma(layer, local_t, tempo, affine);
        let blurred = sigma.0 > 0.1 || sigma.1 > 0.1;
        let isolated = opacity < 1.0 || layer.blend != BlendMode::Normal || masked || blurred;
        if isolated {
            scene.push_layer(
                Fill::NonZero,
                blend_mode(layer.blend),
                opacity as f32,
                base,
                &bounds,
            );
        }
        if blurred {
            // Flou : le calque (masques compris) est rendu hors écran dans sa boîte élargie de
            // 3σ, flouté sur le GPU, puis posé comme une image.
            if let Some(off) = offscreen_layer(
                project, comp, layer, t, local_t, ctx, affine, base, depth, sigma,
            ) {
                let at = Affine::translate((f64::from(off.x), f64::from(off.y)));
                scene.draw_image(&off.image, at);
                ctx.offscreen.push(off);
            }
        } else {
            draw_layer(project, comp, layer, local_t, scene, ctx, affine, depth);
            if masked {
                apply_masks(scene, &layer.masks, local_t, tempo, affine, base, &bounds);
            }
        }
        if isolated {
            scene.pop_layer();
        }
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
fn blur_sigma(layer: &Layer, t: f64, tempo: Option<&Tempo>, affine: Affine) -> (f64, f64) {
    let c = affine.as_coeffs();
    let scale = (c[0] * c[3] - c[1] * c[2]).abs().sqrt();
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

/// Prépare le rendu hors écran d'un calque flouté ; `None` s'il est vide ou hors champ.
#[allow(clippy::too_many_arguments, reason = "contexte de rendu d'une comp")]
fn offscreen_layer(
    project: &Project,
    comp: &Composition,
    layer: &Layer,
    t: f64,
    local_t: f64,
    ctx: &mut TextCtx<'_>,
    affine: Affine,
    base: Affine,
    depth: u32,
    sigma: (f64, f64),
) -> Option<Offscreen> {
    let local = layer_bounds(project, comp, layer, t, ctx.fonts)?;
    // Zone : boîte du calque en sortie, élargie de 3σ, limitée à la sortie élargie de 3σ (un
    // contenu juste hors champ déborde dans l'image en se floutant).
    let (mx, my) = (3.0 * sigma.0 + 2.0, 3.0 * sigma.1 + 2.0);
    let zone = affine
        .transform_rect_bbox(local)
        .inflate(mx, my)
        .intersect(ctx.out.inflate(mx, my));
    if zone.width() < 1.0 || zone.height() < 1.0 {
        return None;
    }
    let (x0, y0) = (zone.x0.floor(), zone.y0.floor());
    let (width, height) = ((zone.x1.ceil() - x0) as u32, (zone.y1.ceil() - y0) as u32);
    let shift = Affine::translate((-x0, -y0));
    let mut sub = Scene::new();
    let tempo = comp.tempo.as_ref();
    draw_layer(
        project,
        comp,
        layer,
        local_t,
        &mut sub,
        ctx,
        shift * affine,
        depth,
    );
    if layer.masks.iter().any(|m| m.mode != MaskMode::None) {
        let bounds = shift * base;
        apply_masks(
            &mut sub,
            &layer.masks,
            local_t,
            tempo,
            shift * affine,
            bounds,
            &comp_rect(comp),
        );
    }
    Some(Offscreen {
        scene: sub,
        x: x0 as i32,
        y: y0 as i32,
        width,
        height,
        sigma,
        image: peniko::ImageData {
            // Contenu vide : la texture floutée le remplace au rendu (`override_image`).
            data: peniko::Blob::new(std::sync::Arc::new(Vec::<u8>::new())),
            format: peniko::ImageFormat::Rgba8,
            alpha_type: peniko::ImageAlphaType::Alpha,
            width,
            height,
        },
    })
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
        _ => comp.size,
    };
    (f64::from(w), f64::from(h))
}

/// Effet `Turbulence` : la tuile de bruit répétée remplit la boîte du calque.
fn draw_turbulence(
    scene: &mut Scene,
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
    scene: &mut Scene,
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
        LayerKind::Comp(id) => {
            if let Some(inner) = project.comps.get(id).filter(|_| depth < MAX_PRECOMP_DEPTH) {
                // Une précomposition est découpée à ses propres dimensions, comme dans AE.
                scene.push_clip_layer(Fill::NonZero, affine, &comp_rect(inner));
                build_comp(project, inner, local_t, scene, ctx, affine, depth + 1);
                scene.pop_layer();
            }
        }
        _ => {}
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

/// Scène Vello de `comp` à l'instant `t` (temps de comp, s), fond de comp compris. Les
/// caractères sans glyphe rencontrés sont ajoutés à `missing` (sans doublon).
pub fn build_scene(
    project: &Project,
    comp: &Composition,
    t: f64,
    fonts: &mut FontDb,
    missing: &mut Vec<char>,
) -> Frame {
    let mut scene = Scene::new();
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        to_peniko(comp.bg, 1.0),
        None,
        &comp_rect(comp),
    );
    let mut offscreen = Vec::new();
    let mut ctx = TextCtx {
        fonts,
        missing,
        offscreen: &mut offscreen,
        out: comp_rect(comp),
    };
    build_comp(project, comp, t, &mut scene, &mut ctx, Affine::IDENTITY, 0);
    Frame { scene, offscreen }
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
