//! Trim Paths (`docs/after-effects/04-shape-layers.md` §4, « Trim Paths — maths »).
//!
//! ```text
//! a = (start + offset/360) mod 1 ; b = (end + offset/360) mod 1
//! → ne garder que la portion [a·L, b·L] (en deux morceaux si on dépasse la fin)
//! ```
//! Comme AE (et lottie-web) : `start > end` est équivalent à `end > start`, `end − start ≥ 100 %`
//! laisse le chemin intact (fermé reste fermé), `start = end` le vide. La longueur d'arc est
//! calculée par kurbo (quadrature de Legendre-Gauss adaptative) à [`ARCLEN_ACCURACY`] près.

use kurbo::{BezPath, Line, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point};

/// Précision des calculs de longueur d'arc (px).
pub const ARCLEN_ACCURACY: f64 = 1e-6;

/// Portion à conserver, en fractions de la longueur totale.
#[derive(Debug, Clone, PartialEq)]
pub enum TrimRange {
    /// Rien à dessiner.
    Empty,
    /// Chemin intact.
    Full,
    /// Un ou deux intervalles `[a, b] ⊂ [0, 1]`, dans l'ordre de parcours (le second commence à 0
    /// quand la portion « déborde » la fin du chemin).
    Ranges(Vec<(f64, f64)>),
}

/// Intervalles à garder pour `start`, `end` (en %) et `offset` (en degrés).
pub fn trim_range(start: f64, end: f64, offset: f64) -> TrimRange {
    let (mut s, mut e) = (
        start.clamp(0.0, 100.0) / 100.0,
        end.clamp(0.0, 100.0) / 100.0,
    );
    if s > e {
        std::mem::swap(&mut s, &mut e);
    }
    if e - s >= 1.0 - 1e-12 {
        return TrimRange::Full;
    }
    if e - s <= 1e-12 {
        return TrimRange::Empty;
    }
    let o = (offset / 360.0).rem_euclid(1.0);
    s += o;
    e += o;
    if s >= 1.0 {
        s -= 1.0;
        e -= 1.0;
    }
    if e <= 1.0 {
        TrimRange::Ranges(vec![(s, e)])
    } else {
        TrimRange::Ranges(vec![(s, 1.0), (0.0, e - 1.0)])
    }
}

/// Un sous-chemin : ses segments (le segment de fermeture est explicite) et sa fermeture.
#[derive(Debug, Clone)]
struct Subpath {
    segs: Vec<PathSeg>,
    closed: bool,
}

fn subpaths(path: &BezPath) -> Vec<Subpath> {
    let mut out = Vec::new();
    let mut segs: Vec<PathSeg> = Vec::new();
    let (mut start, mut last) = (Point::ZERO, Point::ZERO);
    let flush = |segs: &mut Vec<PathSeg>, closed: bool, out: &mut Vec<Subpath>| {
        if !segs.is_empty() {
            out.push(Subpath {
                segs: std::mem::take(segs),
                closed,
            });
        }
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                flush(&mut segs, false, &mut out);
                start = p;
                last = p;
            }
            PathEl::LineTo(p) => {
                segs.push(PathSeg::Line(Line::new(last, p)));
                last = p;
            }
            PathEl::QuadTo(c, p) => {
                segs.push(PathSeg::Quad(kurbo::QuadBez::new(last, c, p)));
                last = p;
            }
            PathEl::CurveTo(c0, c1, p) => {
                segs.push(PathSeg::Cubic(kurbo::CubicBez::new(last, c0, c1, p)));
                last = p;
            }
            PathEl::ClosePath => {
                if last != start {
                    segs.push(PathSeg::Line(Line::new(last, start)));
                }
                last = start;
                flush(&mut segs, true, &mut out);
            }
        }
    }
    flush(&mut segs, false, &mut out);
    out
}

