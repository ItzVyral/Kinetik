//! Rendu des calques texte : mise en page (`kinetik-text`), état animé des caractères
//! (`kinetik-anim`), puis glyphes en chemins dans la scène Vello.
//!
//! Peinture comme `-webkit-text-stroke` (référence) : contour centré sur le tracé, dessiné
//! par-dessus le remplissage (ou dessous si `over_fill = false`), caractère par caractère ; un
//! caractère semi-transparent est isolé (son contour et son remplissage ne se voient pas l'un à
//! travers l'autre). Dégradé par caractère : boîte du caractère, angle CSS.

use crate::canvas::Canvas;
use crate::scene::to_peniko;
use glam::{DMat3, DVec2};
use kinetik_anim::{CharInfo, CharState, Reveal, TextFrame, value_at};
use kinetik_core::{Color, Gradient, Tempo, TextLayer, WipeDirection};
use kinetik_text::{FontDb, LaidChar, PlacedGlyph, TextLayout, TextStyle, layout_text};
use vello::kurbo::{Affine, Point, Rect, Stroke};
use vello::peniko::{self, BlendMode, Compose, Fill, Mix};

/// Ressources partagées par le rendu des textes d'une image.
pub(crate) struct TextCtx<'a> {
    pub fonts: &'a mut FontDb,
    /// Caractères sans glyphe rencontrés (tofu), sans doublon.
    pub missing: &'a mut Vec<char>,
    /// Rendus hors écran (calques floutés) à exécuter avant la scène.
    pub offscreen: &'a mut Vec<crate::scene::Offscreen>,
    /// Rectangle de sortie (comp racine).
    pub out: vello::kurbo::Rect,
    /// Expressions des transforms.
    pub hook: Option<&'a dyn kinetik_anim::TransformHook>,
    /// Images des calques métrage (absent : ils ne sont pas dessinés).
    pub footage: Option<&'a dyn crate::footage::FootageSource>,
}

fn affine(m: DMat3) -> Affine {
    Affine::new([
        m.x_axis.x, m.x_axis.y, m.y_axis.x, m.y_axis.y, m.z_axis.x, m.z_axis.y,
    ])
}

/// Extrémités d'un `linear-gradient(angle)` CSS sur une boîte.
fn css_gradient_line(b: Rect, angle_deg: f64) -> (Point, Point) {
    let a = angle_deg.to_radians();
    let dir = DVec2::new(a.sin(), -a.cos());
    let half = (b.width() * a.sin().abs() + b.height() * a.cos().abs()) / 2.0;
    let c = b.center();
    let c = DVec2::new(c.x, c.y);
    let (p0, p1) = (c - dir * half, c + dir * half);
    (Point::new(p0.x, p0.y), Point::new(p1.x, p1.y))
}

fn gradient_brush(stops: &Gradient, b: Rect, angle: f64, opacity: f64) -> peniko::Brush {
    let (p0, p1) = css_gradient_line(b, angle);
    let stops: Vec<(f32, peniko::Color)> = stops
        .0
        .iter()
        .map(|(o, c)| (*o as f32, to_peniko(*c, opacity)))
        .collect();
    peniko::Gradient::new_linear(p0, p1)
        .with_stops(stops.as_slice())
        .into()
}

/// Portion d'une boîte révélée par un balayage (étendue sans limite dans l'autre axe).
fn reveal_rect(b: Rect, r: &Reveal) -> Rect {
    const FAR: f64 = 1.0e6;
    let a = r.amount.clamp(0.0, 1.0);
    match r.direction {
        WipeDirection::LeftToRight => Rect::new(-FAR, -FAR, b.x0 + a * b.width(), FAR),
        WipeDirection::RightToLeft => Rect::new(b.x1 - a * b.width(), -FAR, FAR, FAR),
        WipeDirection::TopToBottom => Rect::new(-FAR, -FAR, FAR, b.y0 + a * b.height()),
        WipeDirection::BottomToTop => Rect::new(-FAR, b.y1 - a * b.height(), FAR, FAR),
    }
}

