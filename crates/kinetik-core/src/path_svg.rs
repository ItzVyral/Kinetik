//! Conversion [`Path`] ↔ données de chemin SVG (attribut `d`), forme utilisée dans les fichiers
//! `.kinetik` (`docs/engine/format-projet.md`).
//!
//! Écriture : `M` puis un `L` par segment droit (tangentes nulles) ou un `C` par segment courbe,
//! puis `Z` si le chemin est fermé (le segment de fermeture n'est écrit que s'il est courbe).
//! Lecture : `M L H V C S Q T A Z` en absolu et en relatif ; les quadratiques sont converties
//! exactement en cubiques, les arcs elliptiques en cubiques d'au plus 90° (paramétrisation par
//! le centre de SVG 1.1, annexe F.6.5). Un seul contour par chemin (comme un élément Path d'AE).

use crate::{Path, Vertex};
use glam::DVec2;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt::{self, Write};

/// Erreur d'analyse d'un chemin SVG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsePathError(pub String);

impl fmt::Display for ParsePathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "chemin SVG invalide : {}", self.0)
    }
}

impl std::error::Error for ParsePathError {}

fn push_point(out: &mut String, p: DVec2) {
    // `{}` sur f64 donne la plus courte écriture qui relit le même nombre.
    let _ = write!(out, "{} {}", p.x, p.y);
}

impl Path {
    /// Données de chemin SVG.
    pub fn to_svg(&self) -> String {
        let mut out = String::new();
        let Some(first) = self.vertices.first() else {
            return out;
        };
        out.push('M');
        push_point(&mut out, first.point);
        let n = self.vertices.len();
        for (i, [_, c0, c1, p1]) in self.segments().enumerate() {
            let a = self.vertices[i];
            let b = self.vertices[(i + 1) % n];
            let closing = self.closed && i + 1 == n;
            let straight = a.out_tangent == DVec2::ZERO && b.in_tangent == DVec2::ZERO;
            if closing && straight {
                break; // `Z` trace le segment droit de fermeture
            }
            if straight {
                out.push_str(" L");
            } else {
                out.push_str(" C");
                push_point(&mut out, c0);
                out.push(' ');
                push_point(&mut out, c1);
                out.push(' ');
            }
            push_point(&mut out, p1);
        }
        if self.closed {
            out.push_str(" Z");
        }
        out
    }

    /// Analyse des données de chemin SVG.
    pub fn from_svg(d: &str) -> Result<Path, ParsePathError> {
        Parser::new(d).parse()
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    vertices: Vec<Vertex>,
    closed: bool,
    started: bool,
    current: DVec2,
    /// Dernier point de contrôle cubique (pour `S`) ou quadratique (pour `T`).
    last_cubic: Option<DVec2>,
    last_quad: Option<DVec2>,
}

impl<'a> Parser<'a> {
    fn new(d: &'a str) -> Self {
        Self {
            s: d.as_bytes(),
            i: 0,
            vertices: Vec::new(),
            closed: false,
            started: false,
            current: DVec2::ZERO,
            last_cubic: None,
            last_quad: None,
        }
    }

    fn err(&self, msg: &str) -> ParsePathError {
        ParsePathError(format!("{msg} (position {})", self.i))
    }

    fn skip_separators(&mut self) {
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_whitespace() || self.s[self.i] == b',')
        {
            self.i += 1;
        }
    }

    fn peek_number(&mut self) -> bool {
        self.skip_separators();
        self.i < self.s.len() && matches!(self.s[self.i], b'0'..=b'9' | b'-' | b'+' | b'.')
    }

    fn number(&mut self) -> Result<f64, ParsePathError> {
        self.skip_separators();
        let start = self.i;
        let s = self.s;
        let mut j = self.i;
        if j < s.len() && matches!(s[j], b'-' | b'+') {
            j += 1;
        }
        let mut seen_dot = false;
        while j < s.len() && (s[j].is_ascii_digit() || (s[j] == b'.' && !seen_dot)) {
            seen_dot |= s[j] == b'.';
            j += 1;
        }
        if j < s.len() && matches!(s[j], b'e' | b'E') {
            let mut k = j + 1;
            if k < s.len() && matches!(s[k], b'-' | b'+') {
                k += 1;
            }
            if k < s.len() && s[k].is_ascii_digit() {
                while k < s.len() && s[k].is_ascii_digit() {
                    k += 1;
                }
                j = k;
            }
        }
        let text = std::str::from_utf8(&s[start..j]).map_err(|_| self.err("caractère invalide"))?;
        let v: f64 = text.parse().map_err(|_| self.err("nombre attendu"))?;
        if !v.is_finite() {
            return Err(self.err("nombre non fini"));
        }
        self.i = j;
        Ok(v)
    }

