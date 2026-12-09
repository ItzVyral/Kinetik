//! Shape layers : générateurs (rect, ellipse, polystar, chemin) et modificateurs (Trim Paths…).

pub mod generators;
pub mod geometry;

pub use geometry::{affine_from_mat4, reversed, to_bez_path};
