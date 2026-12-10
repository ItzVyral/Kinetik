//! Modificateurs de chemins d'AE (`docs/after-effects/04-shape-layers.md` §4), hors Trim Paths
//! et Repeater : Offset Paths, Round Corners, Zig Zag, Pucker & Bloat, Twist, Wiggle Paths,
//! Merge Paths. Formules de lottie-web (export bodymovin d'AE) quand elles existent.
//!
//! Les chemins sont manipulés comme des contours de sommets à poignées **absolues** (modèle AE) ;
//! les opérations booléennes et le décalage passent par des polygones (`i_overlay`), aplatis à
//! [`FLATTEN_TOLERANCE`].

use i_overlay::core::fill_rule::FillRule as OverlayFill;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin as OverlayJoin, OutlineStyle};
use kinetik_core::{LineJoin, MergeMode};
use kurbo::{
    BezPath, CubicBez, ParamCurve, ParamCurveArclen, ParamCurveDeriv, PathEl, Point, Vec2,
};

/// Tolérance d'aplatissement des booléens et du décalage (unités du groupe).
pub const FLATTEN_TOLERANCE: f64 = 0.05;
/// Longueur relative des poignées d'un quart de cercle (Round Corners de lottie-web).
const ROUND_CORNER: f64 = 0.5519;

/// Sommet : point et poignées absolues (une poignée confondue avec le point = anguleux).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub p: Point,
    pub i: Point,
    pub o: Point,
}

impl Node {
    fn corner(p: Point) -> Self {
        Self { p, i: p, o: p }
    }
}

/// Contour (sous-chemin).
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    pub nodes: Vec<Node>,
    pub closed: bool,
}

impl Contour {
    fn segments(&self) -> usize {
        let n = self.nodes.len();
        if self.closed { n } else { n.saturating_sub(1) }
    }

    fn segment(&self, k: usize) -> CubicBez {
        let a = self.nodes[k];
        let b = self.nodes[(k + 1) % self.nodes.len()];
        CubicBez::new(a.p, a.o, b.i, b.p)
    }
}

/// `BezPath` → contours.
pub fn contours(path: &BezPath) -> Vec<Contour> {
    let mut out: Vec<Contour> = Vec::new();
    let mut cur: Option<Contour> = None;
    let finish = |c: Option<Contour>, out: &mut Vec<Contour>| {
        if let Some(c) = c.filter(|c| !c.nodes.is_empty()) {
            out.push(c);
        }
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                finish(cur.take(), &mut out);
                cur = Some(Contour {
                    nodes: vec![Node::corner(p)],
                    closed: false,
                });
            }
            PathEl::LineTo(p) => {
                if let Some(c) = &mut cur {
                    c.nodes.push(Node::corner(p));
                }
            }
            PathEl::QuadTo(q, p) => {
                if let Some(c) = &mut cur
                    && let Some(last) = c.nodes.last_mut()
                {
                    let p0 = last.p;
                    last.o = p0 + (q - p0) * (2.0 / 3.0);
                    c.nodes.push(Node {
                        p,
                        i: p + (q - p) * (2.0 / 3.0),
                        o: p,
                    });
                }
            }
            PathEl::CurveTo(c0, c1, p) => {
                if let Some(c) = &mut cur
                    && let Some(last) = c.nodes.last_mut()
                {
                    last.o = c0;
                    c.nodes.push(Node { p, i: c1, o: p });
                }
            }
            PathEl::ClosePath => {
                if let Some(mut c) = cur.take() {
                    c.closed = true;
                    // Dernier sommet confondu avec le premier : fusionné.
                    if c.nodes.len() > 1
                        && let Some(last) = c.nodes.last().copied()
                        && last.p.distance(c.nodes[0].p) < 1e-9
                    {
                        c.nodes.pop();
                        c.nodes[0].i = last.i;
                    }
                    out.push(c);
                }
            }
        }
    }
    finish(cur, &mut out);
    out
}