/// Segment `[from, to]` d'une boîte le long d'une direction.
fn span_rect(b: Rect, direction: WipeDirection, from: f64, to: f64) -> Rect {
    let (from, to) = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0));
    match direction {
        WipeDirection::LeftToRight => {
            Rect::new(b.x0 + from * b.width(), b.y0, b.x0 + to * b.width(), b.y1)
        }
        WipeDirection::RightToLeft => {
            Rect::new(b.x1 - to * b.width(), b.y0, b.x1 - from * b.width(), b.y1)
        }
        WipeDirection::TopToBottom => {
            Rect::new(b.x0, b.y0 + from * b.height(), b.x1, b.y0 + to * b.height())
        }
        WipeDirection::BottomToTop => {
            Rect::new(b.x0, b.y1 - to * b.height(), b.x1, b.y1 - from * b.height())
        }
    }
}

/// Noyau de flou gaussien d'écart type `sigma` px (`blur(σ)` CSS) en copies décalées :
/// un centre et des anneaux jusqu'à 3σ, poids = gaussienne × aire de l'anneau, normalisés.
/// En dessous de 0,1 px : une seule copie (pas de flou), comme la référence.
pub(crate) fn blur_taps(sigma: f64) -> Vec<(DVec2, f64)> {
    if sigma.is_nan() || sigma <= 0.1 {
        return vec![(DVec2::ZERO, 1.0)];
    }
    let rings = (sigma / 2.0).ceil().clamp(1.0, 4.0) as usize;
    let h = 3.0 * sigma / rings as f64;
    let g = |r: f64| (-(r * r) / (2.0 * sigma * sigma)).exp();
    let mut taps = vec![(
        DVec2::ZERO,
        g(0.0) * std::f64::consts::PI * (h / 2.0).powi(2),
    )];
    for k in 1..=rings {
        let r = k as f64 * h;
        let n = 8 * k;
        let w = g(r) * std::f64::consts::TAU * r * h / n as f64;
        // Anneaux impairs tournés d'un demi-pas : moins de motifs réguliers.
        let phase = if k % 2 == 1 { 0.5 } else { 0.0 };
        for j in 0..n {
            let a = std::f64::consts::TAU * (j as f64 + phase) / n as f64;
            taps.push((DVec2::new(a.cos(), a.sin()) * r, w));
        }
    }
    let total: f64 = taps.iter().map(|t| t.1).sum();
    // Variance par axe ramenée exactement à σ² (discrétisation grossière des petits flous).
    let var: f64 = taps.iter().map(|&(d, w)| d.x * d.x * w / total).sum();
    let k = if var > 0.0 { sigma / var.sqrt() } else { 1.0 };
    taps.iter().map(|&(d, w)| (d * k, w / total)).collect()
}

/// Pivot d'un caractère : fraction de sa boîte, ou centre de la chasse sur la ligne de base (AE).
fn pivot(c: &LaidChar, char_origin: Option<DVec2>, vertical: bool) -> DVec2 {
    match char_origin {
        Some(f) => DVec2::new(
            c.bounds.x0 + f.x * c.bounds.width(),
            c.bounds.y0 + f.y * c.bounds.height(),
        ),
        None if vertical => DVec2::new(c.origin.x, c.origin.y + c.advance / 2.0),
        None => DVec2::new(c.origin.x + c.advance / 2.0, c.origin.y),
    }
}

/// Décalages dus à l'interlettrage animé : chaque caractère pousse les suivants de sa ligne,
/// puis la ligne est réalignée (centre : moitié, droite : totalité), comme AE.
fn tracking_shifts(
    layout: &TextLayout,
    frame: &TextFrame,
    align: kinetik_core::TextAlign,
) -> Vec<f64> {
    let mut shifts = vec![0.0; layout.chars.len()];
    let mut line_totals = vec![0.0; layout.lines.max(1)];
    for (i, (c, s)) in layout.chars.iter().zip(&frame.chars).enumerate() {
        let line = c.line.min(line_totals.len() - 1);
        shifts[i] = line_totals[line];
        line_totals[line] += s.tracking / 1000.0 * layout.size;
    }
    let factor = match align {
        kinetik_core::TextAlign::Left => 0.0,
        kinetik_core::TextAlign::Center => 0.5,
        kinetik_core::TextAlign::Right => 1.0,
    };
    for (i, c) in layout.chars.iter().enumerate() {
        shifts[i] -= factor * line_totals[c.line.min(line_totals.len() - 1)];
    }
    shifts
}

