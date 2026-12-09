//! État animé des caractères d'un calque texte : ce que produisent les text animators et les
//! presets, et ce que consomme le rendu (`02-texte-et-animators.md` §2).

use glam::{DMat3, DVec2};
use kinetik_core::{Color, Tempo, TextLayer, WipeDirection};

/// Description d'un caractère utile aux sélecteurs (sans dépendance à la mise en page).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CharInfo {
    pub is_space: bool,
    pub word: usize,
    pub line: usize,
}

/// État d'un caractère à l'instant t.
#[derive(Debug, Clone, PartialEq)]
pub struct CharState {
    /// Décalage du point de pivot (Anchor Point d'un animator), px.
    pub anchor: DVec2,
    /// Décalage de position, px.
    pub offset: DVec2,
    /// Facteur d'échelle (1 = 100 %).
    pub scale: DVec2,
    /// Rotation en degrés (sens horaire, axe y vers le bas).
    pub rotation: f64,
    /// Inclinaison en degrés, convention `skewX` CSS : positif = le bas part vers la droite.
    pub skew: f64,
    /// Axe de l'inclinaison en degrés.
    pub skew_axis: f64,
    /// Opacité 0–1.
    pub opacity: f64,
    /// Flou en px.
    pub blur: f64,
    /// Couleur de remplissage imposée (`None` = style du calque).
    pub fill: Option<Color>,
    /// Couleur de contour imposée.
    pub stroke: Option<Color>,
    /// Ajout à l'épaisseur du contour, px.
    pub stroke_width: f64,
    /// Interlettrage ajouté après ce caractère, millièmes de cadratin.
    pub tracking: f64,
    /// Décalage du code du caractère (Character Offset).
    pub char_offset: i32,
    /// Texte affiché à la place du caractère (Glitch, Decode).
    pub replace: Option<String>,
}

impl Default for CharState {
    fn default() -> Self {
        Self {
            anchor: DVec2::ZERO,
            offset: DVec2::ZERO,
            scale: DVec2::ONE,
            rotation: 0.0,
            skew: 0.0,
            skew_axis: 0.0,
            opacity: 1.0,
            blur: 0.0,
            fill: None,
            stroke: None,
            stroke_width: 0.0,
            tracking: 0.0,
            char_offset: 0,
            replace: None,
        }
    }
}

impl CharState {
    /// Le caractère est-il invisible (opacité ou échelle nulle) ?
    pub fn is_hidden(&self) -> bool {
        self.opacity <= 1e-4 || self.scale.x == 0.0 || self.scale.y == 0.0
    }

    /// Matrice 2D (espace du calque) du caractère autour de son pivot `origin` :
    /// `T(origin + offset) · R(rotation) · Skew · S(scale) · T(−origin − anchor)`, même ordre
    /// que le `transform` CSS de la référence (`translate rotate skewX scale`) et que la matrice
    /// d'un caractère dans AE.
    pub fn matrix(&self, origin: DVec2) -> DMat3 {
        let skew = if self.skew == 0.0 {
            DMat3::IDENTITY
        } else {
            let axis = DMat3::from_angle(self.skew_axis.to_radians());
            let mut k = DMat3::IDENTITY;
            k.y_axis.x = self.skew.to_radians().tan();
            axis * k * axis.inverse()
        };
        DMat3::from_translation(origin + self.offset)
            * DMat3::from_angle(self.rotation.to_radians())
            * skew
            * DMat3::from_scale(self.scale)
            * DMat3::from_translation(-origin - self.anchor)
    }
}

/// Révélation progressive (balayage) d'une partie du rendu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reveal {
    pub direction: WipeDirection,
    /// Part révélée, 0–1.
    pub amount: f64,
}

/// Bloc plein dessiné par-dessus le texte (Block reveal), en fractions de la boîte du texte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub color: Color,
    pub direction: WipeDirection,
    /// Début et fin du bloc le long de la direction, fractions 0–1 de la boîte.
    pub from: f64,
    pub to: f64,
    /// Marge autour de la boîte en cadratins.
    pub margin: f64,
}

/// Curseur de machine à écrire.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cursor {
    /// Le curseur suit ce caractère (`None` : avant le premier).
    pub after: Option<usize>,
    pub color: Color,
}

/// Effets au niveau du calque texte entier.
#[derive(Debug, Clone, PartialEq)]
pub struct TextEffects {
    /// Échelle autour du centre de la boîte du texte (Kinetic hit).
    pub scale: f64,
    /// Révélation du remplissage seul (Fill wipe).
    pub fill_reveal: Option<Reveal>,
    /// Révélation du texte entier (Block reveal).
    pub reveal: Option<Reveal>,
    pub block: Option<Block>,
    pub cursor: Option<Cursor>,
}

impl Default for TextEffects {
    fn default() -> Self {
        Self {
            scale: 1.0,
            fill_reveal: None,
            reveal: None,
            block: None,
            cursor: None,
        }
    }
}

