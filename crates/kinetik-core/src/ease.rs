//! Description (données pures) des courbes de temps d'un segment de keyframes.
//! Les formules elles-mêmes sont dans `kinetik-anim` (`docs/after-effects/03-graph-editor-easing.md`).

use serde::{Deserialize, Serialize};

/// Easings analytiques nommés (liste exacte de `03-graph-editor-easing.md` §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EasingFn {
    Linear,
    InCubic,
    OutCubic,
    InOutCubic,
    OutQuart,
    InOutQuart,
    OutQuint,
    InOutQuint,
    InExpo,
    OutExpo,
    InOutExpo,
    OutBack,
    OutBackStrong,
    OutElastic,
    Snap,
}

impl EasingFn {
    /// Tous les easings nommés, dans l'ordre de la doc.
    pub const ALL: [EasingFn; 15] = [
        EasingFn::Linear,
        EasingFn::InCubic,
        EasingFn::OutCubic,
        EasingFn::InOutCubic,
        EasingFn::OutQuart,
        EasingFn::InOutQuart,
        EasingFn::OutQuint,
        EasingFn::InOutQuint,
        EasingFn::InExpo,
        EasingFn::OutExpo,
        EasingFn::InOutExpo,
        EasingFn::OutBack,
        EasingFn::OutBackStrong,
        EasingFn::OutElastic,
        EasingFn::Snap,
    ];
}

/// Paramètres d'un ressort physique (oscillateur amorti `m·x'' + c·x' + k·x = 0`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringParams {
    /// Raideur `k` (N/m).
    pub stiffness: f64,
    /// Amortissement `c` (N·s/m).
    pub damping: f64,
    /// Masse `m` (kg).
    pub mass: f64,
    /// Vitesse initiale, en progression normalisée par seconde.
    #[serde(default)]
    pub velocity: f64,
}

impl Default for SpringParams {
    /// Ressort légèrement rebondissant (ζ ≈ 0,61).
    fn default() -> Self {
        Self {
            stiffness: 170.0,
            damping: 16.0,
            mass: 1.0,
            velocity: 0.0,
        }
    }
}

/// Courbe de temps d'un côté de keyframe.
///
/// Le segment `K0 → K1` est gouverné par `K0.ease_out` et `K1.ease_in` :
/// - `Hold` en sortie de `K0` gèle la valeur jusqu'à `K1` ;
/// - une courbe « globale » (`Named`, `CubicBezier`, `Spring`) en sortie de `K0` s'applique à tout
///   le segment ; à défaut, celle de l'entrée de `K1` ;
/// - sinon les deux poignées (`Linear`/`Bezier`) forment la Bézier temporelle AE.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Ease {
    /// Poignée linéaire (vitesse moyenne du segment) — défaut d'AE.
    #[default]
    Linear,
    /// Interpolation « Hold » : marche d'escalier.
    Hold,
    /// Poignée AE : `influence` en % (0,1–100) de la durée du segment, `speed` en unités/s.
    Bezier { influence: f64, speed: f64 },
    /// Easing analytique nommé, appliqué à tout le segment.
    Named(EasingFn),
    /// Bézier normalisée façon CSS `cubic-bezier(x1, y1, x2, y2)`, appliquée à tout le segment.
    CubicBezier(f64, f64, f64, f64),
    /// Ressort physique, appliqué à tout le segment.
    Spring(SpringParams),
}

impl Ease {
    /// Influence de l'Easy Ease d'AE (F9) : 33,33 %.
    pub const EASY_EASE_INFLUENCE: f64 = 100.0 / 3.0;

    /// Easy Ease d'AE (F9) : vitesse 0, influence 33,33 %.
    pub const fn easy_ease() -> Self {
        Ease::Bezier {
            influence: Self::EASY_EASE_INFLUENCE,
            speed: 0.0,
        }
    }

    /// Easy Ease « pro » : vitesse 0, influence 80 % (le look « smooth »).
    pub const fn easy_ease_pro() -> Self {
        Ease::Bezier {
            influence: 80.0,
            speed: 0.0,
        }
    }

    /// Vrai pour les courbes qui décrivent tout le segment à elles seules.
    pub const fn is_whole_segment(&self) -> bool {
        matches!(
            self,
            Ease::Named(_) | Ease::CubicBezier(..) | Ease::Spring(_)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_easings_are_distinct() {
        let set: std::collections::HashSet<_> = EasingFn::ALL.iter().collect();
        assert_eq!(set.len(), EasingFn::ALL.len());
    }

    #[test]
    fn ease_helpers() {
        assert_eq!(Ease::default(), Ease::Linear);
        assert!(matches!(Ease::easy_ease(), Ease::Bezier { speed, .. } if speed == 0.0));
        assert!(Ease::Named(EasingFn::OutExpo).is_whole_segment());
        assert!(!Ease::easy_ease_pro().is_whole_segment());
        assert!(!Ease::Hold.is_whole_segment());
    }
}
