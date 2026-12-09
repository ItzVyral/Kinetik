//! Évaluation de l'animation : easings, Bézier temporelles AE, ressorts, text animators, selectors.
//!
//! Pure : aucune dépendance GPU, UI ou I/O.

pub mod bezier;
pub mod easing;
pub mod eval;
pub mod spring;

pub use bezier::{CubicBezier, Handle, ae_segment_curve};
pub use easing::ease;
pub use eval::{keys_value_at, segment_progress, value_at};