/// Texte affiché pour un caractère : substitution (Glitch, Decode) ou Character Offset.
fn displayed_text(c: &LaidChar, s: &CharState) -> Option<String> {
    if let Some(r) = &s.replace {
        return (r != &c.text).then(|| r.clone());
    }
    if s.char_offset != 0 && !c.is_space {
        let shifted: String = c
            .text
            .chars()
            .map(|ch| kinetik_anim::offset_char(ch, s.char_offset))
            .collect();
        return (shifted != c.text).then_some(shifted);
    }
    None
}

/// Glyphes d'un texte de substitution, centrés sur la chasse du caractère d'origine.
fn substitute_glyphs(
    ctx: &mut TextCtx<'_>,
    style: &TextStyle<'_>,
    c: &LaidChar,
    text: &str,
    vertical: bool,
) -> Vec<PlacedGlyph> {
    let sub = layout_text(
        ctx.fonts,
        &TextStyle {
            text,
            align: kinetik_core::TextAlign::Left,
            box_size: None,
            ..style.clone()
        },
    );
    for m in &sub.missing {
        if !ctx.missing.contains(m) {
            ctx.missing.push(*m);
        }
    }
    let Some(first) = sub.chars.first() else {
        return Vec::new();
    };
    let shift = if vertical {
        DVec2::new(0.0, (c.advance - first.advance) / 2.0)
    } else {
        DVec2::new((c.advance - first.advance) / 2.0, 0.0)
    };
    first
        .glyphs
        .iter()
        .map(|g| PlacedGlyph {
            offset: g.offset + shift,
            ..g.clone()
        })
        .collect()
}

enum Paint<'a> {
    Fill(peniko::Brush),
    Stroke(peniko::Brush, &'a Stroke),
}

fn draw_glyphs(
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
    glyphs: &[PlacedGlyph],
    origin: DVec2,
    size: f64,
    char_affine: Affine,
    paint: &Paint<'_>,
) {
    for g in glyphs {
        let Some(path) = ctx.fonts.glyph_outline(&g.font, g.id) else {
            continue;
        };
        let s = g.scale(size);
        let p = origin + g.offset;
        let local = Affine::translate((p.x, p.y)) * Affine::scale(s);
        let transform = char_affine * local;
        // Le pinceau reste dans l'espace du caractère (et non des unités de fonte).
        let brush_transform = Some(local.inverse());
        match paint {
            Paint::Fill(brush) => scene.fill(
                Fill::NonZero,
                transform,
                brush,
                brush_transform,
                path.as_ref(),
            ),
            Paint::Stroke(brush, stroke) => {
                let mut st = (*stroke).clone();
                st.width /= s;
                scene.stroke(&st, transform, brush, brush_transform, path.as_ref());
            }
        }
    }
}

