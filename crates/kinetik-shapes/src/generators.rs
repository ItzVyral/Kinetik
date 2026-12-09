//! Générateurs de chemins : rectangle, ellipse, polystar (`docs/after-effects/04-shape-layers.md`
//! §2).
//!
//! Le point de départ et le sens de parcours comptent pour Trim Paths : ils reproduisent ceux
//! d'After Effects, tels qu'exportés par Bodymovin et relus par lottie-web (`RectShape`,
//! `EllipseShape`, `StarShape`) — rectangle : coin haut-droit, ellipse : sommet du haut, polystar :
//! pointe du haut ; sens horaire à l'écran (Y vers le bas), inversé si `reversed`.

use crate::geometry::reversed;
use glam::DVec2;
use kinetik_core::{Path, PolystarKind, Vertex};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Constante d'approximation du quart de cercle par une cubique utilisée par AE/Lottie
/// (minimise l'erreur radiale, légèrement inférieure à 4(√2−1)/3 ≈ 0,5523).
pub const CIRCLE_KAPPA: f64 = 0.551_915_024_494;

fn abs_vertex(p: DVec2, in_abs: DVec2, out_abs: DVec2) -> Vertex {
    Vertex::smooth(p, in_abs - p, out_abs - p)
}

fn maybe_reversed(p: Path, reverse: bool) -> Path {
    if reverse { reversed(&p) } else { p }
}

/// Rectangle de taille `size` centré sur `center`, coins arrondis de rayon `roundness` (borné à la
/// demi-largeur et à la demi-hauteur, comme AE).
pub fn rect(size: DVec2, center: DVec2, roundness: f64, reverse: bool) -> Path {
    let (cx, cy) = (center.x, center.y);
    let (hw, hh) = (size.x.abs() / 2.0, size.y.abs() / 2.0);
    let r = roundness.max(0.0).min(hw).min(hh);
    let p = |x: f64, y: f64| DVec2::new(x, y);
    let path = if r <= 0.0 {
        Path::polyline(
            [
                p(cx + hw, cy - hh),
                p(cx + hw, cy + hh),
                p(cx - hw, cy + hh),
                p(cx - hw, cy - hh),
            ],
            true,
        )
    } else {
        let c = r * (1.0 - CIRCLE_KAPPA);
        let (r0, r1, t0, b0) = (cx + hw, cx - hw, cy - hh, cy + hh);
        Path::new(
            vec![
                abs_vertex(p(r0, t0 + r), p(r0, t0 + c), p(r0, t0 + r)),
                abs_vertex(p(r0, b0 - r), p(r0, b0 - r), p(r0, b0 - c)),
                abs_vertex(p(r0 - r, b0), p(r0 - c, b0), p(r0 - r, b0)),
                abs_vertex(p(r1 + r, b0), p(r1 + r, b0), p(r1 + c, b0)),
                abs_vertex(p(r1, b0 - r), p(r1, b0 - c), p(r1, b0 - r)),
                abs_vertex(p(r1, t0 + r), p(r1, t0 + r), p(r1, t0 + c)),
                abs_vertex(p(r1 + r, t0), p(r1 + c, t0), p(r1 + r, t0)),
                abs_vertex(p(r0 - r, t0), p(r0 - r, t0), p(r0 - c, t0)),
            ],
            true,
        )
    };
    maybe_reversed(path, reverse)
}

/// Ellipse de taille `size` centrée sur `center` (4 sommets : haut, droite, bas, gauche).
pub fn ellipse(size: DVec2, center: DVec2, reverse: bool) -> Path {
    let (cx, cy) = (center.x, center.y);
    let (rx, ry) = (size.x.abs() / 2.0, size.y.abs() / 2.0);
    let (kx, ky) = (rx * CIRCLE_KAPPA, ry * CIRCLE_KAPPA);
    let p = |x: f64, y: f64| DVec2::new(x, y);
    let path = Path::new(
        vec![
            abs_vertex(p(cx, cy - ry), p(cx - kx, cy - ry), p(cx + kx, cy - ry)),
            abs_vertex(p(cx + rx, cy), p(cx + rx, cy - ky), p(cx + rx, cy + ky)),
            abs_vertex(p(cx, cy + ry), p(cx + kx, cy + ry), p(cx - kx, cy + ry)),
            abs_vertex(p(cx - rx, cy), p(cx - rx, cy + ky), p(cx - rx, cy - ky)),
        ],
        true,
    );
    maybe_reversed(path, reverse)
}

