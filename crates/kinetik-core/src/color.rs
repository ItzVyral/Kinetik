//! Couleurs en **linéaire float** (règle `CLAUDE.md`) ; la conversion sRGB n'a lieu qu'en entrée
//! (hex des fichiers, sélecteurs de couleur) et en sortie (rendu final).

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Couleur RGBA en lumière **linéaire**, composantes non prémultipliées, flottants 32 bits.
///
/// Dans un fichier `.kinetik`, une couleur s'écrit en hex sRGB (`"#FF7300"`, `"#FF730080"`) quand
/// c'est exactement représentable, sinon en linéaire explicite `(r: …, g: …, b: …, a: …)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// Erreur d'analyse d'une couleur hexadécimale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseColorError(pub String);

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "couleur invalide « {} » (attendu #RGB, #RRGGBB ou #RRGGBBAA)",
            self.0
        )
    }
}

impl std::error::Error for ParseColorError {}

/// Fonction de transfert sRGB → linéaire (IEC 61966-2-1).
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Fonction de transfert linéaire → sRGB (IEC 61966-2-1).
pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn to_u8(c: f32) -> u8 {
    // Après clamp, la valeur est dans [0, 255] : la conversion est sans perte de sens.
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Color {
    pub const TRANSPARENT: Color = Color::linear(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Color = Color::linear(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Color = Color::linear(1.0, 1.0, 1.0, 1.0);

    /// Couleur à partir de composantes déjà linéaires.
    pub const fn linear(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Couleur à partir de composantes sRGB (0–1) ; l'alpha n'est pas converti.
    pub fn from_srgb(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self::linear(srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a)
    }

    /// Couleur à partir d'octets sRGB.
    pub fn from_srgb8(r: u8, g: u8, b: u8, a: u8) -> Self {
        let f = |v: u8| f32::from(v) / 255.0;
        Self::from_srgb(f(r), f(g), f(b), f(a))
    }

    /// Composantes sRGB (0–1, non bornées), alpha inchangé.
    pub fn to_srgb(self) -> [f32; 4] {
        [
            linear_to_srgb(self.r),
            linear_to_srgb(self.g),
            linear_to_srgb(self.b),
            self.a,
        ]
    }

    /// Octets sRGB (bornés et arrondis).
    pub fn to_srgb8(self) -> [u8; 4] {
        let [r, g, b, a] = self.to_srgb();
        [to_u8(r), to_u8(g), to_u8(b), to_u8(a)]
    }

    /// Analyse `#RGB`, `#RRGGBB` ou `#RRGGBBAA` (sRGB).
    pub fn from_hex(s: &str) -> Result<Self, ParseColorError> {
        let err = || ParseColorError(s.to_owned());
        let hex = s.strip_prefix('#').ok_or_else(err)?;
        if !hex.is_ascii() {
            return Err(err());
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| err());
        let nib = |i: usize| {
            u8::from_str_radix(&hex[i..=i], 16)
                .map(|v| v * 17)
                .map_err(|_| err())
        };
        match hex.len() {
            3 => Ok(Self::from_srgb8(nib(0)?, nib(1)?, nib(2)?, 255)),
            6 => Ok(Self::from_srgb8(byte(0)?, byte(2)?, byte(4)?, 255)),
            8 => Ok(Self::from_srgb8(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => Err(err()),
        }
    }

    /// Hex sRGB en majuscules : `#RRGGBB` si opaque, sinon `#RRGGBBAA`.
    pub fn to_hex(self) -> String {
        let [r, g, b, a] = self.to_srgb8();
        if a == 255 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
    }

    /// Vrai si la couleur s'écrit en hex sans aucune perte (relecture bit à bit identique).
    pub fn is_exact_hex(self) -> bool {
        Self::from_hex(&self.to_hex()).is_ok_and(|c| c == self)
    }

    /// Même couleur avec un autre alpha.
    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::BLACK
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename = "Color")]
struct LinearRepr {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ColorRepr {
    Hex(String),
    Linear(LinearRepr),
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.is_exact_hex() {
            s.serialize_str(&self.to_hex())
        } else {
            LinearRepr {
                r: self.r,
                g: self.g,
                b: self.b,
                a: self.a,
            }
            .serialize(s)
        }
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match ColorRepr::deserialize(d)? {
            ColorRepr::Hex(h) => Color::from_hex(&h).map_err(serde::de::Error::custom),
            ColorRepr::Linear(LinearRepr { r, g, b, a }) => Ok(Color::linear(r, g, b, a)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn transfer_reference_values() {
        // Valeurs de référence IEC 61966-2-1.
        assert!(close(srgb_to_linear(0.0), 0.0));
        assert!(close(srgb_to_linear(1.0), 1.0));
        assert!(close(srgb_to_linear(0.5), 0.214_041));
        assert!(close(linear_to_srgb(0.214_041), 0.5));
        assert!(close(srgb_to_linear(0.04), 0.04 / 12.92)); // segment linéaire
    }

    #[test]
    fn transfer_roundtrip() {
        for i in 0..=255u8 {
            let c = f32::from(i) / 255.0;
            assert!(close(linear_to_srgb(srgb_to_linear(c)), c), "{i}");
        }
    }

    #[test]
    fn hex_parsing() {
        let orange = Color::from_hex("#FF7300").unwrap();
        assert_eq!(orange.to_srgb8(), [255, 115, 0, 255]);
        assert!(close(orange.r, 1.0));
        assert!(close(orange.g, srgb_to_linear(115.0 / 255.0)));
        assert_eq!(Color::from_hex("#fff").unwrap(), Color::WHITE);
        assert_eq!(Color::from_hex("#11111380").unwrap().to_srgb8()[3], 0x80);
        for bad in ["FF7300", "#FF73", "#GG0000", "#", "#ééé"] {
            assert!(Color::from_hex(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn hex_formatting() {
        assert_eq!(Color::from_hex("#ff7300").unwrap().to_hex(), "#FF7300");
        assert_eq!(Color::from_hex("#EFEEF1").unwrap().to_hex(), "#EFEEF1");
        assert_eq!(Color::from_srgb8(1, 2, 3, 4).to_hex(), "#01020304");
    }

    #[test]
    fn exact_hex_detection() {
        assert!(Color::from_hex("#1236FF").unwrap().is_exact_hex());
        assert!(!Color::linear(0.123_456, 0.5, 0.5, 1.0).is_exact_hex());
    }
}
