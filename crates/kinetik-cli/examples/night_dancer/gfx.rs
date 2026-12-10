//! Éléments graphiques réutilisables de la référence (`ticketSVG`, `gridSVG`, `ASTER`…), en
//! groupes de formes dans l'ordre du document SVG.

use crate::kit::*;
use kinetik_anim::Rng;
use kinetik_core::{Color, LineCap, ShapeGroup, ShapeItem};

/// `ticketSVG(w, h, fill, stroke)` : billet à encoches, code-barres, pointillés.
pub fn ticket(w: f64, h: f64, fill: Color, stroke_c: Option<Color>) -> Vec<ShapeGroup> {
    let r = h / 14.0;
    let d = format!(
        "M0 0 H{w} V{} a{r} {r} 0 0 0 0 {} V{h} H0 V{} a{r} {r} 0 0 0 0 {}Z",
        h * 0.5 - r,
        2.0 * r,
        h * 0.5 + r,
        -2.0 * r
    );
    let mut out = Vec::new();
    let mut body = path_items(&d);
    if let Some(s) = stroke_c {
        body.push(stroke(s, 2.0, LineCap::Butt));
    }
    body.push(ShapeItem::fill(fill));
    out.push(group(body));
    let mark = stroke_c.unwrap_or(rgba(0, 0, 0, 0x22 as f64 / 255.0));
    for i in 0..22 {
        let bw = (if i % 3 != 0 { 1.2 } else { 2.6 }) * w / 400.0;
        out.push(group(vec![
            rect_item(
                w * 0.74 + f64::from(i) * (w * 0.2 / 22.0),
                h * 0.18,
                bw,
                h * 0.64,
            ),
            ShapeItem::fill(mark),
        ]));
    }
    out.push(group(vec![
        poly_item(&[v(w * 0.7, h * 0.1), v(w * 0.7, h * 0.9)], false),
        dashed(mark, 1.0, 4.0, 5.0),
    ]));
    out
}

/// `gridSVG(w, h, step, col, sw)`.
pub fn grid(w: f64, h: f64, step: f64, c: Color, sw: f64) -> Vec<ShapeGroup> {
    let mut items = Vec::new();
    let mut x = 0.0;
    while x <= w + 0.1 {
        items.push(poly_item(&[v(x, 0.0), v(x, h)], false));
        x += step;
    }
    let mut y = 0.0;
    while y <= h + 0.1 {
        items.push(poly_item(&[v(0.0, y), v(w, y)], false));
        y += step;
    }
    items.push(stroke(c, sw, LineCap::Butt));
    vec![group(items)]
}

/// `ASTER(r, col, sw)` : six traits arrondis.
pub fn aster(r: f64, c: Color, sw: f64) -> Vec<ShapeGroup> {
    let mut items = Vec::new();
    for i in 0..6 {
        let a = f64::from(i) * std::f64::consts::PI / 6.0;
        let (s, co) = a.sin_cos();
        items.push(poly_item(
            &[v(r + co * r, r + s * r), v(r - co * r, r - s * r)],
            false,
        ));
    }
    items.push(stroke(c, sw, LineCap::Round));
    vec![group(items)]
}

/// `STARBURST(r, n, col)`.
pub fn starburst(r: f64, n: u32, c: Color) -> Vec<ShapeGroup> {
    let pts: Vec<_> = (0..n * 2)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::PI / f64::from(n);
            let rr = if i % 2 == 1 { r * 0.62 } else { r };
            v(r + a.cos() * rr, r + a.sin() * rr)
        })
        .collect();
    vec![group(vec![poly_item(&pts, true), ShapeItem::fill(c)])]
}

