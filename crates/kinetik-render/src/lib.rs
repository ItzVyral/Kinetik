//! Rendu : construction de la scène Vello, 2,5D, effets, motion blur.
//!
//! Le rendu est une fonction pure `render(project, comp, t) -> Image`.

pub mod gpu;
pub mod image;

pub use gpu::{GpuError, GpuRenderer};
pub use image::{Image, max_abs_diff, ssim};