/// État animé d'un calque texte : un état par caractère + effets globaux.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextFrame {
    pub chars: Vec<CharState>,
    pub effects: TextEffects,
}

impl TextFrame {
    /// Texte au repos (aucun animator).
    pub fn rest(n: usize) -> Self {
        Self {
            chars: vec![CharState::default(); n],
            effects: TextEffects::default(),
        }
    }
}

/// Character Offset d'AE avec « Preserve Case & Digits » (défaut) : les minuscules, majuscules
/// et chiffres tournent dans leur plage (z + 1 = a, 9 + 1 = 0) ; les autres caractères avancent
/// dans Unicode (kana → kana voisins…), sans jamais produire de code invalide.
pub fn offset_char(c: char, offset: i32) -> char {
    fn wrap(c: char, first: char, len: i64, offset: i32) -> char {
        let i = (i64::from(u32::from(c) - u32::from(first)) + i64::from(offset)).rem_euclid(len);
        char::from_u32(u32::from(first) + i as u32).unwrap_or(c)
    }
    match c {
        'a'..='z' => wrap(c, 'a', 26, offset),
        'A'..='Z' => wrap(c, 'A', 26, offset),
        '0'..='9' => wrap(c, '0', 10, offset),
        _ if c.is_whitespace() || c.is_control() => c,
        _ => {
            let code = i64::from(u32::from(c)) + i64::from(offset);
            u32::try_from(code)
                .ok()
                .and_then(char::from_u32)
                .filter(|r| !r.is_control())
                .unwrap_or(c)
        }
    }
}

/// État animé d'un calque texte à son temps local `t` : animators puis presets, dans l'ordre.
/// `base_fill`/`base_stroke` : couleurs du calque, point de départ des animators de couleur.
pub fn evaluate_text(
    layer: &TextLayer,
    chars: &[CharInfo],
    t: f64,
    tempo: Option<&Tempo>,
    base_fill: Option<Color>,
    base_stroke: Option<Color>,
) -> TextFrame {
    let _ = (layer, t, tempo, base_fill, base_stroke);
    TextFrame::rest(chars.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: DMat3, p: DVec2) -> DVec2 {
        m.transform_point2(p)
    }

    #[test]
    fn character_offset_preserves_case_and_digits() {
        assert_eq!(offset_char('a', 1), 'b');
        assert_eq!(offset_char('z', 1), 'a');
        assert_eq!(offset_char('A', -1), 'Z');
        assert_eq!(offset_char('9', 3), '2');
        assert_eq!(offset_char('Q', 26 * 4 + 2), 'S');
        assert_eq!(offset_char('あ', 2), 'い');
        assert_eq!(offset_char(' ', 5), ' ');
        // Jamais de point de code invalide (substituts UTF-16).
        assert_eq!(offset_char('\u{D7FF}', 1), '\u{D7FF}');
    }

    #[test]
    fn identity_state() {
        let s = CharState::default();
        assert!(!s.is_hidden());
        let m = s.matrix(DVec2::new(10.0, 20.0));
        assert!((apply(m, DVec2::new(3.0, 4.0)) - DVec2::new(3.0, 4.0)).length() < 1e-12);
        assert!(
            TextFrame::rest(3)
                .chars
                .iter()
                .all(|c| *c == CharState::default())
        );
    }

    #[test]
    fn transform_around_origin() {
        let o = DVec2::new(50.0, 70.0);
        // Rotation de 90° (horaire, y vers le bas) autour du pivot.
        let r = CharState {
            rotation: 90.0,
            ..Default::default()
        };
        assert!((apply(r.matrix(o), o) - o).length() < 1e-9);
        assert!((apply(r.matrix(o), o + DVec2::X) - (o + DVec2::Y)).length() < 1e-9);
        // Échelle 2 autour du pivot, puis décalage.
        let s = CharState {
            scale: DVec2::splat(2.0),
            offset: DVec2::new(5.0, -3.0),
            ..Default::default()
        };
        assert!(
            (apply(s.matrix(o), o + DVec2::new(1.0, 1.0)) - (o + DVec2::new(7.0, -1.0))).length()
                < 1e-9
        );
        // skewX(−8°) (Rise) : un point au-dessus du pivot part vers la droite.
        let k = CharState {
            skew: -8.0,
            ..Default::default()
        };
        let p = apply(k.matrix(o), o + DVec2::new(0.0, -100.0));
        assert!(
            (p.x - (o.x + 100.0 * 8f64.to_radians().tan())).abs() < 1e-9
                && (p.y - (o.y - 100.0)).abs() < 1e-9
        );
        assert!(
            CharState {
                opacity: 0.0,
                ..Default::default()
            }
            .is_hidden()
        );
        assert!(
            CharState {
                scale: DVec2::new(0.0, 1.0),
                ..Default::default()
            }
            .is_hidden()
        );
    }
}