    fn point(&mut self, relative: bool) -> Result<DVec2, ParsePathError> {
        let p = DVec2::new(self.number()?, self.number()?);
        Ok(if relative { self.current + p } else { p })
    }

    fn line_to(&mut self, p: DVec2) {
        self.vertices.push(Vertex::corner(p));
        self.current = p;
        self.last_cubic = None;
        self.last_quad = None;
    }

    fn cubic_to(&mut self, c0: DVec2, c1: DVec2, p: DVec2) {
        if let Some(last) = self.vertices.last_mut() {
            last.out_tangent = c0 - last.point;
        }
        self.vertices.push(Vertex::smooth(p, c1 - p, DVec2::ZERO));
        self.current = p;
        self.last_cubic = Some(c1);
        self.last_quad = None;
    }

    fn quad_to(&mut self, q: DVec2, p: DVec2) {
        let p0 = self.current;
        self.cubic_to(p0 + (q - p0) * (2.0 / 3.0), p + (q - p) * (2.0 / 3.0), p);
        self.last_cubic = None;
        self.last_quad = Some(q);
    }

    /// Arc elliptique de SVG (annexe F.6.5 de SVG 1.1 : rayons corrigés, centre, angles), en
    /// cubiques d'au plus 90° (poignées 4/3·tan(δ/4)).
    fn arc_to(&mut self, r: DVec2, phi_deg: f64, large: bool, sweep: bool, p: DVec2) {
        let p0 = self.current;
        let (mut rx, mut ry) = (r.x.abs(), r.y.abs());
        if p0 == p {
            return;
        }
        if rx == 0.0 || ry == 0.0 {
            self.line_to(p);
            return;
        }
        let (sin, cos) = phi_deg.to_radians().sin_cos();
        let d = (p0 - p) / 2.0;
        let x1 = cos * d.x + sin * d.y;
        let y1 = -sin * d.x + cos * d.y;
        let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
        if lambda > 1.0 {
            rx *= lambda.sqrt();
            ry *= lambda.sqrt();
        }
        let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
        let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
        let sign = if large == sweep { -1.0 } else { 1.0 };
        let coef = sign * (num / den).max(0.0).sqrt();
        let (cx1, cy1) = (coef * rx * y1 / ry, -coef * ry * x1 / rx);
        let mid = (p0 + p) / 2.0;
        let center = DVec2::new(cos * cx1 - sin * cy1 + mid.x, sin * cx1 + cos * cy1 + mid.y);
        let angle = |u: DVec2, v: DVec2| {
            let a = u.angle_to(v);
            if a.is_finite() { a } else { 0.0 }
        };
        let theta1 = angle(DVec2::X, DVec2::new((x1 - cx1) / rx, (y1 - cy1) / ry));
        let mut delta = angle(
            DVec2::new((x1 - cx1) / rx, (y1 - cy1) / ry),
            DVec2::new((-x1 - cx1) / rx, (-y1 - cy1) / ry),
        );
        if !sweep && delta > 0.0 {
            delta -= std::f64::consts::TAU;
        } else if sweep && delta < 0.0 {
            delta += std::f64::consts::TAU;
        }
        let map = |u: DVec2| {
            center
                + DVec2::new(
                    rx * u.x * cos - ry * u.y * sin,
                    rx * u.x * sin + ry * u.y * cos,
                )
        };
        let n = (delta.abs() / std::f64::consts::FRAC_PI_2 - 1e-9)
            .ceil()
            .max(1.0) as usize;
        let step = delta / n as f64;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        for i in 0..n {
            let a0 = theta1 + step * i as f64;
            let a1 = a0 + step;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let end = if i + 1 == n {
                p
            } else {
                map(DVec2::new(c1, s1))
            };
            self.cubic_to(
                map(DVec2::new(c0 - k * s0, s0 + k * c0)),
                map(DVec2::new(c1 + k * s1, s1 - k * c1)),
                end,
            );
        }
        self.last_cubic = None;
    }

    fn close(&mut self) {
        self.closed = true;
        // Un dernier sommet confondu avec le premier est fusionné (convention AE/Lottie).
        if self.vertices.len() > 1 {
            let n = self.vertices.len();
            if self.vertices[n - 1].point == self.vertices[0].point {
                if let Some(last) = self.vertices.pop() {
                    self.vertices[0].in_tangent = last.in_tangent;
                }
            }
        }
    }

