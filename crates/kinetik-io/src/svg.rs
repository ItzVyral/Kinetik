//! Import SVG → calque de forme (`docs/after-effects/04-shape-layers.md` §6), via `usvg`
//! (formes en chemins, unités des dégradés et héritage des styles déjà résolus).
//!
//! Chaque chemin SVG devient un groupe : ses contours (un `Path` par sous-chemin), puis son
//! contour et son fond dans l'ordre de peinture. Les transformations des groupes SVG sont
//! appliquées aux coordonnées (une transformation SVG peut cisailler, pas celle d'un groupe AE) ;
//! l'épaisseur des traits et les tirets suivent l'échelle moyenne. L'opacité des groupes SVG
//! multiplie celle des peintures. Non importés : texte (aucune police n'est chargée), images,
//! motifs, masques et découpes, filtres.

use glam::DVec2;
use kinetik_core::{
    Color, FillRule, Gradient, GradientKind, LineCap, LineJoin, Path, Property, ShapeGroup,
    ShapeItem, ShapeLayer, Vertex,
};
use std::fmt;
use usvg::tiny_skia_path::{PathSegment, Transform};

/// Erreur d'import SVG.
#[derive(Debug)]
pub struct SvgError(pub String);

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SVG illisible : {}", self.0)
    }
}

impl std::error::Error for SvgError {}

/// Calque de forme d'un document SVG, et la taille de son cadre.
pub fn import_svg(data: &[u8]) -> Result<(ShapeLayer, (f64, f64)), SvgError> {
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &Default::default())
        .map_err(|e| SvgError(e.to_string()))?;
    let mut groups = Vec::new();
    walk(tree.root(), 1.0, &mut groups);
    // Ordre SVG : le dernier élément est au-dessus ; ordre AE : le premier.
    groups.reverse();
    let size = tree.size();
    Ok((
        ShapeLayer { groups },
        (f64::from(size.width()), f64::from(size.height())),
    ))
}

fn walk(group: &usvg::Group, opacity: f64, out: &mut Vec<ShapeGroup>) {
    let opacity = opacity * f64::from(group.opacity().get());
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => walk(g, opacity, out),
            usvg::Node::Path(p) if p.is_visible() => {
                if let Some(g) = path_group(p, opacity) {
                    out.push(g);
                }
            }
            _ => {}
        }
    }
}

fn apply(t: Transform, x: f32, y: f32) -> DVec2 {
    DVec2::new(
        f64::from(t.sx * x + t.kx * y + t.tx),
        f64::from(t.ky * x + t.sy * y + t.ty),
    )
}

/// Échelle moyenne d'une transformation (racine du déterminant).
fn mean_scale(t: Transform) -> f64 {
    f64::from((t.sx * t.sy - t.kx * t.ky).abs()).sqrt()
}

/// Sous-chemins d'un chemin SVG, en coordonnées absolues.
fn contours(path: &usvg::Path) -> Vec<Path> {
    let t = path.abs_transform();
    let mut out: Vec<Path> = Vec::new();
    let mut cur: Vec<Vertex> = Vec::new();
    let flush = |cur: &mut Vec<Vertex>, closed: bool, out: &mut Vec<Path>| {
        if closed && cur.len() > 1 {
            let (first, last) = (cur[0].point, cur[cur.len() - 1].point);
            if (first - last).length() < 1e-9 {
                if let Some(l) = cur.pop() {
                    cur[0].in_tangent = l.in_tangent;
                }
            }
        }
        if !cur.is_empty() {
            out.push(Path::new(std::mem::take(cur), closed));
        }
    };
    for seg in path.data().segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                flush(&mut cur, false, &mut out);
                cur.push(Vertex::corner(apply(t, p.x, p.y)));
            }
            PathSegment::LineTo(p) => cur.push(Vertex::corner(apply(t, p.x, p.y))),
            PathSegment::QuadTo(q, p) => {
                let (q, p) = (apply(t, q.x, q.y), apply(t, p.x, p.y));
                if let Some(last) = cur.last_mut() {
                    let p0 = last.point;
                    last.out_tangent = (q - p0) * (2.0 / 3.0);
                }
                cur.push(Vertex::smooth(p, (q - p) * (2.0 / 3.0), DVec2::ZERO));
            }
            PathSegment::CubicTo(c0, c1, p) => {
                let (c0, c1, p) = (
                    apply(t, c0.x, c0.y),
                    apply(t, c1.x, c1.y),
                    apply(t, p.x, p.y),
                );
                if let Some(last) = cur.last_mut() {
                    last.out_tangent = c0 - last.point;
                }
                cur.push(Vertex::smooth(p, c1 - p, DVec2::ZERO));
            }
            PathSegment::Close => flush(&mut cur, true, &mut out),
        }
    }
    flush(&mut cur, false, &mut out);
    out
}