/// Dessine un calque texte à son temps local `t`, dans l'espace `layer_affine`.
pub(crate) fn draw_text(
    scene: &mut dyn Canvas,
    ctx: &mut TextCtx<'_>,
    layer: &TextLayer,
    t: f64,
    tempo: Option<&Tempo>,
    layer_affine: Affine,
) {
    let size = value_at(&layer.size, t, tempo);
    if size <= 0.0 || layer.text.is_empty() {
        return;
    }
    let style = TextStyle {
        text: &layer.text,
        font: &layer.font,
        weight: layer.weight,
        italic: layer.italic,
        size,
        tracking: value_at(&layer.tracking, t, tempo),
        leading: layer.leading,
        align: layer.align,
        vertical: layer.vertical,
        box_size: layer.box_size,
    };
    let layout = layout_text(ctx.fonts, &style);
    for m in &layout.missing {
        if !ctx.missing.contains(m) {
            ctx.missing.push(*m);
        }
    }

    let base_fill: Option<Color> = layer.fill.as_ref().map(|p| value_at(p, t, tempo));
    let gradient = layer
        .gradient
        .as_ref()
        .map(|g| (value_at(&g.stops, t, tempo), g));
    let stroke = layer.stroke.as_ref().map(|s| {
        (
            value_at(&s.color, t, tempo),
            value_at(&s.width, t, tempo),
            s.over_fill,
        )
    });

    let infos: Vec<CharInfo> = layout
        .chars
        .iter()
        .map(|c| CharInfo {
            is_space: c.is_space,
            word: c.word,
            line: c.line,
        })
        .collect();
    let frame =
        kinetik_anim::evaluate_text(layer, &infos, t, tempo, base_fill, stroke.map(|s| s.0));
    let shifts = tracking_shifts(&layout, &frame, layer.align);
    let text_box = layout.bounds();

    // Échelle globale (Kinetic hit) autour du centre du texte.
    let mut base = layer_affine;
    if frame.effects.scale != 1.0 {
        let c = text_box.center();
        base = base
            * Affine::translate((c.x, c.y))
            * Affine::scale(frame.effects.scale)
            * Affine::translate((-c.x, -c.y));
    }
    let reveal = frame.effects.reveal.filter(|r| r.amount < 1.0);
    if let Some(r) = &reveal {
        if r.amount <= 0.0 {
            draw_overlays(scene, &frame, text_box, size, base, &layout);
            return;
        }
        scene.push_clip_layer(base, &reveal_rect(text_box, r));
    }

    for (i, c) in layout.chars.iter().enumerate() {
        let Some(state) = frame.chars.get(i) else {
            break;
        };
        if state.is_hidden() || (c.glyphs.is_empty() && state.replace.is_none()) {
            continue;
        }
        let substituted = displayed_text(c, state)
            .map(|txt| substitute_glyphs(ctx, &style, c, &txt, layout.vertical));
        let glyphs = substituted.as_deref().unwrap_or(&c.glyphs);
        let shift = if layout.vertical {
            DVec2::new(0.0, shifts[i])
        } else {
            DVec2::new(shifts[i], 0.0)
        };
        let m = DMat3::from_translation(shift)
            * state.matrix(pivot(c, layer.char_origin, layout.vertical));
        let char_affine = base * affine(m);
        let char_box = c.bounds + vello::kurbo::Vec2::new(shift.x, shift.y);

        // Flou par caractère (`filter: blur()` de la référence, seuil 0,1 px) : copies
        // décalées pondérées par une gaussienne, sommées (Plus) dans une couche isolée.
        let taps = blur_taps(state.blur);
        let blurred = taps.len() > 1;
        let isolate = state.opacity < 1.0 || blurred;
        let alpha = if isolate { 1.0 } else { state.opacity };
        let margin = size + 3.0 * state.blur;
        if isolate {
            scene.push_layer(
                BlendMode::default(),
                state.opacity as f32,
                char_affine,
                &char_box.inflate(margin, margin),
            );
        }

        // Remplissage : couleur imposée par l'animation, sinon dégradé, sinon couleur du calque.
        let fill_paint = match (state.fill, &gradient, base_fill) {
            (Some(col), _, _) => Some(Paint::Fill(to_peniko(col, alpha).into())),
            (None, Some((stops, g)), _) => {
                let b = if g.per_char { char_box } else { text_box };
                Some(Paint::Fill(gradient_brush(stops, b, g.angle, alpha)))
            }
            (None, None, Some(col)) => Some(Paint::Fill(to_peniko(col, alpha).into())),
            (None, None, None) => None,
        };
        let stroke_style;
        let stroke_paint = match stroke {
            Some((col, width, _)) if width + state.stroke_width > 0.0 => {
                stroke_style = Stroke::new(width + state.stroke_width);
                Some(Paint::Stroke(
                    to_peniko(state.stroke.unwrap_or(col), alpha).into(),
                    &stroke_style,
                ))
            }
            _ => None,
        };
        let over_fill = stroke.is_none_or(|s| s.2);
        let fill_reveal = frame.effects.fill_reveal.filter(|r| r.amount < 1.0);
        let paint_fill = |scene: &mut dyn Canvas, ctx: &mut TextCtx<'_>, at: Affine| {
            let Some(p) = &fill_paint else { return };
            match &fill_reveal {
                Some(r) if r.amount <= 0.0 => {}
                Some(r) => {
                    scene.push_clip_layer(base, &reveal_rect(text_box, r));
                    draw_glyphs(scene, ctx, glyphs, c.origin, size, at, p);
                    scene.pop_layer();
                }
                None => draw_glyphs(scene, ctx, glyphs, c.origin, size, at, p),
            }
        };
        for (d, w) in &taps {
            let at = Affine::translate((d.x, d.y)) * char_affine;
            if blurred {
                scene.push_layer(
                    BlendMode::new(Mix::Normal, Compose::Plus),
                    *w as f32,
                    char_affine,
                    &char_box.inflate(margin, margin),
                );
            }
            if over_fill {
                paint_fill(scene, ctx, at);
            }
            if let Some(p) = &stroke_paint {
                draw_glyphs(scene, ctx, glyphs, c.origin, size, at, p);
            }
            if !over_fill {
                paint_fill(scene, ctx, at);
            }
            if blurred {
                scene.pop_layer();
            }
        }
        if isolate {
            scene.pop_layer();
        }
    }
    if reveal.is_some() {
        scene.pop_layer();
    }
    draw_overlays(scene, &frame, text_box, size, base, &layout);
}