/// Contours → `BezPath`.
pub fn to_path(cs: &[Contour]) -> BezPath {
    let mut out = BezPath::new();
    for c in cs {
        let Some(first) = c.nodes.first() else {
            continue;
        };
        out.move_to(first.p);
        for k in 0..c.segments() {
            let s = c.segment(k);
            let straight = s.p1 == s.p0 && s.p2 == s.p3;
            if straight {
                if !(c.closed && k + 1 == c.nodes.len()) {
                    out.line_to(s.p3);
                }
            } else {
                out.curve_to(s.p1, s.p2, s.p3);
            }
        }
        if c.closed {
            out.close_path();
        }
    }
    out
}

/// Polygones (aplatis) des contours.
fn polygons(path: &BezPath) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut cur: Vec<[f64; 2]> = Vec::new();
    kurbo::flatten(path.iter(), FLATTEN_TOLERANCE, |el| match el {
        PathEl::MoveTo(p) => {
            if cur.len() >= 3 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
            cur.push([p.x, p.y]);
        }
        PathEl::LineTo(p) => cur.push([p.x, p.y]),
        PathEl::ClosePath => {
            if cur.len() >= 3 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
        }
        _ => {}
    });
    if cur.len() >= 3 {
        out.push(cur);
    }
    out
}

fn shapes_to_path(shapes: &[Vec<Vec<[f64; 2]>>]) -> BezPath {
    let mut out = BezPath::new();
    for shape in shapes {
        for c in shape {
            let Some(first) = c.first() else {
                continue;
            };
            out.move_to((first[0], first[1]));
            for p in &c[1..] {
                out.line_to((p[0], p[1]));
            }
            out.close_path();
        }
    }
    out
}

/// Merge Paths : combine les chemins dans l'ordre (le premier sert de base).
pub fn merge(paths: &[BezPath], mode: MergeMode) -> BezPath {
    let mut it = paths.iter().map(polygons).filter(|p| !p.is_empty());
    let Some(first) = it.next() else {
        return BezPath::new();
    };
    let rule = match mode {
        MergeMode::Merge | MergeMode::Add => OverlayRule::Union,
        MergeMode::Subtract => OverlayRule::Difference,
        MergeMode::Intersect => OverlayRule::Intersect,
        MergeMode::Exclude => OverlayRule::Xor,
    };
    // Base : le premier chemin, normalisé (règle non nulle).
    let mut acc: Vec<Vec<[f64; 2]>> = first
        .overlay(
            &Vec::<Vec<[f64; 2]>>::new(),
            OverlayRule::Union,
            OverlayFill::NonZero,
        )
        .into_iter()
        .flatten()
        .collect();
    for next in it {
        acc = acc
            .overlay(&next, rule, OverlayFill::NonZero)
            .into_iter()
            .flatten()
            .collect();
    }
    shapes_to_path(&[acc])
}

/// Offset Paths : décale les contours fermés de `amount` (positif : vers l'extérieur).
pub fn offset(path: &BezPath, amount: f64, join: LineJoin, miter_limit: f64) -> BezPath {
    if amount.abs() < 1e-9 {
        return path.clone();
    }
    let polys = polygons(path);
    if polys.is_empty() {
        return BezPath::new();
    }
    let join = match join {
        LineJoin::Round => OverlayJoin::Round(0.1),
        LineJoin::Bevel => OverlayJoin::Bevel,
        // Limite de miter L ↔ angle intérieur minimal θ : L = 1 / sin(θ / 2).
        LineJoin::Miter => OverlayJoin::Miter(2.0 * (1.0 / miter_limit.max(1.0)).asin()),
    };
    let style = OutlineStyle::new(amount).line_join(join);
    shapes_to_path(&polys.outline(&style))
}