/// Longueur d'arc d'un chemin (tous sous-chemins, fermetures comprises).
pub fn path_length(path: &BezPath) -> f64 {
    subpaths(path)
        .iter()
        .flat_map(|s| &s.segs)
        .map(|s| s.arclen(ARCLEN_ACCURACY))
        .sum()
}

/// Morceaux de segments `[from, to]` (en longueur) d'une suite de sous-chemins.
fn extract(subs: &[Subpath], lens: &[Vec<f64>], from: f64, to: f64) -> Vec<Vec<PathSeg>> {
    let mut pieces: Vec<Vec<PathSeg>> = Vec::new();
    let mut acc = 0.0;
    for (sub, sub_lens) in subs.iter().zip(lens) {
        let mut current: Vec<PathSeg> = Vec::new();
        for (seg, &len) in sub.segs.iter().zip(sub_lens) {
            let (a, b) = (acc, acc + len);
            acc = b;
            if b <= from || a >= to || len <= 0.0 {
                continue;
            }
            let t0 = if from > a {
                seg.inv_arclen(from - a, ARCLEN_ACCURACY)
            } else {
                0.0
            };
            let t1 = if to < b {
                seg.inv_arclen(to - a, ARCLEN_ACCURACY)
            } else {
                1.0
            };
            if t1 > t0 {
                current.push(if t0 == 0.0 && t1 == 1.0 {
                    *seg
                } else {
                    seg.subsegment(t0..t1)
                });
            }
        }
        if !current.is_empty() {
            pieces.push(current);
        }
    }
    pieces
}

fn push_piece(out: &mut BezPath, piece: &[PathSeg], continue_subpath: bool) {
    let Some(first) = piece.first() else { return };
    if !continue_subpath {
        out.move_to(first.start());
    }
    for seg in piece {
        out.push(seg.as_path_el());
    }
}

fn seg_lengths(subs: &[Subpath]) -> Vec<Vec<f64>> {
    subs.iter()
        .map(|s| s.segs.iter().map(|g| g.arclen(ARCLEN_ACCURACY)).collect())
        .collect()
}

/// Coupe un chemin (ses sous-chemins mis bout à bout) selon `range`.
pub fn trim_path(path: &BezPath, range: &TrimRange) -> BezPath {
    let ranges = match range {
        TrimRange::Full => return path.clone(),
        TrimRange::Empty => return BezPath::new(),
        TrimRange::Ranges(r) => r,
    };
    let subs = subpaths(path);
    let lens = seg_lengths(&subs);
    let total: f64 = lens.iter().flatten().sum();
    let mut out = BezPath::new();
    if total <= 0.0 {
        return out;
    }
    // Débordement sur un unique sous-chemin fermé : les deux morceaux se rejoignent au point de
    // départ, on les trace d'un seul tenant (jointure propre au lieu de deux extrémités).
    let wrap_closed = ranges.len() == 2 && subs.len() == 1 && subs[0].closed;
    for (k, &(a, b)) in ranges.iter().enumerate() {
        for (j, piece) in extract(&subs, &lens, a * total, b * total)
            .iter()
            .enumerate()
        {
            push_piece(&mut out, piece, wrap_closed && k == 1 && j == 0);
        }
    }
    out
}

