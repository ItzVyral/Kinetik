//! Shape layers : générateurs (rect, ellipse, polystar, chemin) et modificateurs (Trim Paths…).

pub mod evaluate;
pub mod generators;
pub mod geometry;
pub mod modifiers;
pub mod trim;

pub use evaluate::{Brush, DrawOp, PaintStyle, evaluate_shape};
pub use geometry::{affine_from_mat4, reversed, to_bez_path};
pub use trim::{TrimRange, path_length, trim_path, trim_paths, trim_range};
