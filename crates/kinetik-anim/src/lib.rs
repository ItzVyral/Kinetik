//! Évaluation de l'animation : easings, Bézier temporelles AE, ressorts, text animators, selectors.
//!
//! Pure : aucune dépendance GPU, UI ou I/O.

pub mod bezier;
pub mod easing;
pub mod eval;
pub mod presets;
pub mod selector;
pub mod spring;
pub mod text;
pub mod transform;

pub use bezier::{CubicBezier, Handle, ae_segment_curve};
pub use easing::{ease, out_back};
pub use eval::{content_time, keys_value_at, segment_progress, value_at};
pub use selector::{Rng, ease_high_low, range_influence, selectors_influence, shape_value};
pub use text::{
    Block, CharInfo, CharState, Cursor, Reveal, TextEffects, TextFrame, apply_animator,
    evaluate_text, offset_char,
};
pub use transform::{
    CameraView, EvaluatedTransform, TransformHook, active_camera, evaluate_transform, layer_matrix,
    layer_transform, world_matrices, world_matrices_with,
};