/// Round Corners : chaque sommet anguleux est remplacé par un arc de rayon `radius` (au plus la
/// moitié des segments voisins).
pub fn round_corners(path: &BezPath, radius: f64) -> BezPath {
    if radius <= 0.0 {
        return path.clone();
    }
    let out: Vec<Contour> = contours(path)
        .into_iter()
        .map(|c| {
            let n = c.nodes.len();
            let mut nodes = Vec::with_capacity(n * 2);
            for (k, node) in c.nodes.iter().enumerate() {
                let corner = node.i == node.p && node.o == node.p;
                let end = !c.closed && (k == 0 || k + 1 == n);
                if !corner || end || n < 2 {
                    nodes.push(*node);
                    continue;
                }
                let prev = c.nodes[(k + n - 1) % n].p;
                let next = c.nodes[(k + 1) % n].p;
                let cut = |towards: Point| {
                    let d = node.p.distance(towards);
                    let f = if d > 0.0 {
                        (d / 2.0).min(radius) / d
                    } else {
                        0.0
                    };
                    node.p + (towards - node.p) * f
                };
                let a = cut(prev);
                let b = cut(next);
                nodes.push(Node {
                    p: a,
                    i: a,
                    o: a - (a - node.p) * ROUND_CORNER,
                });
                nodes.push(Node {
                    p: b,
                    i: b - (b - node.p) * ROUND_CORNER,
                    o: b,
                });
            }
            Contour {
                nodes,
                closed: c.closed,
            }
        })
        .collect();
    to_path(&out)
}

/// Point d'un segment ; un segment droit (poignées confondues) est paramétré linéairement,
/// comme dans lottie-web.
fn point_at(s: &CubicBez, t: f64) -> Point {
    if s.p1 == s.p0 && s.p2 == s.p3 {
        s.p0.lerp(s.p3, t)
    } else {
        s.eval(t)
    }
}

fn normal_at(s: &CubicBez, t: f64) -> Vec2 {
    let d = s.deriv().eval(t).to_vec2();
    let d = if d.hypot2() > 1e-18 { d } else { s.p3 - s.p0 };
    let len = d.hypot();
    if len > 0.0 {
        Vec2::new(-d.y, d.x) / len
    } else {
        Vec2::ZERO
    }
}

/// Zig Zag : `ridges` points par segment (plus les sommets), alternativement de part et
/// d'autre, à `size` le long de la normale ; `smooth` : points lisses (poignées le long de la
/// tangente, longueur de la portion).
pub fn zig_zag(path: &BezPath, size: f64, ridges: f64, smooth: bool) -> BezPath {
    let ridges = ridges.max(0.0).floor() as usize;
    let out: Vec<Contour> = contours(path)
        .into_iter()
        .map(|c| {
            let mut nodes = Vec::new();
            let mut dir = 1.0;
            let mut push = |p: Point, normal: Vec2, step: f64, dir: f64| {
                let q = p + normal * (size * dir);
                let tangent = Vec2::new(normal.y, -normal.x);
                let h = if smooth { tangent * step } else { Vec2::ZERO };
                nodes.push(Node {
                    p: q,
                    i: q - h,
                    o: q + h,
                });
            };
            for k in 0..c.segments().max(1) {
                if c.nodes.len() < 2 {
                    break;
                }
                let s = c.segment(k);
                let step = s.arclen(0.01) / ((ridges + 1) as f64 * 2.0);
                // Sommet de départ : normale du segment entrant et sortant moyennée.
                let n0 = normal_at(&s, 0.0);
                let n_in = if k > 0 || c.closed {
                    let prev = c.segment((k + c.segments() - 1) % c.segments());
                    normal_at(&prev, 1.0)
                } else {
                    n0
                };
                let nv = (n0 + n_in).normalize();
                let nv = if nv.is_finite() { nv } else { n0 };
                push(s.p0, nv, step, dir);
                dir = -dir;
                for j in 0..ridges {
                    let t = (j + 1) as f64 / (ridges + 1) as f64;
                    push(point_at(&s, t), normal_at(&s, t), step, dir);
                    dir = -dir;
                }
            }
            if !c.closed
                && let (Some(last), Some(s)) = (
                    c.nodes.last(),
                    (c.segments() > 0).then(|| c.segment(c.segments() - 1)),
                )
            {
                let step = s.arclen(0.01) / ((ridges + 1) as f64 * 2.0);
                push(last.p, normal_at(&s, 1.0), step, dir);
            }
            // Points anguleux : poignées confondues.
            if !smooth {
                for n in &mut nodes {
                    n.i = n.p;
                    n.o = n.p;
                }
            }
            Contour {
                nodes,
                closed: c.closed,
            }
        })
        .collect();
    to_path(&out)
}

