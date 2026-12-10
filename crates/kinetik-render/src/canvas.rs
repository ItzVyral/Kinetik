//! Surface de dessin : la scène Vello (repères affines) ou une projection 3D d'un calque (voir
//! [`crate::project`]). Le rendu des calques (formes, texte, masques, précomps) ne voit que
//! cette interface : un calque 3D se dessine comme un calque 2D, dans son plan.

use vello::Scene;
use vello::kurbo::{Affine, BezPath, Shape, Stroke};
use vello::peniko::{BlendMode, BrushRef, Fill, ImageData};

/// Tolérance d'aplatissement des formes primitives (rectangles, ellipses) en chemins.
const SHAPE_TOLERANCE: f64 = 0.01;

/// Opérations de dessin utilisées par le rendu (sous-ensemble de [`Scene`]).
pub(crate) trait Canvas {
    fn fill_path(
        &mut self,
        rule: Fill,
        transform: Affine,
        brush: BrushRef<'_>,
        brush_transform: Option<Affine>,
        path: &BezPath,
    );
    fn stroke_path(
        &mut self,
        style: &Stroke,
        transform: Affine,
        brush: BrushRef<'_>,
        brush_transform: Option<Affine>,
        path: &BezPath,
    );
    fn push_layer_path(&mut self, blend: BlendMode, alpha: f32, transform: Affine, clip: &BezPath);
    fn push_clip_path(&mut self, transform: Affine, clip: &BezPath);
    fn pop_layer(&mut self);
    fn draw_image(&mut self, image: &ImageData, transform: Affine);
    /// Vrai si les repères donnés ne sont pas ceux de la sortie (calque 3D projeté).
    fn is_projective(&self) -> bool {
        false
    }
}

/// Raccourcis à la manière de [`Scene`] (formes quelconques, pinceaux convertibles).
impl dyn Canvas + '_ {
    pub fn fill<'b>(
        &mut self,
        rule: Fill,
        transform: Affine,
        brush: impl Into<BrushRef<'b>>,
        brush_transform: Option<Affine>,
        shape: &impl Shape,
    ) {
        let path = shape.to_path(SHAPE_TOLERANCE);
        self.fill_path(rule, transform, brush.into(), brush_transform, &path);
    }

    pub fn stroke<'b>(
        &mut self,
        style: &Stroke,
        transform: Affine,
        brush: impl Into<BrushRef<'b>>,
        brush_transform: Option<Affine>,
        shape: &impl Shape,
    ) {
        let path = shape.to_path(SHAPE_TOLERANCE);
        self.stroke_path(style, transform, brush.into(), brush_transform, &path);
    }

    pub fn push_layer(
        &mut self,
        blend: impl Into<BlendMode>,
        alpha: f32,
        transform: Affine,
        clip: &impl Shape,
    ) {
        let path = clip.to_path(SHAPE_TOLERANCE);
        self.push_layer_path(blend.into(), alpha, transform, &path);
    }

    pub fn push_clip_layer(&mut self, transform: Affine, clip: &impl Shape) {
        let path = clip.to_path(SHAPE_TOLERANCE);
        self.push_clip_path(transform, &path);
    }
}

impl Canvas for Scene {
    fn fill_path(
        &mut self,
        rule: Fill,
        transform: Affine,
        brush: BrushRef<'_>,
        brush_transform: Option<Affine>,
        path: &BezPath,
    ) {
        self.fill(rule, transform, brush, brush_transform, path);
    }

    fn stroke_path(
        &mut self,
        style: &Stroke,
        transform: Affine,
        brush: BrushRef<'_>,
        brush_transform: Option<Affine>,
        path: &BezPath,
    ) {
        self.stroke(style, transform, brush, brush_transform, path);
    }

    fn push_layer_path(&mut self, blend: BlendMode, alpha: f32, transform: Affine, clip: &BezPath) {
        self.push_layer(Fill::NonZero, blend, alpha, transform, clip);
    }

    fn push_clip_path(&mut self, transform: Affine, clip: &BezPath) {
        self.push_clip_layer(Fill::NonZero, transform, clip);
    }

    fn pop_layer(&mut self) {
        Scene::pop_layer(self);
    }

    fn draw_image(&mut self, image: &ImageData, transform: Affine) {
        Scene::draw_image(self, image, transform);
    }
}