    fn parse(mut self) -> Result<Path, ParsePathError> {
        let mut command: Option<u8> = None;
        loop {
            self.skip_separators();
            if self.i >= self.s.len() {
                break;
            }
            let c = self.s[self.i];
            if c.is_ascii_alphabetic() {
                self.i += 1;
                command = Some(c);
            } else if command.is_none() {
                return Err(self.err("commande attendue"));
            }
            let Some(cmd) = command else { break };
            if self.closed {
                return Err(self.err("un seul contour par chemin (rien après Z)"));
            }
            let rel = cmd.is_ascii_lowercase();
            match cmd.to_ascii_uppercase() {
                b'M' => {
                    if self.started {
                        return Err(self.err("un seul contour par chemin (un seul M)"));
                    }
                    let p = self.point(rel)?;
                    self.started = true;
                    self.line_to(p);
                    // Paires suivantes implicites : lignes.
                    command = Some(if rel { b'l' } else { b'L' });
                    continue;
                }
                _ if !self.started => return Err(self.err("le chemin doit commencer par M")),
                b'L' => {
                    let p = self.point(rel)?;
                    self.line_to(p);
                }
                b'H' => {
                    let x = self.number()?;
                    let p = DVec2::new(if rel { self.current.x + x } else { x }, self.current.y);
                    self.line_to(p);
                }
                b'V' => {
                    let y = self.number()?;
                    let p = DVec2::new(self.current.x, if rel { self.current.y + y } else { y });
                    self.line_to(p);
                }
                b'C' => {
                    let c0 = self.point(rel)?;
                    let c1 = self.point(rel)?;
                    let p = self.point(rel)?;
                    self.cubic_to(c0, c1, p);
                }
                b'S' => {
                    let c0 = self
                        .last_cubic
                        .map_or(self.current, |c| 2.0 * self.current - c);
                    let c1 = self.point(rel)?;
                    let p = self.point(rel)?;
                    self.cubic_to(c0, c1, p);
                }
                b'Q' => {
                    let q = self.point(rel)?;
                    let p = self.point(rel)?;
                    self.quad_to(q, p);
                }
                b'T' => {
                    let q = self
                        .last_quad
                        .map_or(self.current, |c| 2.0 * self.current - c);
                    let p = self.point(rel)?;
                    self.quad_to(q, p);
                }
                b'Z' => {
                    self.close();
                    command = None;
                    continue;
                }
                b'A' => {
                    let rx = self.number()?;
                    let ry = self.number()?;
                    let phi = self.number()?;
                    let large = self.number()? != 0.0;
                    let sweep = self.number()? != 0.0;
                    let p = self.point(rel)?;
                    self.arc_to(DVec2::new(rx, ry), phi, large, sweep, p);
                }
                other => return Err(self.err(&format!("commande inconnue « {} »", other as char))),
            }
            if !self.peek_number() {
                command = None;
            }
        }
        Ok(Path::new(self.vertices, self.closed))
    }
}

impl Serialize for Path {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_svg())
    }
}

