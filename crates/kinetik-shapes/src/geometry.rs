//! Conversions entre le modèle AE ([`kinetik_core::Path`], matrices glam) et kurbo.

use glam::DMat4;
use kinetik_core::{Path, Vertex};
use kurbo::{Affine, BezPath, Point};

fn pt(v: glam::DVec2) -> Point {
    Point::new(v.x, v.y)
}

/// Chemin AE → `BezPath` kurbo (un sous-chemin, fermé par `ClosePath` si `closed`).
pub fn to_bez_path(path: &Path) -> BezPath {
    let mut out = BezPath::new();
    let Some(first) = path.vertices.first() else {
        return out;
    };
    out.move_to(pt(first.point));
    let n = path.vertices.len();
    for (i, [_, c0, c1, p1]) in path.segments().enumerate() {
        let a = path.vertices[i];
        let b = path.vertices[(i + 1) % n];
        let closing = path.closed && i + 1 == n;
        if a.out_tangent == glam::DVec2::ZERO && b.in_tangent == glam::DVec2::ZERO {
            if !closing {
                out.line_to(pt(p1));
            }
        } else {
            out.curve_to(pt(c0), pt(c1), pt(p1));
        }
    }
    if path.closed {
        out.close_path();
    }
    out
}

/// Inverse le sens de parcours d'un chemin (« Reverse Path Direction » d'AE) : même premier
/// sommet, sommets suivants dans l'ordre inverse, tangentes échangées.
pub fn reversed(path: &Path) -> Path {
    let swap = |v: &Vertex| Vertex::smooth(v.point, v.out_tangent, v.in_tangent);
    let mut vertices: Vec<Vertex> = path.vertices.iter().map(swap).collect();
    if path.closed && vertices.len() > 1 {
        vertices[1..].reverse();
    } else {
        vertices.reverse();
    }
    Path::new(vertices, path.closed)
}

/// Matrice 4×4 (2D dans le plan XY) → transformation affine kurbo.
pub fn affine_from_mat4(m: DMat4) -> Affine {
    Affine::new([
        m.x_axis.x, m.x_axis.y, m.y_axis.x, m.y_axis.y, m.w_axis.x, m.w_axis.y,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DVec2, DVec3};
    use kurbo::{PathEl, Shape};

    #[test]
    fn open_polyline() {
        let p = Path::polyline(
            [DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(10.0, 10.0)],
            false,
        );
        let b = to_bez_path(&p);
        assert_eq!(
            b.elements(),
            [
                PathEl::MoveTo(Point::new(0.0, 0.0)),
                PathEl::LineTo(Point::new(10.0, 0.0)),
                PathEl::LineTo(Point::new(10.0, 10.0)),
            ]
        );
    }

    #[test]
    fn closed_paths_use_close_path() {
        let p = Path::polyline(
            [DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(10.0, 10.0)],
            true,
        );
        let els = to_bez_path(&p).elements().to_vec();
        assert_eq!(els.len(), 4);
        assert_eq!(els[3], PathEl::ClosePath);
        // Fermeture courbe : un curve_to vers le premier point, puis ClosePath.
        let mut c = p.clone();
        c.vertices[0].in_tangent = DVec2::new(-5.0, 0.0);
        let els = to_bez_path(&c).elements().to_vec();
        assert!(matches!(els[3], PathEl::CurveTo(_, _, p) if p == Point::ZERO));
        assert_eq!(els[4], PathEl::ClosePath);
        assert!((to_bez_path(&p).area().abs() - 50.0).abs() < 1e-9);
    }

    #[test]
    fn reverse_direction() {
        let p = Path::polyline([DVec2::ZERO, DVec2::X, DVec2::Y], true);
        let r = reversed(&p);
        let pts: Vec<_> = r.vertices.iter().map(|v| v.point).collect();
        assert_eq!(pts, [DVec2::ZERO, DVec2::Y, DVec2::X]);
        assert!((to_bez_path(&p).area() + to_bez_path(&r).area()).abs() < 1e-12);
        let open = Path::new(
            vec![
                Vertex::smooth(DVec2::ZERO, DVec2::ZERO, DVec2::X),
                Vertex::corner(DVec2::Y),
            ],
            false,
        );
        let ro = reversed(&open);
        assert_eq!(ro.vertices[0].point, DVec2::Y);
        assert_eq!(ro.vertices[1].in_tangent, DVec2::X);
    }

    #[test]
    fn mat4_to_affine() {
        let m = DMat4::from_translation(DVec3::new(5.0, 6.0, 0.0))
            * DMat4::from_rotation_z(0.5)
            * DMat4::from_scale(DVec3::new(2.0, 3.0, 1.0));
        let a = affine_from_mat4(m);
        let p = DVec3::new(1.5, -2.0, 0.0);
        let expected = m.transform_point3(p);
        let got = a * Point::new(p.x, p.y);
        assert!((got.x - expected.x).abs() < 1e-12 && (got.y - expected.y).abs() < 1e-12);
    }
}
