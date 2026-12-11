//! Modèle de données pur de Kinetik : projets, compositions, calques, propriétés et keyframes.
//!
//! Cette crate n'a **aucune** dépendance GPU, UI ou I/O (cf. `CLAUDE.md`).

pub mod animatable;
pub mod color;
pub mod composition;
pub mod ease;
pub mod effect;
pub mod format;
pub mod gradient;
pub mod layer;
pub mod mask;
mod particles;
pub mod path;
pub mod path_svg;
pub mod project;
pub mod property;
pub mod shape;
pub mod text;
pub mod time;
pub mod transform;

pub use animatable::Animatable;
pub use color::Color;
pub use composition::{CompAudio, Composition, HitKind, HitTrack, Marker, MotionBlur};
pub use ease::{Ease, EasingFn, SpringParams};
pub use effect::{BlurDimensions, EchoOperator, Effect};
pub use format::{FormatError, from_ron_str, to_ron_string};
pub use glam::{DMat4, DVec2, DVec3};
pub use gradient::Gradient;
pub use layer::{
    BlendMode, CameraLayer, FrameBlend, Layer, LayerId, LayerKind, MatteMode, RotoStroke,
    SolidLayer, Switches, TrackMatte,
};
pub use mask::{Mask, MaskMode};
pub use particles::{Bursts, Emitter, ParticleLayer, ParticleShape};
pub use path::{Path, Vertex};
pub use path_svg::ParsePathError;
pub use project::{Asset, Project};
pub use property::{Keyframe, Property};
pub use shape::{
    FillRule, GradientKind, LineCap, LineJoin, MergeMode, PolystarKind, RepeaterComposite,
    ShapeGroup, ShapeItem, ShapeLayer, TrimMode,
};
pub use text::{
    Animator, BasedOn, PresetTiming, RangeSelector, Selector, SelectorMode, SelectorShape,
    SelectorUnits, StaggerCurve, StaggerOrder, TextAlign, TextAnimator, TextGradient, TextLayer,
    TextPreset, TextStroke, WipeDirection,
};
pub use time::{FrameRate, MAX_TEMPO_CHANGES, Tempo, TempoChange, TempoChanges, resolve_time};
pub use transform::Transform;

/// Version du format de projet `.kinetik` produit par cette version du moteur.
pub const PROJECT_FORMAT_VERSION: u32 = 1;

// Le format commence à la version 1 (0 est réservé à « inconnu »).
const _: () = assert!(PROJECT_FORMAT_VERSION >= 1);

/// Nom de la crate (sert de test de fumée pour le workspace).
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(super::CRATE_NAME, "kinetik-core");
    }
}