impl<'de> Deserialize<'de> for Path {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Path::from_svg(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn writes_lines_and_curves() {
        let p = Path::new(
            vec![
                Vertex::smooth(v(20.0, 40.0), v(0.0, 0.0), v(120.0, -30.0)),
                Vertex::smooth(v(330.0, 30.0), v(-30.0, -30.0), v(0.0, 0.0)),
                Vertex::corner(v(340.0, 150.0)),
            ],
            false,
        );
        assert_eq!(p.to_svg(), "M20 40 C140 10 300 0 330 30 L340 150");
        assert_eq!(Path::default().to_svg(), "");
    }

    #[test]
    fn arcs_become_quarter_cubics() {
        // Demi-cercle de rayon 10 de (0,0) à (20,0), sens horaire (y vers le bas) : 2 quarts.
        let p = Path::from_svg("M0 0 A10 10 0 0 1 20 0").unwrap();
        assert_eq!(p.vertices.len(), 3);
        let mid = p.vertices[1].point;
        assert!((mid - v(10.0, -10.0)).length() < 1e-9, "{mid}");
        let k = 4.0 / 3.0 * (std::f64::consts::FRAC_PI_8).tan() * 10.0;
        assert!((p.vertices[0].out_tangent - v(0.0, -k)).length() < 1e-9);
        assert!((p.vertices[2].point - v(20.0, 0.0)).length() < 1e-12);
        // Encoche du billet de la référence (relatif, sens antihoraire) : vers l'intérieur.
        let n = Path::from_svg("M100 40 a10 10 0 0 0 0 20").unwrap();
        assert!((n.vertices[1].point - v(90.0, 50.0)).length() < 1e-9);
        // Rayons trop petits : agrandis (demi-cercle), grand arc de la lune (> 180°).
        let s = Path::from_svg("M0 0 A1 1 0 0 1 20 0").unwrap();
        assert!((s.vertices[1].point - v(10.0, -10.0)).length() < 1e-9);
        let moon = Path::from_svg("M44 6 A26 26 0 1 0 58 48 A20 20 0 1 1 44 6Z").unwrap();
        assert!(moon.closed && moon.vertices.len() >= 5, "{}", moon.to_svg());
        // Rayon nul : segment droit.
        assert_eq!(
            Path::from_svg("M0 0 A0 5 0 0 1 4 0").unwrap().to_svg(),
            "M0 0 L4 0"
        );
    }

    #[test]
    fn closed_paths() {
        let tri = Path::polyline([v(0.0, 0.0), v(10.0, 0.0), v(0.0, 10.0)], true);
        assert_eq!(tri.to_svg(), "M0 0 L10 0 L0 10 Z");
        assert_eq!(Path::from_svg("M0 0 L10 0 L0 10 Z").unwrap(), tri);
        // Segment de fermeture courbe : écrit explicitement, puis Z.
        let mut round = tri.clone();
        round.vertices[0].in_tangent = v(-5.0, 0.0);
        let d = round.to_svg();
        assert_eq!(d, "M0 0 L10 0 L0 10 C0 10 -5 0 0 0 Z");
        assert_eq!(Path::from_svg(&d).unwrap(), round);
    }

    #[test]
    fn reference_zigzag_parses() {
        // Zigzag de docs/engine/format-projet.md.
        let p = Path::from_svg(
            "M20 40 C 140 10, 300 0, 330 30 C 350 60, 60 100, 40 130 C 20 160, 320 120, 340 150",
        )
        .unwrap();
        assert_eq!(p.len(), 4);
        assert!(!p.closed);
        assert_eq!(p.vertices[0].out_tangent, v(120.0, -30.0));
        assert_eq!(p.vertices[1].in_tangent, v(-30.0, -30.0));
        assert_eq!(p.vertices[1].out_tangent, v(20.0, 30.0));
        assert_eq!(p.vertices[3].point, v(340.0, 150.0));
        // Réécriture puis relecture : même chemin.
        assert_eq!(Path::from_svg(&p.to_svg()).unwrap(), p);
    }

    #[test]
    fn relative_and_shorthand_commands() {
        let p = Path::from_svg("m10 10 h5 v5 l-5 0z").unwrap();
        let pts: Vec<_> = p.vertices.iter().map(|x| x.point).collect();
        assert_eq!(
            pts,
            [v(10.0, 10.0), v(15.0, 10.0), v(15.0, 15.0), v(10.0, 15.0)]
        );
        assert!(p.closed);
        // Paires implicites après M = lignes ; nombres collés « 10-5 » et exposants.
        let q = Path::from_svg("M0,0 10-5 2e1 0").unwrap();
        assert_eq!(q.vertices[1].point, v(10.0, -5.0));
        assert_eq!(q.vertices[2].point, v(20.0, 0.0));
    }

    #[test]
    fn smooth_and_quadratic_commands() {
        let s = Path::from_svg("M0 0 C0 10 10 10 10 0 S20 -10 20 0").unwrap();
        // S reflète le point de contrôle précédent (10, 10) autour de (10, 0) → (10, −10).
        assert_eq!(s.vertices[1].out_tangent, v(0.0, -10.0));
        let q = Path::from_svg("M0 0 Q 15 30 30 0").unwrap();
        assert_eq!(q.vertices[0].out_tangent, v(10.0, 20.0)); // 2/3 de (15, 30)
        assert_eq!(q.vertices[1].in_tangent, v(-10.0, 20.0));
        let t = Path::from_svg("M0 0 Q 15 30 30 0 T 60 0").unwrap();
        assert_eq!(t.vertices[1].out_tangent, v(10.0, -20.0)); // contrôle réfléchi (45, −30)
    }

    #[test]
    fn rejects_invalid_paths() {
        for bad in [
            "L10 10",
            "M0 0 L",
            "M0 0 Z L1 1",
            "M0 0 M1 1",
            "M0 0 X",
            "10 10",
            "M0 0 L1e999 0",
        ] {
            assert!(Path::from_svg(bad).is_err(), "{bad}");
        }
        assert!(Path::from_svg("").unwrap().is_empty());
    }
}