fn color(c: usvg::Color, opacity: f64) -> Color {
    Color::from_srgb8(
        c.red,
        c.green,
        c.blue,
        (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// Peinture SVG → élément de forme (pinceau uni ou dégradé), `stroke` : (largeur, …).
fn paint_item(
    paint: &usvg::Paint,
    opacity: f64,
    abs: Transform,
    rule: FillRule,
    stroke: Option<&usvg::Stroke>,
) -> Option<ShapeItem> {
    let scale = mean_scale(abs);
    let gradient = |base: &usvg::BaseGradient| -> Gradient {
        Gradient(
            base.stops()
                .iter()
                .map(|s| {
                    (
                        f64::from(s.offset().get()),
                        color(s.color(), f64::from(s.opacity().get())),
                    )
                })
                .collect(),
        )
    };
    let (kind, start, end, stops) = match paint {
        usvg::Paint::Color(c) => {
            let c = color(*c, 1.0);
            return Some(match stroke {
                Some(s) => stroke_item(Property::Static(c), opacity, s, scale),
                None => ShapeItem::Fill {
                    color: c.into(),
                    opacity: (opacity * 100.0).into(),
                    rule,
                },
            });
        }
        usvg::Paint::LinearGradient(g) => {
            let t = abs.pre_concat(g.transform());
            (
                GradientKind::Linear,
                apply(t, g.x1(), g.y1()),
                apply(t, g.x2(), g.y2()),
                gradient(g),
            )
        }
        usvg::Paint::RadialGradient(g) => {
            let t = abs.pre_concat(g.transform());
            let c = apply(t, g.cx(), g.cy());
            let r = f64::from(g.r().get()) * mean_scale(t);
            (GradientKind::Radial, c, c + DVec2::new(r, 0.0), gradient(g))
        }
        usvg::Paint::Pattern(_) => return None,
    };
    Some(match stroke {
        Some(s) => {
            let mut item = stroke_item(Property::Static(Color::WHITE), opacity, s, scale);
            if let ShapeItem::Stroke {
                opacity,
                width,
                cap,
                join,
                miter_limit,
                dashes,
                dash_offset,
                ..
            } = item
            {
                item = ShapeItem::GradientStroke {
                    kind,
                    start: start.into(),
                    end: end.into(),
                    stops: stops.into(),
                    opacity,
                    width,
                    cap,
                    join,
                    miter_limit,
                    dashes,
                    dash_offset,
                };
            }
            item
        }
        None => ShapeItem::GradientFill {
            kind,
            start: start.into(),
            end: end.into(),
            stops: stops.into(),
            opacity: (opacity * 100.0).into(),
            rule,
        },
    })
}

fn stroke_item(color: Property<Color>, opacity: f64, s: &usvg::Stroke, scale: f64) -> ShapeItem {
    ShapeItem::Stroke {
        color,
        opacity: (opacity * 100.0).into(),
        width: (f64::from(s.width().get()) * scale).into(),
        cap: match s.linecap() {
            usvg::LineCap::Butt => LineCap::Butt,
            usvg::LineCap::Round => LineCap::Round,
            usvg::LineCap::Square => LineCap::Square,
        },
        join: match s.linejoin() {
            usvg::LineJoin::Round => LineJoin::Round,
            usvg::LineJoin::Bevel => LineJoin::Bevel,
            _ => LineJoin::Miter,
        },
        miter_limit: f64::from(s.miterlimit().get()).into(),
        dashes: s
            .dasharray()
            .unwrap_or(&[])
            .iter()
            .map(|d| (f64::from(*d) * scale).into())
            .collect(),
        dash_offset: (f64::from(s.dashoffset()) * scale).into(),
    }
}

fn path_group(p: &usvg::Path, opacity: f64) -> Option<ShapeGroup> {
    let abs = p.abs_transform();
    let mut items: Vec<ShapeItem> = contours(p)
        .into_iter()
        .map(|c| ShapeItem::Path { path: c.into() })
        .collect();
    if items.is_empty() {
        return None;
    }
    let fill = p.fill().and_then(|f| {
        let rule = match f.rule() {
            usvg::FillRule::NonZero => FillRule::NonZero,
            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
        };
        paint_item(
            f.paint(),
            opacity * f64::from(f.opacity().get()),
            abs,
            rule,
            None,
        )
    });
    let stroke = p.stroke().and_then(|s| {
        paint_item(
            s.paint(),
            opacity * f64::from(s.opacity().get()),
            abs,
            FillRule::NonZero,
            Some(s),
        )
    });
    // AE : l'élément le plus haut est au-dessus. SVG peint le fond puis le contour, sauf
    // `paint-order: stroke`.
    let (top, bottom) = match p.paint_order() {
        usvg::PaintOrder::FillAndStroke => (stroke, fill),
        usvg::PaintOrder::StrokeAndFill => (fill, stroke),
    };
    items.extend(top);
    items.extend(bottom);
    let mut g = ShapeGroup::new(items);
    if !p.id().is_empty() {
        g.name = Some(p.id().to_owned());
    }
    Some(g)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    fn shapes_paints_and_transforms() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
            <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stop-color="#ff7300"/><stop offset="1" stop-color="#1236ff" stop-opacity="0.5"/>
            </linearGradient></defs>
            <rect id="r" x="10" y="10" width="40" height="20" fill="url(#g)"/>
            <g transform="translate(100 0) scale(2)" opacity="0.5">
              <circle cx="10" cy="20" r="5" fill="#111113" stroke="#ff7300" stroke-width="1.5" stroke-dasharray="2 1"/>
            </g>
          </svg>"##;
        let (layer, size) = import_svg(svg).unwrap();
        assert_eq!(size, (200.0, 100.0));
        assert_eq!(layer.groups.len(), 2);
        // Le cercle (dernier en SVG) est au-dessus : premier groupe.
        let circle = &layer.groups[0];
        let ShapeItem::Path { path } = &circle.items[0] else {
            panic!()
        };
        let Property::Static(p) = path else { panic!() };
        // Centre (10, 20) × 2 + (100, 0) = (120, 40), rayon 10.
        let xs: Vec<f64> = p.vertices.iter().map(|v| v.point.x).collect();
        assert!(
            (xs.iter().copied().fold(f64::MIN, f64::max) - 130.0).abs() < 1e-3,
            "{xs:?}"
        );
        assert!(p.closed);
        // Contour au-dessus du fond, épaisseur et tirets à l'échelle, opacité du groupe.
        let ShapeItem::Stroke {
            width,
            opacity,
            dashes,
            ..
        } = &circle.items[1]
        else {
            panic!("{:?}", circle.items[1])
        };
        assert_eq!(*width, Property::Static(3.0));
        assert_eq!(*opacity, Property::Static(50.0));
        assert_eq!(dashes.len(), 2);
        assert!(matches!(circle.items[2], ShapeItem::Fill { .. }));
        // Dégradé de la boîte du rectangle, en coordonnées absolues.
        let rect = &layer.groups[1];
        assert_eq!(rect.name.as_deref(), Some("r"));
        let ShapeItem::GradientFill {
            start, end, stops, ..
        } = &rect.items[1]
        else {
            panic!("{:?}", rect.items[1])
        };
        assert_eq!(*start, Property::Static(DVec2::new(10.0, 10.0)));
        assert_eq!(*end, Property::Static(DVec2::new(50.0, 10.0)));
        let Property::Static(g) = stops else { panic!() };
        assert_eq!(g.0[1].1.to_srgb8()[3], 128);
    }

    #[test]
    fn invalid_svg_is_an_error() {
        assert!(import_svg(b"pas du svg").is_err());
    }
}
