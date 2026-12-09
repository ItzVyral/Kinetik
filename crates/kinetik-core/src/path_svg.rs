//! Conversion [`Path`] ↔ données de chemin SVG (attribut `d`), forme utilisée dans les fichiers
//! `.kinetik` (`docs/engine/format-projet.md`).
//!
//! Écriture : `M` puis un `L` par segment droit (tangentes nulles) ou un `C` par segment courbe,
//! puis `Z` si le chemin est fermé (le segment de fermeture n'est écrit que s'il est courbe).
//! Lecture : `M L H V C S Q T Z` en absolu et en relatif ; les quadratiques sont converties
//! exactement en cubiques. Un seul contour par chemin (comme un élément Path d'AE) ; les arcs `A`
//! ne sont pas acceptés ici (l'import SVG complet passera par `usvg`, phase 8).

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
                b'A' => return Err(self.err("les arcs (A) ne sont pas pris en charge")),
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
            "M0 0 A5 5 0 0 1 10 10",
            "M0 0 X",
            "10 10",
            "M0 0 L1e999 0",
        ] {
            assert!(Path::from_svg(bad).is_err(), "{bad}");
        }
        assert!(Path::from_svg("").unwrap().is_empty());
    }
}
