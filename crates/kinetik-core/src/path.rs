//! Chemins Bézier au modèle After Effects : une liste de sommets, chacun avec une tangente
//! entrante et sortante **relatives au sommet**, plus un drapeau de fermeture
//! (cf. `docs/after-effects/04-shape-layers.md`).

use glam::DVec2;
use serde::{Deserialize, Serialize};

/// Un sommet de chemin. `in_tangent` et `out_tangent` sont relatives à `point`
/// (une tangente nulle = coin vif).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vertex {
    pub point: DVec2,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub in_tangent: DVec2,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub out_tangent: DVec2,
}

fn is_zero(v: &DVec2) -> bool {
    *v == DVec2::ZERO
}

impl Vertex {
    /// Sommet sans tangentes (coin vif).
    pub const fn corner(point: DVec2) -> Self {
        Self {
            point,
            in_tangent: DVec2::ZERO,
            out_tangent: DVec2::ZERO,
        }
    }

    /// Sommet avec tangentes relatives.
    pub const fn smooth(point: DVec2, in_tangent: DVec2, out_tangent: DVec2) -> Self {
        Self {
            point,
            in_tangent,
            out_tangent,
        }
    }
}

/// Un segment cubique absolu `[p0, c0, c1, p1]`.
pub type CubicSegment = [DVec2; 4];

/// Chemin Bézier (ouvert ou fermé), un seul contour.
///
/// Sérialisé en données de chemin SVG (`"M20 40 C140 10 300 0 330 30 Z"`), cf. [`crate::path_svg`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    pub vertices: Vec<Vertex>,
    pub closed: bool,
}

impl Path {
    pub fn new(vertices: Vec<Vertex>, closed: bool) -> Self {
        Self { vertices, closed }
    }

    /// Polyligne (sommets sans tangentes).
    pub fn polyline(points: impl IntoIterator<Item = DVec2>, closed: bool) -> Self {
        Self::new(points.into_iter().map(Vertex::corner).collect(), closed)
    }

    pub fn len(&self) -> usize {
        self.vertices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    /// Nombre de segments : `n - 1` si ouvert, `n` si fermé (0 pour moins de 2 sommets).
    pub fn segment_count(&self) -> usize {
        match self.vertices.len() {
            0 | 1 => 0,
            n if self.closed => n,
            n => n - 1,
        }
    }

    /// Segments cubiques absolus, dans l'ordre (le segment de fermeture en dernier).
    pub fn segments(&self) -> impl Iterator<Item = CubicSegment> + '_ {
        let n = self.vertices.len();
        (0..self.segment_count()).map(move |i| {
            let a = self.vertices[i];
            let b = self.vertices[(i + 1) % n];
            [
                a.point,
                a.point + a.out_tangent,
                b.point + b.in_tangent,
                b.point,
            ]
        })
    }

    /// Vrai si les deux chemins ont la même topologie (même nombre de sommets, même fermeture) :
    /// condition pour les interpoler sommet par sommet.
    pub fn same_topology(&self, other: &Path) -> bool {
        self.vertices.len() == other.vertices.len() && self.closed == other.closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn segment_counts() {
        assert_eq!(Path::default().segment_count(), 0);
        assert_eq!(Path::polyline([v(0., 0.)], true).segment_count(), 0);
        let tri = [v(0., 0.), v(1., 0.), v(0., 1.)];
        assert_eq!(Path::polyline(tri, false).segment_count(), 2);
        assert_eq!(Path::polyline(tri, true).segment_count(), 3);
    }

    #[test]
    fn segments_use_relative_tangents() {
        let p = Path::new(
            vec![
                Vertex::smooth(v(0., 0.), v(-1., 0.), v(10., 0.)),
                Vertex::smooth(v(100., 0.), v(-20., 5.), v(0., 0.)),
            ],
            true,
        );
        let segs: Vec<_> = p.segments().collect();
        assert_eq!(segs[0], [v(0., 0.), v(10., 0.), v(80., 5.), v(100., 0.)]);
        // Segment de fermeture : du dernier sommet vers le premier.
        assert_eq!(segs[1], [v(100., 0.), v(100., 0.), v(-1., 0.), v(0., 0.)]);
    }

    #[test]
    fn topology() {
        let a = Path::polyline([v(0., 0.), v(1., 1.)], false);
        let b = Path::polyline([v(5., 0.), v(1., 9.)], false);
        assert!(a.same_topology(&b));
        assert!(!a.same_topology(&Path::polyline([v(5., 0.), v(1., 9.)], true)));
    }
}