/// `nightImageSVG(w, h, seed)` : ciel dégradé, étoiles, lune, nuages, collines (qui débordent
/// de la boîte : `overflow: visible`).
pub fn night_image(w: f64, h: f64, seed: i64) -> Vec<ShapeGroup> {
    let mut r = Rng::new(seed);
    let mut out = vec![group(vec![
        rect_item(0.0, 0.0, w, h),
        lin_grad(
            v(0.0, 0.0),
            v(0.0, h),
            &[
                (0.0, col("#07070c")),
                (0.7, col("#1d1a24")),
                (1.0, col("#2b2a1e")),
            ],
        ),
    ])];
    for _ in 0..26 {
        let cx = r.next_f64() * w;
        let cy = r.next_f64() * h * 0.55;
        let rad = r.next_f64() * 1.6 + 0.4;
        let op = 0.4 + r.next_f64() * 0.6;
        out.push(group(vec![
            ellipse_item(cx, cy, rad, rad),
            fill_op(col("#ffffff"), op),
        ]));
    }
    let disc = |cx: f64, cy: f64, rx: f64, ry: f64, c: &str, op: f64| {
        group(vec![ellipse_item(cx, cy, rx, ry), fill_op(col(c), op)])
    };
    out.push(disc(w * 0.12, h * 0.24, h * 0.1, h * 0.1, "#FFD54A", 1.0));
    out.push(disc(
        w * 0.12 + h * 0.045,
        h * 0.24 - h * 0.03,
        h * 0.09,
        h * 0.09,
        "#0b0a10",
        1.0,
    ));
    out.push(disc(w * 0.3, h * 0.2, h * 0.09, h * 0.035, "#f4f4f4", 0.9));
    out.push(disc(w * 0.34, h * 0.18, h * 0.05, h * 0.03, "#ffffff", 1.0));
    let (cx, cy, rx, ry) = (w * 0.3, h * 1.05, w * 0.42, h * 0.42);
    out.push(group(vec![
        ellipse_item(cx, cy, rx, ry),
        lin_grad(
            v(cx, cy - ry),
            v(cx, cy + ry),
            &[(0.0, col("#2f9a3c")), (1.0, col("#0f3f18"))],
        ),
    ]));
    out.push(disc(w * 0.78, h * 1.1, w * 0.38, h * 0.5, "#1d6b29", 1.0));
    out.push(disc(w * 0.55, h * 1.15, w * 0.3, h * 0.38, "#268236", 1.0));
    out
}

/// `FLOWER(r)`.
pub fn flower(r: f64) -> Vec<ShapeGroup> {
    let mut out = vec![group(vec![
        ellipse_item(r, r, r, r),
        ShapeItem::fill(col(OR)),
    ])];
    for i in 0..8 {
        let a = f64::from(i) * std::f64::consts::PI / 4.0;
        let (cx, cy) = (r + a.cos() * r * 0.58, r + a.sin() * r * 0.58);
        out.push(group(vec![
            ellipse_item(cx, cy, r * 0.13, r * 0.13),
            ShapeItem::fill(col(BG)),
        ]));
    }
    out.push(group(vec![
        ellipse_item(r, r, r * 0.18, r * 0.18),
        ShapeItem::fill(col(BG)),
    ]));
    out
}

/// `blobRow(n, r)`.
pub fn blob_row(n: u32, r: f64) -> Vec<ShapeGroup> {
    (0..n)
        .map(|i| {
            let cx = r + f64::from(i) * r * 1.25;
            let cy = r + f64::from(i % 2) * r * 0.25;
            group(vec![ellipse_item(cx, cy, r, r), ShapeItem::fill(col(OR))])
        })
        .collect()
}

/// `ARROW(sz, col, sw)`.
pub fn arrow(sz: f64, c: Color, sw: f64) -> Vec<ShapeGroup> {
    let d = format!(
        "M2 {} L{} 2 M{} 2 H{} V{}",
        sz - 2.0,
        sz - 2.0,
        sz * 0.35,
        sz - 2.0,
        sz * 0.65
    );
    let mut items = path_items(&d);
    items.push(stroke(c, sw, LineCap::Square));
    vec![group(items)]
}

/// `BARS(col)`.
pub fn bars(c: Color) -> Vec<ShapeGroup> {
    [(0.0, 8.0, 10.0), (5.0, 2.0, 16.0), (10.0, 5.0, 13.0)]
        .iter()
        .map(|&(x, y, h)| group(vec![rect_item(x, y, 3.0, h), ShapeItem::fill(c)]))
        .collect()
}

/// `tinyLines(w, n, col)`.
pub fn tiny_lines(w: f64, n: u32, c: Color) -> Vec<ShapeGroup> {
    (0..n)
        .map(|i| {
            let lw = w * (0.5 + f64::from((i * 37) % 10) / 20.0);
            group(vec![
                rect_item(0.0, f64::from(i) * 7.0, lw, 1.4),
                ShapeItem::fill(c),
            ])
        })
        .collect()
}

pub fn tiny_gray(w: f64, n: u32) -> Vec<ShapeGroup> {
    tiny_lines(w, n, col("#55555c"))
}

/// Icône de B3 : note ou lune.
pub fn icon(kind: &str, c: Color) -> Vec<ShapeGroup> {
    if kind == "note" {
        let mut stem = path_items("M30 8 V52 M30 8 L56 2 V44");
        stem.push(stroke(c, 7.0, LineCap::Round));
        vec![
            group(stem),
            group(vec![
                ellipse_item(20.0, 54.0, 12.0, 9.0),
                ShapeItem::fill(c),
            ]),
            group(vec![
                ellipse_item(46.0, 46.0, 12.0, 9.0),
                ShapeItem::fill(c),
            ]),
        ]
    } else {
        let mut moon = path_items("M44 6 A26 26 0 1 0 58 48 A20 20 0 1 1 44 6Z");
        moon.push(ShapeItem::fill(c));
        vec![group(moon)]
    }
}
