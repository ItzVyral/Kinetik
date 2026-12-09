//! Presets de texte de Kinetik (`02-texte-et-animators.md` §6) : formules exactes de la vidéo
//! de référence (`reference/night-dancer-motion.js`), paramétrables en temps musicaux.

use crate::text::{CharInfo, TextFrame};
use kinetik_core::{Tempo, TextLayer, TextPreset};

/// Applique un preset au temps local `t` du calque.
pub fn apply_preset(
    frame: &mut TextFrame,
    preset: &TextPreset,
    layer: &TextLayer,
    chars: &[CharInfo],
    t: f64,
    tempo: Option<&Tempo>,
) {
    let _ = (frame, preset, layer, chars, t, tempo);
}