/// Paramètres d'un polystar (arrondis en %, rotation en degrés).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Polystar {
    pub kind: PolystarKind,
    pub points: f64,
    pub center: DVec2,
    pub rotation: f64,
    pub outer_radius: f64,
    pub inner_radius: f64,
    pub outer_roundness: f64,
    pub inner_roundness: f64,
}

/// Étoile ou polygone. Le nombre de pointes est arrondi à l'entier inférieur (minimum 3 pour un
/// polygone, 2 pour une étoile), comme AE.
pub fn polystar(s: &Polystar, reverse: bool) -> Path {
    let star = s.kind == PolystarKind::Star;
    let n = s.points.floor().max(if star { 2.0 } else { 3.0 }) as usize;
    let count = if star { 2 * n } else { n };
    let step = TAU / count as f64;
    let mut vertices = Vec::with_capacity(count);
    let mut angle = -FRAC_PI_2 + s.rotation.to_radians();
    for i in 0..count {
        let outer = !star || i % 2 == 0;
        let (radius, roundness) = if outer {
            (s.outer_radius, s.outer_roundness)
        } else {
            (s.inner_radius, s.inner_roundness)
        };
        // Longueur de tangente : fraction du périmètre entre deux sommets (formule lottie-web).
        let perim = TAU * radius / (if star { 2 * count } else { 4 * count }) as f64;
        let len = perim * roundness / 100.0;
        let (sin, cos) = angle.sin_cos();
        let offset = DVec2::new(radius * cos, radius * sin);
        // Tangente unitaire « arrière » (sens de parcours horaire).
        let back = if radius == 0.0 {
            DVec2::ZERO
        } else {
            DVec2::new(sin, -cos)
        };
        vertices.push(Vertex::smooth(s.center + offset, back * len, -back * len));
        angle += step;
    }
    maybe_reversed(Path::new(vertices, true), reverse)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::to_bez_path;
    use kurbo::{ParamCurve, Shape};

    fn close(a: DVec2, b: DVec2) -> bool {
        a.distance(b) < 1e-9
    }

    #[test]
    fn sharp_rect_starts_top_right_clockwise() {
        let r = rect(DVec2::new(100.0, 50.0), DVec2::new(10.0, 20.0), 0.0, false);
        let pts: Vec<_> = r.vertices.iter().map(|v| v.point).collect();
        assert_eq!(
            pts,
            [
                DVec2::new(60.0, -5.0),
                DVec2::new(60.0, 45.0),
                DVec2::new(-40.0, 45.0),
                DVec2::new(-40.0, -5.0)
            ]
        );
        assert!(r.closed);
        // Sens horaire à l'écran (Y vers le bas) = aire signée positive pour kurbo.
        assert!(to_bez_path(&r).area() > 0.0);
        assert!((to_bez_path(&r).area() - 5000.0).abs() < 1e-9);
    }

    #[test]
    fn rounded_rect_geometry() {
        let r = rect(DVec2::new(100.0, 60.0), DVec2::ZERO, 10.0, false);
        assert_eq!(r.len(), 8);
        assert!(close(r.vertices[0].point, DVec2::new(50.0, -20.0)));
        let b = to_bez_path(&r);
        let bb = b.bounding_box();
        assert!((bb.width() - 100.0).abs() < 1e-9 && (bb.height() - 60.0).abs() < 1e-9);
        // Aire d'un rectangle arrondi : w·h − (4 − π)·r².
        let expected = 100.0 * 60.0 - (4.0 - std::f64::consts::PI) * 100.0;
        assert!((b.area() - expected).abs() < 0.05, "{}", b.area());
    }

    #[test]
    fn roundness_is_clamped_to_half_size() {
        let r = rect(DVec2::new(40.0, 20.0), DVec2::ZERO, 999.0, false);
        // Rayon borné à 10 : les côtés gauche/droit dégénèrent en points (sommets confondus).
        assert!(close(r.vertices[0].point, r.vertices[1].point));
    }

    #[test]
    fn ellipse_starts_at_top_and_is_round() {
        let e = ellipse(DVec2::new(200.0, 200.0), DVec2::new(5.0, 5.0), false);
        assert!(close(e.vertices[0].point, DVec2::new(5.0, -95.0)));
        assert!(close(e.vertices[1].point, DVec2::new(105.0, 5.0)));
        let b = to_bez_path(&e);
        assert!(b.area() > 0.0);
        // Erreur radiale de l'approximation cubique < 0,03 %.
        for seg in b.segments() {
            for i in 0..=20 {
                let p = seg.eval(f64::from(i) / 20.0);
                let r = (p - kurbo::Point::new(5.0, 5.0)).hypot();
                assert!((r - 100.0).abs() < 0.03, "{r}");
            }
        }
    }

    #[test]
    fn reversed_shapes_keep_their_start() {
        let e = ellipse(DVec2::new(10.0, 10.0), DVec2::ZERO, true);
        assert!(close(e.vertices[0].point, DVec2::new(0.0, -5.0)));
        assert!(close(e.vertices[1].point, DVec2::new(-5.0, 0.0)));
        assert!(to_bez_path(&e).area() < 0.0);
    }

    fn star(points: f64, roundness: f64) -> Polystar {
        Polystar {
            kind: PolystarKind::Star,
            points,
            center: DVec2::ZERO,
            rotation: 0.0,
            outer_radius: 100.0,
            inner_radius: 40.0,
            outer_roundness: roundness,
            inner_roundness: 0.0,
        }
    }

    #[test]
    fn star_vertices() {
        let s = polystar(&star(5.0, 0.0), false);
        assert_eq!(s.len(), 10);
        assert!(close(s.vertices[0].point, DVec2::new(0.0, -100.0))); // pointe du haut
        let inner = s.vertices[1].point;
        assert!((inner.length() - 40.0).abs() < 1e-9);
        assert!(inner.x > 0.0, "sens horaire : le 2e sommet est à droite");
        assert_eq!(polystar(&star(5.9, 0.0), false).len(), 10); // arrondi inférieur
    }

    #[test]
    fn polygon_and_rotation() {
        let hex = Polystar {
            kind: PolystarKind::Polygon,
            points: 6.0,
            rotation: 90.0,
            ..star(6.0, 0.0)
        };
        let p = polystar(&hex, false);
        assert_eq!(p.len(), 6);
        assert!(close(p.vertices[0].point, DVec2::new(100.0, 0.0))); // tourné de 90° horaire
        // Aire de l'hexagone régulier : 3√3/2 · r².
        let area = to_bez_path(&p).area();
        assert!((area - 1.5 * 3f64.sqrt() * 10_000.0).abs() < 1e-6, "{area}");
    }

    #[test]
    fn roundness_creates_tangents_along_the_circle() {
        let s = polystar(&star(4.0, 100.0), false);
        let v = s.vertices[0];
        // Tangentes horizontales au sommet du haut, de longueur 2π·100 / 16.
        let len = std::f64::consts::TAU * 100.0 / 16.0;
        assert!(close(v.in_tangent, DVec2::new(-len, 0.0)));
        assert!(close(v.out_tangent, DVec2::new(len, 0.0)));
        assert_eq!(s.vertices[1].in_tangent, DVec2::ZERO);
    }
}