/// Trim Paths sur plusieurs chemins. `individual = false` (« Simultaneously ») : chaque chemin est
/// coupé avec les mêmes paramètres ; `true` (« Individually ») : les chemins sont mis bout à bout
/// et la portion est prise sur la longueur totale.
pub fn trim_paths(paths: &[BezPath], range: &TrimRange, individual: bool) -> Vec<BezPath> {
    if !individual {
        return paths.iter().map(|p| trim_path(p, range)).collect();
    }
    let ranges = match range {
        TrimRange::Full => return paths.to_vec(),
        TrimRange::Empty => return vec![BezPath::new(); paths.len()],
        TrimRange::Ranges(r) => r,
    };
    let lengths: Vec<f64> = paths.iter().map(path_length).collect();
    let total: f64 = lengths.iter().sum();
    let mut acc = 0.0;
    paths
        .iter()
        .zip(&lengths)
        .map(|(p, &len)| {
            let (start, end) = (acc, acc + len);
            acc = end;
            if len <= 0.0 || total <= 0.0 {
                return BezPath::new();
            }
            // Intersection de chaque intervalle global avec [start, end], ramenée à ce chemin.
            let local: Vec<(f64, f64)> = ranges
                .iter()
                .filter_map(|&(a, b)| {
                    let (a, b) = ((a * total).max(start), (b * total).min(end));
                    (b > a).then(|| ((a - start) / len, (b - start) / len))
                })
                .collect();
            if local.is_empty() {
                BezPath::new()
            } else if local == [(0.0, 1.0)] {
                p.clone()
            } else {
                trim_path(p, &TrimRange::Ranges(local))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Circle, Shape};

    fn line(x0: f64, x1: f64) -> BezPath {
        let mut p = BezPath::new();
        p.move_to((x0, 0.0));
        p.line_to((x1, 0.0));
        p
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    fn first_point(p: &BezPath) -> Point {
        match p.elements().first() {
            Some(PathEl::MoveTo(pt)) => *pt,
            other => panic!("{other:?}"),
        }
    }

    fn move_count(p: &BezPath) -> usize {
        p.elements()
            .iter()
            .filter(|e| matches!(e, PathEl::MoveTo(_)))
            .count()
    }

    #[test]
    fn range_math() {
        assert_eq!(trim_range(0.0, 100.0, 0.0), TrimRange::Full);
        assert_eq!(trim_range(30.0, 30.0, 45.0), TrimRange::Empty);
        assert_eq!(trim_range(0.0, 0.0, 0.0), TrimRange::Empty);
        assert_eq!(
            trim_range(25.0, 75.0, 0.0),
            TrimRange::Ranges(vec![(0.25, 0.75)])
        );
        assert_eq!(
            trim_range(75.0, 25.0, 0.0),
            TrimRange::Ranges(vec![(0.25, 0.75)])
        ); // échange
        assert_eq!(
            trim_range(0.0, 50.0, 90.0),
            TrimRange::Ranges(vec![(0.25, 0.75)])
        );
        assert_eq!(
            trim_range(0.0, 50.0, -90.0),
            TrimRange::Ranges(vec![(0.75, 1.0), (0.0, 0.25)])
        );
        assert_eq!(
            trim_range(50.0, 100.0, 450.0),
            TrimRange::Ranges(vec![(0.75, 1.0), (0.0, 0.25)])
        );
        assert_eq!(trim_range(-20.0, 140.0, 33.0), TrimRange::Full); // bornage à [0, 100]
    }

    #[test]
    fn trims_a_line() {
        let t = trim_path(&line(0.0, 100.0), &trim_range(25.0, 75.0, 0.0));
        assert!(close(path_length(&t), 50.0, 1e-9));
        assert_eq!(first_point(&t), Point::new(25.0, 0.0));
        assert!(
            trim_path(&line(0.0, 100.0), &TrimRange::Empty)
                .elements()
                .is_empty()
        );
    }

    #[test]
    fn trim_0_50_100_percent() {
        let full = line(0.0, 80.0);
        assert!(
            trim_path(&full, &trim_range(0.0, 0.0, 0.0))
                .elements()
                .is_empty()
        );
        assert!(close(
            path_length(&trim_path(&full, &trim_range(0.0, 50.0, 0.0))),
            40.0,
            1e-9
        ));
        assert_eq!(trim_path(&full, &trim_range(0.0, 100.0, 0.0)), full);
    }

    #[test]
    fn arc_length_is_precise_on_curves() {
        // Cercle de rayon 100 : périmètre 2π·100 à 0,05 % près (l'approximation cubique de kurbo
        // elle-même est la seule source d'écart, la longueur d'arc est quasi exacte).
        let c = Circle::new((0.0, 0.0), 100.0).to_path(1e-9);
        let l = path_length(&c);
        assert!(close(l, std::f64::consts::TAU * 100.0, 0.05), "{l}");
        // Moitié de la longueur : vérifiée par recalcul sur le morceau extrait.
        let half = trim_path(&c, &trim_range(0.0, 50.0, 0.0));
        assert!(close(path_length(&half), l / 2.0, 1e-5));
        // Le point de coupe est bien à mi-parcours (diamétralement opposé au départ).
        let start = first_point(&c);
        let end = half.segments().last().unwrap().end();
        assert!(
            close(start.distance(end), 200.0, 1e-3),
            "{}",
            start.distance(end)
        );
    }

    #[test]
    fn full_range_keeps_closed_paths_closed() {
        let c = Circle::new((0.0, 0.0), 10.0).to_path(1e-6);
        let t = trim_path(&c, &trim_range(0.0, 100.0, 37.0));
        assert_eq!(t, c);
    }

    #[test]
    fn wrapping_a_closed_path_draws_one_piece() {
        let mut sq = BezPath::new();
        sq.move_to((0.0, 0.0));
        sq.line_to((10.0, 0.0));
        sq.line_to((10.0, 10.0));
        sq.line_to((0.0, 10.0));
        sq.close_path();
        let t = trim_path(&sq, &trim_range(0.0, 50.0, -90.0)); // [0,75 ; 1] + [0 ; 0,25]
        assert_eq!(move_count(&t), 1);
        assert!(close(path_length(&t), 20.0, 1e-9));
        assert_eq!(first_point(&t), Point::new(0.0, 10.0));
        // Sur un chemin ouvert, deux morceaux disjoints.
        let t = trim_path(&line(0.0, 100.0), &trim_range(0.0, 50.0, -90.0));
        assert_eq!(move_count(&t), 2);
        assert!(close(path_length(&t), 50.0, 1e-9));
    }

    #[test]
    fn multiple_subpaths_are_concatenated() {
        let mut p = line(0.0, 10.0);
        p.move_to((0.0, 5.0));
        p.line_to((30.0, 5.0));
        let t = trim_path(&p, &trim_range(0.0, 50.0, 0.0)); // 20 sur 40 : 10 + 10
        assert_eq!(move_count(&t), 2);
        assert!(close(path_length(&t), 20.0, 1e-9));
    }

    #[test]
    fn simultaneous_vs_individual() {
        let paths = [line(0.0, 10.0), line(0.0, 30.0)];
        let r = trim_range(0.0, 50.0, 0.0);
        let sim = trim_paths(&paths, &r, false);
        assert!(close(path_length(&sim[0]), 5.0, 1e-9));
        assert!(close(path_length(&sim[1]), 15.0, 1e-9));
        let ind = trim_paths(&paths, &r, true); // 20 sur 40 : tout le 1er, 10 du 2e
        assert!(close(path_length(&ind[0]), 10.0, 1e-9));
        assert!(close(path_length(&ind[1]), 10.0, 1e-9));
        let late = trim_paths(&paths, &trim_range(75.0, 100.0, 0.0), true);
        assert!(late[0].elements().is_empty());
        assert!(close(path_length(&late[1]), 10.0, 1e-9));
    }

    #[test]
    fn degenerate_paths() {
        assert!(
            trim_path(&BezPath::new(), &trim_range(10.0, 20.0, 0.0))
                .elements()
                .is_empty()
        );
        let mut dot = BezPath::new();
        dot.move_to((1.0, 1.0));
        dot.line_to((1.0, 1.0));
        assert!(
            trim_path(&dot, &trim_range(10.0, 20.0, 0.0))
                .elements()
                .is_empty()
        );
        assert_eq!(path_length(&BezPath::new()), 0.0);
    }
}