/// Pucker & Bloat (`amount` en %) : les sommets vont vers le centre (moyenne des sommets du
/// contour) et leurs poignées s'en éloignent, ou l'inverse.
pub fn pucker_bloat(path: &BezPath, amount: f64) -> BezPath {
    let a = amount / 100.0;
    let out: Vec<Contour> = contours(path)
        .into_iter()
        .map(|c| {
            let n = c.nodes.len().max(1) as f64;
            let center = c
                .nodes
                .iter()
                .fold(Vec2::ZERO, |acc, v| acc + v.p.to_vec2())
                / n;
            let center = center.to_point();
            let nodes = c
                .nodes
                .iter()
                .map(|v| Node {
                    p: v.p + (center - v.p) * a,
                    i: v.i + (center - v.i) * -a,
                    o: v.o + (center - v.o) * -a,
                })
                .collect();
            Contour {
                nodes,
                closed: c.closed,
            }
        })
        .collect();
    to_path(&out)
}

/// Découpe chaque segment en `parts` morceaux (de Casteljau), pour les déformations.
fn subdivide(c: &Contour, parts: usize) -> Contour {
    let parts = parts.max(1);
    if c.nodes.len() < 2 || parts == 1 {
        return c.clone();
    }
    let mut nodes: Vec<Node> = Vec::new();
    for k in 0..c.segments() {
        let s = c.segment(k);
        for j in 0..parts {
            let piece = s.subsegment(j as f64 / parts as f64..(j + 1) as f64 / parts as f64);
            if let Some(last) = nodes.last_mut()
                && last.p.distance(piece.p0) < 1e-9
            {
                last.o = piece.p1;
            } else {
                nodes.push(Node {
                    p: piece.p0,
                    i: if j == 0 && k == 0 {
                        c.nodes[0].i
                    } else {
                        piece.p0
                    },
                    o: piece.p1,
                });
            }
            nodes.push(Node {
                p: piece.p3,
                i: piece.p2,
                o: piece.p3,
            });
        }
    }
    if c.closed && nodes.len() > 1 {
        // Le dernier point rejoint le premier.
        if let Some(last) = nodes.pop() {
            nodes[0].i = last.i;
        }
    }
    Contour {
        nodes,
        closed: c.closed,
    }
}

/// Twist : rotation de chaque point autour de `center`, d'un angle proportionnel à sa distance
/// (`angle` au point le plus éloigné). Segments subdivisés pour suivre la torsion.
pub fn twist(path: &BezPath, angle: f64, center: Point) -> BezPath {
    if angle == 0.0 {
        return path.clone();
    }
    let cs: Vec<Contour> = contours(path).iter().map(|c| subdivide(c, 8)).collect();
    let rmax = cs
        .iter()
        .flat_map(|c| c.nodes.iter())
        .map(|n| n.p.distance(center))
        .fold(0.0, f64::max)
        .max(1e-9);
    let rot = |p: Point| {
        let a = angle.to_radians() * p.distance(center) / rmax;
        let (s, co) = a.sin_cos();
        let d = p - center;
        center + Vec2::new(d.x * co - d.y * s, d.x * s + d.y * co)
    };
    let out: Vec<Contour> = cs
        .into_iter()
        .map(|c| Contour {
            nodes: c
                .nodes
                .iter()
                .map(|n| Node {
                    p: rot(n.p),
                    i: rot(n.i),
                    o: rot(n.o),
                })
                .collect(),
            closed: c.closed,
        })
        .collect();
    to_path(&out)
}