/// Bloc (Block reveal) et curseur (Typewriter).
fn draw_overlays(
    scene: &mut dyn Canvas,
    frame: &TextFrame,
    text_box: Rect,
    size: f64,
    base: Affine,
    layout: &TextLayout,
) {
    if let Some(b) = &frame.effects.block {
        let m = b.margin * size;
        let r = span_rect(text_box.inflate(m, m), b.direction, b.from, b.to);
        if r.area() > 0.0 {
            scene.fill(Fill::NonZero, base, to_peniko(b.color, 1.0), None, &r);
        }
    }
    if let Some(cur) = &frame.effects.cursor {
        let w = (size * 0.06).max(1.0);
        let r = match cur.after.and_then(|i| layout.chars.get(i)) {
            Some(c) if layout.vertical => {
                Rect::new(c.bounds.x0, c.bounds.y1, c.bounds.x1, c.bounds.y1 + w)
            }
            Some(c) => Rect::new(c.bounds.x1, c.bounds.y0, c.bounds.x1 + w, c.bounds.y1),
            None => match layout.chars.first() {
                Some(c) if layout.vertical => {
                    Rect::new(c.bounds.x0, c.bounds.y0 - w, c.bounds.x1, c.bounds.y0)
                }
                Some(c) => Rect::new(c.bounds.x0 - w, c.bounds.y0, c.bounds.x0, c.bounds.y1),
                None => return,
            },
        };
        scene.fill(Fill::NonZero, base, to_peniko(cur.color, 1.0), None, &r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_kernel() {
        assert_eq!(blur_taps(0.05), vec![(DVec2::ZERO, 1.0)]);
        for sigma in [0.5, 3.0, 10.0, 14.0] {
            let taps = blur_taps(sigma);
            let sum: f64 = taps.iter().map(|t| t.1).sum();
            assert!((sum - 1.0).abs() < 1e-12);
            // Centré, variance σ² par axe.
            let mean: DVec2 = taps.iter().map(|&(d, w)| d * w).sum();
            assert!(mean.length() < 1e-9);
            let var: f64 = taps.iter().map(|&(d, w)| d.x * d.x * w).sum();
            assert!(
                (var.sqrt() / sigma - 1.0).abs() < 0.15,
                "σ {sigma} → {}",
                var.sqrt()
            );
            assert!(taps.len() <= 81);
        }
    }

    #[test]
    fn css_gradient_lines() {
        let b = Rect::new(0.0, 0.0, 100.0, 50.0);
        let (p0, p1) = css_gradient_line(b, 180.0);
        assert!(
            (p0 - Point::new(50.0, 0.0)).hypot() < 1e-9
                && (p1 - Point::new(50.0, 50.0)).hypot() < 1e-9
        );
        let (p0, p1) = css_gradient_line(b, 90.0);
        assert!(
            (p0 - Point::new(0.0, 25.0)).hypot() < 1e-9
                && (p1 - Point::new(100.0, 25.0)).hypot() < 1e-9
        );
    }

    #[test]
    fn reveal_and_span_rects() {
        let b = Rect::new(10.0, 0.0, 110.0, 20.0);
        let r = reveal_rect(
            b,
            &Reveal {
                direction: WipeDirection::LeftToRight,
                amount: 0.25,
            },
        );
        assert_eq!(r.x1, 35.0);
        let r = reveal_rect(
            b,
            &Reveal {
                direction: WipeDirection::RightToLeft,
                amount: 0.5,
            },
        );
        assert_eq!(r.x0, 60.0);
        assert_eq!(
            span_rect(b, WipeDirection::LeftToRight, 0.5, 1.0),
            Rect::new(60.0, 0.0, 110.0, 20.0)
        );
    }
}
