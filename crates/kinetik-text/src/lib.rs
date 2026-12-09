//! Mise en page typographique (Parley/fontique, HarfRust pour le vertical) et conversion des
//! glyphes en chemins.

pub mod fonts;
pub mod layout;

pub use fonts::{FontDb, FontError, FontInstance, bundled_font_dirs};
pub use layout::{AUTO_LEADING, LaidChar, PlacedGlyph, TextLayout, TextStyle, layout_text};