/// Paramètres de Wiggle Paths évalués.
#[derive(Debug, Clone, Copy)]
pub struct Wiggle {
    pub size: f64,
    pub detail: f64,
    /// Ondulations par seconde.
    pub speed: f64,
    /// 0–1.
    pub correlation: f64,
    /// Degrés (360 = une ondulation).
    pub temporal_phase: f64,
    pub spatial_phase: f64,
    pub seed: u32,
    pub smooth: bool,
}

/// Bruit de valeur lisse dans [−1, 1] (interpolation smoothstep entre tirages entiers).
fn value_noise(seed: u64, x: f64) -> f64 {
    let h = |k: i64| {
        let mut z = seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(k as u64)
            .wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z ^= z >> 31;
        z = z.wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 29;
        (z >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let k = x.floor();
    let f = x - k;
    let s = f * f * (3.0 - 2.0 * f);
    let k = k as i64;
    h(k) + (h(k + 1) - h(k)) * s
}

/// Wiggle Paths à l'instant `t` (s) : chaque sommet (après subdivision) est déplacé d'un bruit
/// lisse et déterministe, partagé à `correlation` près entre les sommets.
pub fn wiggle(path: &BezPath, w: &Wiggle, t: f64) -> BezPath {
    let parts = w.detail.max(1.0).round() as usize;
    let x = t * w.speed + w.temporal_phase / 360.0;
    let seed = u64::from(w.seed);
    let shared = Vec2::new(value_noise(seed * 4 + 1, x), value_noise(seed * 4 + 2, x));
    let mut index = 0u64;
    let out: Vec<Contour> = contours(path)
        .iter()
        .map(|c| subdivide(c, parts))
        .map(|c| Contour {
            nodes: c
                .nodes
                .iter()
                .map(|n| {
                    index += 1;
                    let xi = x + w.spatial_phase / 360.0 + index as f64 * 0.37;
                    let own = Vec2::new(
                        value_noise(seed * 4 + 3 + index * 2, xi),
                        value_noise(seed * 4 + 4 + index * 2, xi),
                    );
                    let d = (shared * w.correlation + own * (1.0 - w.correlation)) * w.size;
                    if w.smooth {
                        Node {
                            p: n.p + d,
                            i: n.i + d,
                            o: n.o + d,
                        }
                    } else {
                        Node::corner(n.p + d)
                    }
                })
                .collect(),
            closed: c.closed,
        })
        .collect();
    to_path(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Shape;

    fn square(s: f64) -> BezPath {
        kurbo::Rect::new(0.0, 0.0, s, s).to_path(0.0)
    }

    fn area(p: &BezPath) -> f64 {
        p.area().abs()
    }

    #[test]
    fn contours_round_trip() {
        let p = kurbo::Circle::new((5.0, 5.0), 3.0).to_path(0.01);
        let back = to_path(&contours(&p));
        assert!((area(&back) - area(&p)).abs() < 1e-9);
        let sq = square(10.0);
        let c = contours(&sq);
        assert_eq!((c.len(), c[0].nodes.len(), c[0].closed), (1, 4, true));
    }

    #[test]
    fn merge_modes() {
        let a = square(10.0);
        let b = kurbo::Rect::new(5.0, 0.0, 15.0, 10.0).to_path(0.0);
        let near = |p: &BezPath, v: f64| (area(p) - v).abs() < 1e-6;
        assert!(near(&merge(&[a.clone(), b.clone()], MergeMode::Add), 150.0));
        assert!(near(
            &merge(&[a.clone(), b.clone()], MergeMode::Subtract),
            50.0
        ));
        assert!(near(
            &merge(&[a.clone(), b.clone()], MergeMode::Intersect),
            50.0
        ));
        let x = merge(&[a, b], MergeMode::Exclude);
        assert!(near(&x, 100.0), "{}", area(&x));
    }

    #[test]
    fn offset_grows_and_shrinks() {
        // Carré de 10 grossi de 1 avec des angles vifs : 12 × 12.
        let g = offset(&square(10.0), 1.0, LineJoin::Miter, 4.0);
        assert!((area(&g) - 144.0).abs() < 0.05, "{}", area(&g));
        let s = offset(&square(10.0), -1.0, LineJoin::Miter, 4.0);
        assert!((area(&s) - 64.0).abs() < 0.05, "{}", area(&s));
        // Joints ronds : 100 + 4·10 + π.
        let r = offset(&square(10.0), 1.0, LineJoin::Round, 4.0);
        assert!(
            (area(&r) - (140.0 + std::f64::consts::PI)).abs() < 0.05,
            "{}",
            area(&r)
        );
    }

    #[test]
    fn round_corners_of_a_square() {
        // Rayon 2 : aire du carré moins 4 coins de (4 − π) (quart de cercle approché, 0,5519).
        let r = round_corners(&square(10.0), 2.0);
        let expected = 100.0 - 4.0 * (4.0 - std::f64::consts::PI);
        assert!((area(&r) - expected).abs() < 0.05, "{}", area(&r));
        assert_eq!(contours(&r)[0].nodes.len(), 8);
        // Le rayon est limité à la moitié des côtés.
        let big = round_corners(&square(10.0), 100.0);
        assert!(
            (area(&big) - std::f64::consts::PI * 25.0).abs() < 0.5,
            "{}",
            area(&big)
        );
    }

    #[test]
    fn zig_zag_counts_and_amplitude() {
        let line: BezPath = {
            let mut p = BezPath::new();
            p.move_to((0.0, 0.0));
            p.line_to((60.0, 0.0));
            p
        };
        let z = zig_zag(&line, 5.0, 2.0, false);
        let c = contours(&z);
        // 2 points intérieurs + les 2 extrémités.
        assert_eq!(c[0].nodes.len(), 4);
        let ys: Vec<f64> = c[0].nodes.iter().map(|n| n.p.y).collect();
        assert_eq!(ys, vec![5.0, -5.0, 5.0, -5.0]);
        let xs: Vec<f64> = c[0].nodes.iter().map(|n| n.p.x).collect();
        assert!((xs[1] - 20.0).abs() < 1e-9, "{xs:?}");
    }

    #[test]
    fn pucker_and_bloat() {
        // −100 % : les sommets restent, les poignées vont au centre (lottie) ; +50 % : à mi-chemin.
        let p = pucker_bloat(&square(10.0), 50.0);
        let c = contours(&p);
        assert!((c[0].nodes[0].p.x - 2.5).abs() < 1e-9 && (c[0].nodes[0].p.y - 2.5).abs() < 1e-9);
    }

    #[test]
    fn twist_keeps_the_center_and_rotates_the_rim() {
        let t = twist(&square(10.0), 90.0, Point::new(5.0, 5.0));
        // Le coin (0,0), le plus loin, tourne de 90° autour du centre : (10, 0).
        let c = contours(&t);
        assert!(
            c[0].nodes
                .iter()
                .any(|n| n.p.distance(Point::new(10.0, 0.0)) < 1e-9)
        );
    }

    #[test]
    fn wiggle_is_deterministic_and_bounded() {
        let w = Wiggle {
            size: 3.0,
            detail: 2.0,
            speed: 2.0,
            correlation: 0.5,
            temporal_phase: 0.0,
            spatial_phase: 0.0,
            seed: 7,
            smooth: false,
        };
        let a = wiggle(&square(10.0), &w, 0.3);
        assert_eq!(a, wiggle(&square(10.0), &w, 0.3));
        assert_ne!(a, wiggle(&square(10.0), &w, 0.6));
        let c = contours(&a);
        assert_eq!(c[0].nodes.len(), 8);
        let orig = contours(&to_path(&[subdivide(&contours(&square(10.0))[0], 2)]));
        for (n, o) in c[0].nodes.iter().zip(&orig[0].nodes) {
            assert!(n.p.distance(o.p) <= 3.0 * std::f64::consts::SQRT_2 + 1e-9);
        }
    }
}
