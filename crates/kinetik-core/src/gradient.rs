//! Dégradés de couleur (`docs/after-effects/04-shape-layers.md` §3).
//!
//! Un dégradé est une liste d'arrêts `(position 0–1, couleur linéaire avec alpha)` : AE sépare les
//! arrêts de couleur et d'opacité, Kinetik les fusionne (l'alpha de chaque arrêt porte l'opacité).

use crate::{Animatable, Color};
use serde::{Deserialize, Serialize};

/// Dégradé : arrêts triés par position. S'écrit `[(0.0, "#FF7300"), (1.0, "#1236FF")]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Gradient(pub Vec<(f64, Color)>);

impl Default for Gradient {
    /// Noir → blanc.
    fn default() -> Self {
        Gradient(vec![(0.0, Color::BLACK), (1.0, Color::WHITE)])
    }
}

impl Gradient {
    pub fn new(stops: impl IntoIterator<Item = (f64, Color)>) -> Self {
        let mut g = Gradient(stops.into_iter().collect());
        g.sort();
        g
    }

    /// Trie les arrêts par position (tri stable) et borne les positions à [0, 1].
    pub fn sort(&mut self) {
        for (o, _) in &mut self.0 {
            *o = o.clamp(0.0, 1.0);
        }
        self.0.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    /// Couleur à la position `x` (interpolation linéaire entre arrêts, en linéaire).
    pub fn sample(&self, x: f64) -> Color {
        let stops = &self.0;
        let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
            return Color::TRANSPARENT;
        };
        if x <= first.0 {
            return first.1;
        }
        if x >= last.0 {
            return last.1;
        }
        let i = stops.partition_point(|s| s.0 <= x);
        let (a, b) = (stops[i - 1], stops[i]);
        let span = b.0 - a.0;
        if span <= 0.0 {
            return b.1;
        }
        Color::lerp(&a.1, &b.1, (x - a.0) / span)
    }
}

impl Animatable for Gradient {
    /// Arrêt par arrêt si les nombres d'arrêts sont égaux, sinon tenu (comme `Path`).
    fn lerp(a: &Self, b: &Self, u: f64) -> Self {
        if a.0.len() != b.0.len() {
            return if u >= 1.0 { b.clone() } else { a.clone() };
        }
        Gradient(
            a.0.iter()
                .zip(&b.0)
                .map(|(x, y)| (f64::lerp(&x.0, &y.0, u), Color::lerp(&x.1, &y.1, u)))
                .collect(),
        )
    }

    fn span(_a: &Self, _b: &Self) -> f64 {
        100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling() {
        let g = Gradient::new([(1.0, Color::WHITE), (0.0, Color::BLACK)]);
        assert_eq!(g.0[0].1, Color::BLACK); // trié
        assert_eq!(g.sample(-1.0), Color::BLACK);
        assert_eq!(g.sample(0.5), Color::linear(0.5, 0.5, 0.5, 1.0));
        assert_eq!(g.sample(2.0), Color::WHITE);
        assert_eq!(Gradient(vec![]).sample(0.5), Color::TRANSPARENT);
    }

    #[test]
    fn animation() {
        let a = Gradient::new([(0.0, Color::BLACK), (1.0, Color::BLACK)]);
        let b = Gradient::new([(0.5, Color::WHITE), (1.0, Color::WHITE)]);
        let m = Gradient::lerp(&a, &b, 0.5);
        assert_eq!(m.0[0].0, 0.25);
        assert_eq!(m.0[1].1, Color::linear(0.5, 0.5, 0.5, 1.0));
        let c = Gradient::new([(0.0, Color::BLACK)]);
        assert_eq!(Gradient::lerp(&a, &c, 0.5), a);
    }
}
