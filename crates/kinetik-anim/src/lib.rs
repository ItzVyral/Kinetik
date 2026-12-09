//! Évaluation de l'animation : easings, Bézier temporelles AE, ressorts, text animators, selectors.
//!
//! Pure : aucune dépendance GPU, UI ou I/O.

pub mod bezier;
pub mod easing;
pub mod eval;
pub mod spring;
pub mod text;
pub mod transform;

pub use bezier::{CubicBezier, Handle, ae_segment_curve};
pub use easing::ease;
pub use eval::{keys_value_at, segment_progress, value_at};
pub use text::{
    Block, CharInfo, CharState, Cursor, Reveal, TextEffects, TextFrame, evaluate_text, offset_char,
};
pub use transform::{EvaluatedTransform, evaluate_transform, layer_matrix, world_matrices};
