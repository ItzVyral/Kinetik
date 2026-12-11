//! Accès générique aux propriétés animables d'un calque, pour la timeline, le panneau
//! Propriétés et le graph editor : identifiants stables, arbre d'affichage, chrono, keyframes.
//!
//! Les temps manipulés ici sont des temps **locaux** du calque (ceux des keyframes) ; la
//! conversion depuis le temps de comp est faite par l'appelant (`Layer::local_time`).

use glam::DVec2;
use kinetik_anim::value_at;
use kinetik_core::{
    Animatable, Color, Ease, Effect, Keyframe, Layer, LayerKind, Property, ShapeGroup, ShapeItem,
    Tempo, Transform,
};

/// Propriété d'un transform (calque ou groupe de formes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TransformField {
    Anchor,
    Position,
    Scale,
    Rotation,
    Opacity,
}

impl TransformField {
    pub const ALL: [TransformField; 5] = [
        TransformField::Anchor,
        TransformField::Position,
        TransformField::Scale,
        TransformField::Rotation,
        TransformField::Opacity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TransformField::Anchor => "Point d'ancrage",
            TransformField::Position => "Position",
            TransformField::Scale => "Échelle",
            TransformField::Rotation => "Rotation",
            TransformField::Opacity => "Opacité",
        }
    }
}

/// Champ animable d'un élément de forme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShapeField {
    Size,
    Position,
    Roundness,
    Points,
    Rotation,
    OuterRadius,
    InnerRadius,
    Color,
    Opacity,
    Width,
    Start,
    End,
    Offset,
    Copies,
    Anchor,
    Scale,
    StartOpacity,
    EndOpacity,
    Amount,
    Radius,
    Ridges,
    Angle,
    Center,
    Detail,
    Speed,
    Correlation,
    /// Transform d'un groupe.
    Transform(TransformField),
}

impl ShapeField {
    pub fn label(self) -> &'static str {
        match self {
            ShapeField::Size => "Taille",
            ShapeField::Position => "Position",
            ShapeField::Roundness => "Arrondi",
            ShapeField::Points => "Branches",
            ShapeField::Rotation => "Rotation",
            ShapeField::OuterRadius => "Rayon extérieur",
            ShapeField::InnerRadius => "Rayon intérieur",
            ShapeField::Color => "Couleur",
            ShapeField::Opacity => "Opacité",
            ShapeField::Width => "Épaisseur",
            ShapeField::Start => "Début",
            ShapeField::End => "Fin",
            ShapeField::Offset => "Décalage",
            ShapeField::Copies => "Copies",
            ShapeField::Anchor => "Point d'ancrage",
            ShapeField::Scale => "Échelle",
            ShapeField::StartOpacity => "Opacité de départ",
            ShapeField::EndOpacity => "Opacité de fin",
            ShapeField::Amount => "Quantité",
            ShapeField::Radius => "Rayon",
            ShapeField::Ridges => "Dents par segment",
            ShapeField::Angle => "Angle",
            ShapeField::Center => "Centre",
            ShapeField::Detail => "Détail",
            ShapeField::Speed => "Ondulations par seconde",
            ShapeField::Correlation => "Corrélation",
            ShapeField::Transform(f) => f.label(),
        }
    }
}

/// Paramètre animable d'un effet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EffectField {
    Blurriness,
    Direction,
    Length,
    Threshold,
    Radius,
    Intensity,
    Color,
    Opacity,
    Distance,
    Softness,
    Black,
    White,
    Amount,
    Start,
    StartColor,
    End,
    EndColor,
    Blend,
    Size,
    Offset,
    Complexity,
    Evolution,
    Time,
    Count,
    StartIntensity,
    Decay,
    Completion,
    Angle,
    Feather,
    StartAngle,
    Center,
    Value,
    InputBlack,
    InputWhite,
    Gamma,
    OutputBlack,
    OutputWhite,
    Exposure,
    Hue,
    Saturation,
    Lightness,
    Brightness,
    Contrast,
    Tint,
}

impl EffectField {
    pub fn label(self) -> &'static str {
        use EffectField as F;
        match self {
            F::Blurriness => "Flou",
            F::Direction => "Direction",
            F::Length => "Longueur",
            F::Threshold => "Seuil",
            F::Radius => "Rayon",
            F::Intensity => "Intensité",
            F::Color => "Couleur",
            F::Opacity => "Opacité",
            F::Distance => "Distance",
            F::Softness => "Adoucissement",
            F::Black => "Noir vers",
            F::White => "Blanc vers",
            F::Amount => "Quantité",
            F::Start => "Début",
            F::StartColor => "Couleur de début",
            F::End => "Fin",
            F::EndColor => "Couleur de fin",
            F::Blend => "Mélange avec l'original",
            F::Size => "Taille",
            F::Offset => "Décalage",
            F::Complexity => "Complexité",
            F::Evolution => "Évolution",
            F::Time => "Délai",
            F::Count => "Nombre d'échos",
            F::StartIntensity => "Intensité de départ",
            F::Decay => "Atténuation",
            F::Completion => "Achèvement",
            F::Angle => "Angle",
            F::Feather => "Contour progressif",
            F::StartAngle => "Angle de départ",
            F::Center => "Centre",
            F::Value => "Valeur",
            F::InputBlack => "Noir en entrée",
            F::InputWhite => "Blanc en entrée",
            F::Gamma => "Gamma",
            F::OutputBlack => "Noir en sortie",
            F::OutputWhite => "Blanc en sortie",
            F::Exposure => "Exposition",
            F::Hue => "Teinte",
            F::Saturation => "Saturation",
            F::Lightness => "Luminosité",
            F::Brightness => "Luminosité",
            F::Contrast => "Contraste",
            F::Tint => "Teinte (%)",
        }
    }
}

/// Nom d'un effet (menus, timeline).
pub fn effect_label(e: &Effect) -> String {
    match e {
        Effect::GaussianBlur { .. } => "Flou gaussien".into(),
        Effect::Turbulence { .. } => "Turbulence (bruit)".into(),
        Effect::DirectionalBlur { .. } => "Flou directionnel".into(),
        Effect::Glow { .. } => "Lueur".into(),
        Effect::DropShadow { .. } => "Ombre portée".into(),
        Effect::Fill { .. } => "Remplir".into(),
        Effect::Tint { .. } => "Teinte".into(),
        Effect::GradientRamp { .. } => "Dégradé".into(),
        Effect::TurbulentDisplace { .. } => "Déplacement turbulent".into(),
        Effect::Echo { .. } => "Écho".into(),
        Effect::LinearWipe { .. } => "Balayage linéaire".into(),
        Effect::RadialWipe { .. } => "Balayage radial".into(),
        Effect::DeepGlow { .. } => "Deep Glow".into(),
        Effect::ChromaticAberration { .. } => "Aberration chromatique".into(),
        Effect::Levels { .. } => "Niveaux".into(),
        Effect::Curves { .. } => "Courbes".into(),
        Effect::Exposure { .. } => "Exposition".into(),
        Effect::HueSaturation { .. } => "Teinte/Saturation".into(),
        Effect::BrightnessContrast { .. } => "Luminosité et contraste".into(),
        Effect::SliderControl { name, .. } => format!("Glissière « {name} »"),
        Effect::PointControl { name, .. } => format!("Point « {name} »"),
        Effect::CheckboxControl { name, .. } => format!("Case « {name} »"),
    }
}

/// Paramètres animables d'un effet, dans l'ordre d'AE.
pub fn effect_fields(e: &Effect) -> &'static [EffectField] {
    use EffectField as F;
    match e {
        Effect::GaussianBlur { .. } => &[F::Blurriness],
        Effect::Turbulence { .. } => &[F::Offset],
        Effect::DirectionalBlur { .. } => &[F::Direction, F::Length],
        Effect::Glow { .. } => &[F::Threshold, F::Radius, F::Intensity],
        Effect::DropShadow { .. } => {
            &[F::Color, F::Opacity, F::Direction, F::Distance, F::Softness]
        }
        Effect::Fill { .. } => &[F::Color, F::Opacity],
        Effect::Tint { .. } => &[F::Black, F::White, F::Amount],
        Effect::GradientRamp { .. } => &[F::Start, F::StartColor, F::End, F::EndColor, F::Blend],
        Effect::TurbulentDisplace { .. } => {
            &[F::Amount, F::Size, F::Offset, F::Complexity, F::Evolution]
        }
        Effect::Echo { .. } => &[F::Time, F::Count, F::StartIntensity, F::Decay],
        Effect::LinearWipe { .. } => &[F::Completion, F::Angle, F::Feather],
        Effect::RadialWipe { .. } => &[F::Completion, F::StartAngle, F::Center, F::Feather],
        Effect::Levels { .. } => &[
            F::InputBlack,
            F::InputWhite,
            F::Gamma,
            F::OutputBlack,
            F::OutputWhite,
        ],
        Effect::Exposure { .. } => &[F::Exposure, F::Offset, F::Gamma],
        Effect::DeepGlow { .. } => &[F::Radius, F::Exposure, F::Threshold, F::Color, F::Tint],
        Effect::ChromaticAberration { .. } => &[F::Amount, F::Angle],
        Effect::HueSaturation { .. } => &[F::Hue, F::Saturation, F::Lightness],
        Effect::BrightnessContrast { .. } => &[F::Brightness, F::Contrast],
        Effect::SliderControl { .. } | Effect::PointControl { .. } => &[F::Value],
        Effect::CheckboxControl { .. } | Effect::Curves { .. } => &[],
    }
}

macro_rules! effect_field_impl {
    ($e:expr, $f:expr, $($r:tt)*) => {{
        use EffectField as F;
        Some(match ($e, $f) {
            (Effect::GaussianBlur { blurriness, .. }, F::Blurriness) => blurriness $($r)*,
            (Effect::Turbulence { offset, .. }, F::Offset) => offset $($r)*,
            (Effect::DirectionalBlur { direction, .. }, F::Direction) => direction $($r)*,
            (Effect::DirectionalBlur { length, .. }, F::Length) => length $($r)*,
            (Effect::Glow { threshold, .. }, F::Threshold) => threshold $($r)*,
            (Effect::Glow { radius, .. }, F::Radius) => radius $($r)*,
            (Effect::Glow { intensity, .. }, F::Intensity) => intensity $($r)*,
            (Effect::DropShadow { color, .. } | Effect::Fill { color, .. }, F::Color) => {
                color $($r)*
            }
            (Effect::DropShadow { opacity, .. } | Effect::Fill { opacity, .. }, F::Opacity) => {
                opacity $($r)*
            }
            (Effect::DropShadow { direction, .. }, F::Direction) => direction $($r)*,
            (Effect::DropShadow { distance, .. }, F::Distance) => distance $($r)*,
            (Effect::DropShadow { softness, .. }, F::Softness) => softness $($r)*,
            (Effect::Tint { black, .. }, F::Black) => black $($r)*,
            (Effect::Tint { white, .. }, F::White) => white $($r)*,
            (Effect::Tint { amount, .. } | Effect::TurbulentDisplace { amount, .. }, F::Amount) => {
                amount $($r)*
            }
            (Effect::GradientRamp { start, .. }, F::Start) => start $($r)*,
            (Effect::GradientRamp { start_color, .. }, F::StartColor) => start_color $($r)*,
            (Effect::GradientRamp { end, .. }, F::End) => end $($r)*,
            (Effect::GradientRamp { end_color, .. }, F::EndColor) => end_color $($r)*,
            (Effect::GradientRamp { blend, .. }, F::Blend) => blend $($r)*,
            (Effect::TurbulentDisplace { size, .. }, F::Size) => size $($r)*,
            (Effect::TurbulentDisplace { offset, .. }, F::Offset) => offset $($r)*,
            (Effect::TurbulentDisplace { complexity, .. }, F::Complexity) => complexity $($r)*,
            (Effect::TurbulentDisplace { evolution, .. }, F::Evolution) => evolution $($r)*,
            (Effect::Echo { time, .. }, F::Time) => time $($r)*,
            (Effect::Echo { count, .. }, F::Count) => count $($r)*,
            (Effect::Echo { start_intensity, .. }, F::StartIntensity) => start_intensity $($r)*,
            (Effect::Echo { decay, .. }, F::Decay) => decay $($r)*,
            (
                Effect::LinearWipe { completion, .. } | Effect::RadialWipe { completion, .. },
                F::Completion,
            ) => completion $($r)*,
            (Effect::LinearWipe { angle, .. }, F::Angle) => angle $($r)*,
            (
                Effect::LinearWipe { feather, .. } | Effect::RadialWipe { feather, .. },
                F::Feather,
            ) => feather $($r)*,
            (Effect::RadialWipe { start_angle, .. }, F::StartAngle) => start_angle $($r)*,
            (Effect::RadialWipe { center, .. }, F::Center) => center $($r)*,
            (Effect::SliderControl { value, .. }, F::Value) => value $($r)*,
            (Effect::PointControl { value, .. }, F::Value) => value $($r)*,
            (Effect::DeepGlow { radius, .. }, F::Radius) => radius $($r)*,
            (Effect::DeepGlow { exposure, .. }, F::Exposure) => exposure $($r)*,
            (Effect::DeepGlow { threshold, .. }, F::Threshold) => threshold $($r)*,
            (Effect::DeepGlow { color, .. }, F::Color) => color $($r)*,
            (Effect::DeepGlow { tint, .. }, F::Tint) => tint $($r)*,
            (Effect::ChromaticAberration { amount, .. }, F::Amount) => amount $($r)*,
            (Effect::ChromaticAberration { angle, .. }, F::Angle) => angle $($r)*,
            (Effect::Levels { input_black, .. }, F::InputBlack) => input_black $($r)*,
            (Effect::Levels { input_white, .. }, F::InputWhite) => input_white $($r)*,
            (Effect::Levels { gamma, .. } | Effect::Exposure { gamma, .. }, F::Gamma) => {
                gamma $($r)*
            }
            (Effect::Levels { output_black, .. }, F::OutputBlack) => output_black $($r)*,
            (Effect::Levels { output_white, .. }, F::OutputWhite) => output_white $($r)*,
            (Effect::Exposure { exposure, .. }, F::Exposure) => exposure $($r)*,
            (Effect::Exposure { offset, .. }, F::Offset) => offset $($r)*,
            (Effect::HueSaturation { hue, .. }, F::Hue) => hue $($r)*,
            (Effect::HueSaturation { saturation, .. }, F::Saturation) => saturation $($r)*,
            (Effect::HueSaturation { lightness, .. }, F::Lightness) => lightness $($r)*,
            (Effect::BrightnessContrast { brightness, .. }, F::Brightness) => brightness $($r)*,
            (Effect::BrightnessContrast { contrast, .. }, F::Contrast) => contrast $($r)*,
            _ => return None,
        })
    }};
}

fn effect_field(e: &Effect, f: EffectField) -> Option<&dyn Animated> {
    effect_field_impl!(e, f, as &dyn Animated)
}

fn effect_field_mut(e: &mut Effect, f: EffectField) -> Option<&mut dyn Animated> {
    effect_field_impl!(e, f, as &mut dyn Animated)
}

/// Identifiant stable d'une propriété animable d'un calque.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PropId {
    Transform(TransformField),
    TextSize,
    TextTracking,
    TextFill,
    /// `path` : indice du groupe dans le calque, puis indices des éléments (groupes imbriqués).
    Shape {
        path: Vec<usize>,
        field: ShapeField,
    },
    /// Paramètre de l'effet `index` de la pile du calque.
    Effect {
        index: usize,
        field: EffectField,
    },
    /// Remappage temporel (métrage, précomp) : instant du contenu, en secondes.
    TimeRemap,
}

impl PropId {
    pub fn label(&self) -> &'static str {
        match self {
            PropId::Transform(f) => f.label(),
            PropId::TextSize => "Taille",
            PropId::TextTracking => "Approche",
            PropId::TextFill => "Couleur",
            PropId::Shape { field, .. } => field.label(),
            PropId::Effect { field, .. } => field.label(),
            PropId::TimeRemap => "Remappage temporel",
        }
    }
}

/// Ligne de l'arbre des propriétés d'un calque.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// Titre de section (Transform, Texte, Groupe 1, Trim Paths…), avec sa profondeur.
    Header {
        label: String,
        depth: usize,
    },
    Prop {
        id: PropId,
        depth: usize,
    },
}

/// Valeur d'une propriété, décomposée en nombres (graph editor, champs numériques).
pub trait Components: Animatable + Default {
    fn to_components(&self) -> Vec<f64>;
    fn from_components(c: &[f64]) -> Self;
}

impl Components for f64 {
    fn to_components(&self) -> Vec<f64> {
        vec![*self]
    }
    fn from_components(c: &[f64]) -> Self {
        c.first().copied().unwrap_or_default()
    }
}

impl Components for DVec2 {
    fn to_components(&self) -> Vec<f64> {
        vec![self.x, self.y]
    }
    fn from_components(c: &[f64]) -> Self {
        DVec2::new(
            c.first().copied().unwrap_or_default(),
            c.get(1).copied().unwrap_or_default(),
        )
    }
}

impl Components for Color {
    fn to_components(&self) -> Vec<f64> {
        let [r, g, b, a] = self.to_srgb();
        vec![f64::from(r), f64::from(g), f64::from(b), f64::from(a)]
    }
    fn from_components(c: &[f64]) -> Self {
        let g = |i: usize| c.get(i).copied().unwrap_or(1.0) as f32;
        Color::from_srgb(g(0), g(1), g(2), g(3))
    }
}

/// Nature d'une propriété, pour choisir l'éditeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKind {
    Scalar,
    Vec2,
    Color,
}

/// Opérations communes à toutes les propriétés animables.
pub trait Animated {
    fn kind(&self) -> PropKind;
    fn is_animated(&self) -> bool;
    /// Temps locaux des keyframes.
    fn key_times(&self, tempo: Option<&Tempo>) -> Vec<f64>;
    /// Valeur (composantes) à l'instant local `t`.
    fn components_at(&self, t: f64, tempo: Option<&Tempo>) -> Vec<f64>;
    /// Valeur (composantes) de la keyframe `i`.
    fn key_components(&self, i: usize) -> Option<Vec<f64>>;
    /// Courbes de la keyframe `i` (entrée, sortie).
    fn key_eases(&self, i: usize) -> Option<(Ease, Ease)>;
    /// Chrono (AE) : statique → une keyframe à `t` ; animée → statique à la valeur en `t`.
    fn toggle_stopwatch(&mut self, t: f64, tempo: Option<&Tempo>);
    /// Ajoute (ou remplace) une keyframe à `t` avec la valeur courante. Renvoie son indice.
    fn add_key(&mut self, t: f64, tempo: Option<&Tempo>) -> usize;
    /// Fixe la valeur : propriété statique, ou keyframe à `t` (créée au besoin, comme AE).
    fn set_components(&mut self, t: f64, c: &[f64], tempo: Option<&Tempo>);
    /// Fixe la valeur de la keyframe `i`.
    fn set_key_components(&mut self, i: usize, c: &[f64]);
    fn remove_key(&mut self, i: usize);
    /// Déplace la keyframe `i` au temps local `t` et retrie ; renvoie son nouvel indice.
    fn move_key(&mut self, i: usize, t: f64, tempo: Option<&Tempo>) -> usize;
    fn set_eases(&mut self, i: usize, ease_in: Option<Ease>, ease_out: Option<Ease>);
    /// Décale les keyframes `indices` de `dt` (temps local) et retrie ; une clé non déplacée
    /// au même instant qu'une clé déplacée est remplacée (AE). Renvoie les nouveaux indices des
    /// clés déplacées, dans l'ordre de `indices`.
    fn shift_keys(&mut self, indices: &[usize], dt: f64, tempo: Option<&Tempo>) -> Vec<usize>;
    /// Copie de la keyframe `i` (presse-papiers).
    fn key_clip(&self, i: usize) -> Option<KeyClip>;
    /// Colle une keyframe copiée au temps local `t` (ignorée si le type diffère).
    fn paste_key(&mut self, clip: &KeyClip, t: f64, tempo: Option<&Tempo>) -> Option<usize>;
}

/// Keyframe copiée, indépendante du type de la propriété.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyClip {
    pub kind: PropKind,
    pub components: Vec<f64>,
    pub ease_in: Ease,
    pub ease_out: Ease,
}

/// Écrit le temps d'une keyframe : en beats si un tempo existe (source de vérité), sinon en s.
pub fn set_key_time<T>(k: &mut Keyframe<T>, t: f64, tempo: Option<&Tempo>) {
    match tempo {
        Some(tempo) => {
            k.t_beats = Some((tempo.duration_to_beats(t) * 1e6).round() / 1e6);
            k.t = None;
        }
        None => {
            k.t = Some(t);
            k.t_beats = None;
        }
    }
}

/// Même instant à une demi-microseconde près.
fn same_time(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-7
}

trait KindOf {
    const KIND: PropKind;
}
impl KindOf for f64 {
    const KIND: PropKind = PropKind::Scalar;
}
impl KindOf for DVec2 {
    const KIND: PropKind = PropKind::Vec2;
}
impl KindOf for Color {
    const KIND: PropKind = PropKind::Color;
}

impl<T: Components + KindOf> Animated for Property<T> {
    fn kind(&self) -> PropKind {
        T::KIND
    }

    fn is_animated(&self) -> bool {
        Property::is_animated(self)
    }

    fn key_times(&self, tempo: Option<&Tempo>) -> Vec<f64> {
        self.keys().iter().map(|k| k.time(tempo)).collect()
    }

    fn components_at(&self, t: f64, tempo: Option<&Tempo>) -> Vec<f64> {
        value_at(self, t, tempo).to_components()
    }

    fn key_components(&self, i: usize) -> Option<Vec<f64>> {
        self.keys().get(i).map(|k| k.v.to_components())
    }

    fn key_eases(&self, i: usize) -> Option<(Ease, Ease)> {
        self.keys().get(i).map(|k| (k.ease_in, k.ease_out))
    }

    fn toggle_stopwatch(&mut self, t: f64, tempo: Option<&Tempo>) {
        let v = value_at(self, t, tempo);
        if Property::is_animated(self) {
            *self = Property::Static(v);
        } else {
            let mut k = Keyframe::at(t, v);
            set_key_time(&mut k, t, tempo);
            *self = Property::Animated(vec![k]);
        }
    }

    fn add_key(&mut self, t: f64, tempo: Option<&Tempo>) -> usize {
        let v = value_at(self, t, tempo);
        let mut k = Keyframe::at(t, v);
        set_key_time(&mut k, t, tempo);
        match self {
            Property::Static(_) => {
                *self = Property::Animated(vec![k]);
                0
            }
            Property::Animated(keys) => {
                if let Some(i) = keys.iter().position(|e| same_time(e.time(tempo), t)) {
                    keys[i].v = k.v;
                    return i;
                }
                let i = keys.partition_point(|e| e.time(tempo) < t);
                keys.insert(i, k);
                i
            }
        }
    }

    fn set_components(&mut self, t: f64, c: &[f64], tempo: Option<&Tempo>) {
        let v = T::from_components(c);
        match self {
            Property::Static(s) => *s = v,
            Property::Animated(keys) if keys.is_empty() => *self = Property::Static(v),
            Property::Animated(_) => {
                let i = self.add_key(t, tempo);
                self.set_key_components(i, c);
            }
        }
    }

    fn set_key_components(&mut self, i: usize, c: &[f64]) {
        if let Property::Animated(keys) = self
            && let Some(k) = keys.get_mut(i)
        {
            k.v = T::from_components(c);
        }
    }

    fn remove_key(&mut self, i: usize) {
        if let Property::Animated(keys) = self
            && i < keys.len()
        {
            let k = keys.remove(i);
            // Plus de keyframe : la propriété redevient statique à la dernière valeur (AE).
            if keys.is_empty() {
                *self = Property::Static(k.v);
            }
        }
    }

    fn move_key(&mut self, i: usize, t: f64, tempo: Option<&Tempo>) -> usize {
        let Property::Animated(keys) = self else {
            return i;
        };
        if i >= keys.len() {
            return i;
        }
        let mut k = keys.remove(i);
        set_key_time(&mut k, t.max(0.0), tempo);
        let t = k.time(tempo);
        // Une keyframe déjà présente au même instant est remplacée (AE).
        keys.retain(|e| !same_time(e.time(tempo), t));
        let j = keys.partition_point(|e| e.time(tempo) < t);
        keys.insert(j, k);
        j
    }

    fn set_eases(&mut self, i: usize, ease_in: Option<Ease>, ease_out: Option<Ease>) {
        if let Property::Animated(keys) = self
            && let Some(k) = keys.get_mut(i)
        {
            if let Some(e) = ease_in {
                k.ease_in = e;
            }
            if let Some(e) = ease_out {
                k.ease_out = e;
            }
        }
    }

    fn shift_keys(&mut self, indices: &[usize], dt: f64, tempo: Option<&Tempo>) -> Vec<usize> {
        let Property::Animated(keys) = self else {
            return Vec::new();
        };
        // Étiquette : position dans `indices` pour les clés déplacées.
        let mut tagged: Vec<(Option<usize>, Keyframe<T>)> = keys
            .drain(..)
            .enumerate()
            .map(|(i, k)| (indices.iter().position(|&j| j == i), k))
            .collect();
        for (tag, k) in &mut tagged {
            if tag.is_some() {
                let t = (k.time(tempo) + dt).max(0.0);
                set_key_time(k, t, tempo);
            }
        }
        let moved: Vec<f64> = tagged
            .iter()
            .filter(|(tag, _)| tag.is_some())
            .map(|(_, k)| k.time(tempo))
            .collect();
        tagged.retain(|(tag, k)| {
            tag.is_some() || !moved.iter().any(|&m| same_time(m, k.time(tempo)))
        });
        tagged.sort_by(|a, b| a.1.time(tempo).total_cmp(&b.1.time(tempo)));
        let mut out = vec![0; indices.len()];
        for (pos, (tag, _)) in tagged.iter().enumerate() {
            if let Some(n) = tag {
                out[*n] = pos;
            }
        }
        *keys = tagged.into_iter().map(|(_, k)| k).collect();
        out
    }

    fn key_clip(&self, i: usize) -> Option<KeyClip> {
        self.keys().get(i).map(|k| KeyClip {
            kind: T::KIND,
            components: k.v.to_components(),
            ease_in: k.ease_in,
            ease_out: k.ease_out,
        })
    }

    fn paste_key(&mut self, clip: &KeyClip, t: f64, tempo: Option<&Tempo>) -> Option<usize> {
        if clip.kind != T::KIND {
            return None;
        }
        let i = self.add_key(t, tempo);
        self.set_key_components(i, &clip.components);
        self.set_eases(i, Some(clip.ease_in), Some(clip.ease_out));
        Some(i)
    }
}

fn transform_prop(tr: &Transform, f: TransformField) -> &dyn Animated {
    match f {
        TransformField::Anchor => &tr.anchor,
        TransformField::Position => &tr.position,
        TransformField::Scale => &tr.scale,
        TransformField::Rotation => &tr.rotation,
        TransformField::Opacity => &tr.opacity,
    }
}

fn transform_prop_mut(tr: &mut Transform, f: TransformField) -> &mut dyn Animated {
    match f {
        TransformField::Anchor => &mut tr.anchor,
        TransformField::Position => &mut tr.position,
        TransformField::Scale => &mut tr.scale,
        TransformField::Rotation => &mut tr.rotation,
        TransformField::Opacity => &mut tr.opacity,
    }
}

/// Élément de forme désigné par `path` (groupe du calque, puis éléments).
fn shape_item<'a>(groups: &'a [ShapeGroup], path: &[usize]) -> Option<ShapeTarget<'a>> {
    let (&g, rest) = path.split_first()?;
    let mut group = groups.get(g)?;
    let mut rest = rest;
    loop {
        let Some((&i, tail)) = rest.split_first() else {
            return Some(ShapeTarget::Group(group));
        };
        let item = group.items.get(i)?;
        match (item, tail.is_empty()) {
            (ShapeItem::Group(sub), false) => {
                group = sub;
                rest = tail;
            }
            (ShapeItem::Group(sub), true) => return Some(ShapeTarget::Group(sub)),
            (item, true) => return Some(ShapeTarget::Item(item)),
            (_, false) => return None,
        }
    }
}

enum ShapeTarget<'a> {
    Group(&'a ShapeGroup),
    Item(&'a ShapeItem),
}

fn shape_item_mut<'a>(groups: &'a mut [ShapeGroup], path: &[usize]) -> Option<ShapeTargetMut<'a>> {
    let (&g, rest) = path.split_first()?;
    let group = groups.get_mut(g)?;
    shape_in_group_mut(group, rest)
}

fn shape_in_group_mut<'a>(group: &'a mut ShapeGroup, path: &[usize]) -> Option<ShapeTargetMut<'a>> {
    let Some((&i, tail)) = path.split_first() else {
        return Some(ShapeTargetMut::Group(group));
    };
    match group.items.get_mut(i)? {
        ShapeItem::Group(sub) => shape_in_group_mut(sub, tail),
        item if tail.is_empty() => Some(ShapeTargetMut::Item(item)),
        _ => None,
    }
}

enum ShapeTargetMut<'a> {
    Group(&'a mut ShapeGroup),
    Item(&'a mut ShapeItem),
}

/// Champs animables d'un élément de forme, dans l'ordre d'affichage d'AE.
pub fn shape_fields(item: &ShapeItem) -> &'static [ShapeField] {
    use ShapeField as F;
    match item {
        ShapeItem::Group(_) => &[],
        ShapeItem::Rect { .. } => &[F::Size, F::Position, F::Roundness],
        ShapeItem::Ellipse { .. } => &[F::Size, F::Position],
        ShapeItem::Polystar { .. } => &[
            F::Points,
            F::Position,
            F::Rotation,
            F::InnerRadius,
            F::OuterRadius,
        ],
        ShapeItem::Path { .. } => &[],
        ShapeItem::Fill { .. } => &[F::Color, F::Opacity],
        ShapeItem::Stroke { .. } => &[F::Color, F::Opacity, F::Width],
        ShapeItem::GradientFill { .. } => &[F::Opacity],
        ShapeItem::GradientStroke { .. } => &[F::Opacity, F::Width],
        ShapeItem::TrimPaths { .. } => &[F::Start, F::End, F::Offset],
        ShapeItem::Repeater { .. } => &[
            F::Copies,
            F::Offset,
            F::Anchor,
            F::Position,
            F::Scale,
            F::Rotation,
            F::StartOpacity,
            F::EndOpacity,
        ],
        ShapeItem::OffsetPaths { .. } | ShapeItem::PuckerBloat { .. } => &[F::Amount],
        ShapeItem::RoundCorners { .. } => &[F::Radius],
        ShapeItem::ZigZag { .. } => &[F::Size, F::Ridges],
        ShapeItem::Twist { .. } => &[F::Angle, F::Center],
        ShapeItem::WigglePaths { .. } => &[F::Size, F::Detail, F::Speed, F::Correlation],
        ShapeItem::MergePaths { .. } => &[],
    }
}

/// Nom d'un élément de forme (AE).
pub fn shape_item_label(item: &ShapeItem) -> String {
    match item {
        ShapeItem::Group(g) => g.name.clone().unwrap_or_else(|| "Groupe".into()),
        ShapeItem::Rect { .. } => "Rectangle".into(),
        ShapeItem::Ellipse { .. } => "Ellipse".into(),
        ShapeItem::Polystar { .. } => "Polygone".into(),
        ShapeItem::Path { .. } => "Tracé".into(),
        ShapeItem::Fill { .. } => "Fond".into(),
        ShapeItem::Stroke { .. } => "Contour".into(),
        ShapeItem::GradientFill { .. } => "Fond dégradé".into(),
        ShapeItem::GradientStroke { .. } => "Contour dégradé".into(),
        ShapeItem::TrimPaths { .. } => "Réduire les tracés".into(),
        ShapeItem::Repeater { .. } => "Répéteur".into(),
        ShapeItem::OffsetPaths { .. } => "Décaler les tracés".into(),
        ShapeItem::RoundCorners { .. } => "Arrondir les angles".into(),
        ShapeItem::ZigZag { .. } => "Zigzag".into(),
        ShapeItem::PuckerBloat { .. } => "Contracter et dilater".into(),
        ShapeItem::Twist { .. } => "Torsion".into(),
        ShapeItem::WigglePaths { .. } => "Tracés tremblants".into(),
        ShapeItem::MergePaths { .. } => "Fusionner les tracés".into(),
    }
}

fn item_field(item: &ShapeItem, f: ShapeField) -> Option<&dyn Animated> {
    use ShapeField as F;
    Some(match (item, f) {
        (ShapeItem::Rect { size, .. } | ShapeItem::Ellipse { size, .. }, F::Size) => size,
        (
            ShapeItem::Rect { position, .. }
            | ShapeItem::Ellipse { position, .. }
            | ShapeItem::Polystar { position, .. },
            F::Position,
        ) => position,
        (ShapeItem::Rect { roundness, .. }, F::Roundness) => roundness,
        (ShapeItem::Polystar { points, .. }, F::Points) => points,
        (ShapeItem::Polystar { rotation, .. }, F::Rotation) => rotation,
        (ShapeItem::Polystar { outer_radius, .. }, F::OuterRadius) => outer_radius,
        (ShapeItem::Polystar { inner_radius, .. }, F::InnerRadius) => inner_radius,
        (ShapeItem::Fill { color, .. } | ShapeItem::Stroke { color, .. }, F::Color) => color,
        (
            ShapeItem::Fill { opacity, .. }
            | ShapeItem::Stroke { opacity, .. }
            | ShapeItem::GradientFill { opacity, .. }
            | ShapeItem::GradientStroke { opacity, .. },
            F::Opacity,
        ) => opacity,
        (ShapeItem::Stroke { width, .. } | ShapeItem::GradientStroke { width, .. }, F::Width) => {
            width
        }
        (ShapeItem::TrimPaths { start, .. }, F::Start) => start,
        (ShapeItem::TrimPaths { end, .. }, F::End) => end,
        (ShapeItem::TrimPaths { offset, .. }, F::Offset) => offset,
        (ShapeItem::Repeater { copies, .. }, F::Copies) => copies,
        (ShapeItem::Repeater { offset, .. }, F::Offset) => offset,
        (ShapeItem::Repeater { anchor, .. }, F::Anchor) => anchor,
        (ShapeItem::Repeater { position, .. }, F::Position) => position,
        (ShapeItem::Repeater { scale, .. }, F::Scale) => scale,
        (ShapeItem::Repeater { rotation, .. }, F::Rotation) => rotation,
        (ShapeItem::Repeater { start_opacity, .. }, F::StartOpacity) => start_opacity,
        (ShapeItem::Repeater { end_opacity, .. }, F::EndOpacity) => end_opacity,
        (ShapeItem::OffsetPaths { amount, .. } | ShapeItem::PuckerBloat { amount }, F::Amount) => {
            amount
        }
        (ShapeItem::RoundCorners { radius }, F::Radius) => radius,
        (ShapeItem::ZigZag { size, .. } | ShapeItem::WigglePaths { size, .. }, F::Size) => size,
        (ShapeItem::ZigZag { ridges, .. }, F::Ridges) => ridges,
        (ShapeItem::Twist { angle, .. }, F::Angle) => angle,
        (ShapeItem::Twist { center, .. }, F::Center) => center,
        (ShapeItem::WigglePaths { detail, .. }, F::Detail) => detail,
        (ShapeItem::WigglePaths { speed, .. }, F::Speed) => speed,
        (ShapeItem::WigglePaths { correlation, .. }, F::Correlation) => correlation,
        _ => return None,
    })
}

fn item_field_mut(item: &mut ShapeItem, f: ShapeField) -> Option<&mut dyn Animated> {
    use ShapeField as F;
    Some(match (item, f) {
        (ShapeItem::Rect { size, .. } | ShapeItem::Ellipse { size, .. }, F::Size) => size,
        (
            ShapeItem::Rect { position, .. }
            | ShapeItem::Ellipse { position, .. }
            | ShapeItem::Polystar { position, .. },
            F::Position,
        ) => position,
        (ShapeItem::Rect { roundness, .. }, F::Roundness) => roundness,
        (ShapeItem::Polystar { points, .. }, F::Points) => points,
        (ShapeItem::Polystar { rotation, .. }, F::Rotation) => rotation,
        (ShapeItem::Polystar { outer_radius, .. }, F::OuterRadius) => outer_radius,
        (ShapeItem::Polystar { inner_radius, .. }, F::InnerRadius) => inner_radius,
        (ShapeItem::Fill { color, .. } | ShapeItem::Stroke { color, .. }, F::Color) => color,
        (
            ShapeItem::Fill { opacity, .. }
            | ShapeItem::Stroke { opacity, .. }
            | ShapeItem::GradientFill { opacity, .. }
            | ShapeItem::GradientStroke { opacity, .. },
            F::Opacity,
        ) => opacity,
        (ShapeItem::Stroke { width, .. } | ShapeItem::GradientStroke { width, .. }, F::Width) => {
            width
        }
        (ShapeItem::TrimPaths { start, .. }, F::Start) => start,
        (ShapeItem::TrimPaths { end, .. }, F::End) => end,
        (ShapeItem::TrimPaths { offset, .. }, F::Offset) => offset,
        (ShapeItem::Repeater { copies, .. }, F::Copies) => copies,
        (ShapeItem::Repeater { offset, .. }, F::Offset) => offset,
        (ShapeItem::Repeater { anchor, .. }, F::Anchor) => anchor,
        (ShapeItem::Repeater { position, .. }, F::Position) => position,
        (ShapeItem::Repeater { scale, .. }, F::Scale) => scale,
        (ShapeItem::Repeater { rotation, .. }, F::Rotation) => rotation,
        (ShapeItem::Repeater { start_opacity, .. }, F::StartOpacity) => start_opacity,
        (ShapeItem::Repeater { end_opacity, .. }, F::EndOpacity) => end_opacity,
        (ShapeItem::OffsetPaths { amount, .. } | ShapeItem::PuckerBloat { amount }, F::Amount) => {
            amount
        }
        (ShapeItem::RoundCorners { radius }, F::Radius) => radius,
        (ShapeItem::ZigZag { size, .. } | ShapeItem::WigglePaths { size, .. }, F::Size) => size,
        (ShapeItem::ZigZag { ridges, .. }, F::Ridges) => ridges,
        (ShapeItem::Twist { angle, .. }, F::Angle) => angle,
        (ShapeItem::Twist { center, .. }, F::Center) => center,
        (ShapeItem::WigglePaths { detail, .. }, F::Detail) => detail,
        (ShapeItem::WigglePaths { speed, .. }, F::Speed) => speed,
        (ShapeItem::WigglePaths { correlation, .. }, F::Correlation) => correlation,
        _ => return None,
    })
}

/// Propriété désignée par `id` (lecture).
pub fn prop<'a>(layer: &'a Layer, id: &PropId) -> Option<&'a dyn Animated> {
    match (id, &layer.kind) {
        (PropId::Transform(f), _) => Some(transform_prop(&layer.transform, *f)),
        (PropId::TextSize, LayerKind::Text(t)) => Some(&t.size),
        (PropId::TextTracking, LayerKind::Text(t)) => Some(&t.tracking),
        (PropId::TextFill, LayerKind::Text(t)) => t.fill.as_ref().map(|f| f as &dyn Animated),
        (PropId::Shape { path, field }, LayerKind::Shape(s)) => {
            match (shape_item(&s.groups, path)?, field) {
                (ShapeTarget::Group(g), ShapeField::Transform(f)) => {
                    Some(transform_prop(&g.transform, *f))
                }
                (ShapeTarget::Item(item), f) => item_field(item, *f),
                _ => None,
            }
        }
        (PropId::Effect { index, field }, _) => effect_field(layer.effects.get(*index)?, *field),
        (PropId::TimeRemap, _) => layer.time_remap.as_ref().map(|p| p as &dyn Animated),
        _ => None,
    }
}

/// Propriété désignée par `id` (écriture).
pub fn prop_mut<'a>(layer: &'a mut Layer, id: &PropId) -> Option<&'a mut dyn Animated> {
    match (id, &mut layer.kind) {
        (PropId::Transform(f), _) => Some(transform_prop_mut(&mut layer.transform, *f)),
        (PropId::TextSize, LayerKind::Text(t)) => Some(&mut t.size),
        (PropId::TextTracking, LayerKind::Text(t)) => Some(&mut t.tracking),
        (PropId::TextFill, LayerKind::Text(t)) => t.fill.as_mut().map(|f| f as &mut dyn Animated),
        (PropId::Shape { path, field }, LayerKind::Shape(s)) => {
            match (shape_item_mut(&mut s.groups, path)?, field) {
                (ShapeTargetMut::Group(g), ShapeField::Transform(f)) => {
                    Some(transform_prop_mut(&mut g.transform, *f))
                }
                (ShapeTargetMut::Item(item), f) => item_field_mut(item, *f),
                _ => None,
            }
        }
        (PropId::Effect { index, field }, _) => {
            effect_field_mut(layer.effects.get_mut(*index)?, *field)
        }
        (PropId::TimeRemap, _) => layer.time_remap.as_mut().map(|p| p as &mut dyn Animated),
        _ => None,
    }
}

fn group_rows(group: &ShapeGroup, path: &mut Vec<usize>, depth: usize, out: &mut Vec<Row>) {
    for (i, item) in group.items.iter().enumerate() {
        path.push(i);
        out.push(Row::Header {
            label: shape_item_label(item),
            depth,
        });
        match item {
            ShapeItem::Group(sub) => group_rows_with_transform(sub, path, depth + 1, out),
            item => {
                for &field in shape_fields(item) {
                    out.push(Row::Prop {
                        id: PropId::Shape {
                            path: path.clone(),
                            field,
                        },
                        depth: depth + 1,
                    });
                }
            }
        }
        path.pop();
    }
}

fn group_rows_with_transform(
    group: &ShapeGroup,
    path: &mut Vec<usize>,
    depth: usize,
    out: &mut Vec<Row>,
) {
    group_rows(group, path, depth, out);
    out.push(Row::Header {
        label: "Transform".into(),
        depth,
    });
    for f in TransformField::ALL {
        out.push(Row::Prop {
            id: PropId::Shape {
                path: path.clone(),
                field: ShapeField::Transform(f),
            },
            depth: depth + 1,
        });
    }
}

/// Arbre des propriétés d'un calque, dans l'ordre de la timeline d'AE (contenu puis Transform).
pub fn rows(layer: &Layer) -> Vec<Row> {
    let mut out = Vec::new();
    // Comme AE : le remappage temporel vient en tête, au niveau du calque.
    if layer.time_remap.is_some() {
        out.push(Row::Prop {
            id: PropId::TimeRemap,
            depth: 0,
        });
    }
    match &layer.kind {
        LayerKind::Text(t) => {
            out.push(Row::Header {
                label: "Texte".into(),
                depth: 0,
            });
            out.push(Row::Prop {
                id: PropId::TextSize,
                depth: 1,
            });
            out.push(Row::Prop {
                id: PropId::TextTracking,
                depth: 1,
            });
            if t.fill.is_some() {
                out.push(Row::Prop {
                    id: PropId::TextFill,
                    depth: 1,
                });
            }
        }
        LayerKind::Shape(s) => {
            out.push(Row::Header {
                label: "Contenu".into(),
                depth: 0,
            });
            for (g, group) in s.groups.iter().enumerate() {
                let mut path = vec![g];
                out.push(Row::Header {
                    label: group
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("Groupe {}", g + 1)),
                    depth: 1,
                });
                group_rows_with_transform(group, &mut path, 2, &mut out);
            }
        }
        _ => {}
    }
    if !layer.effects.is_empty() {
        out.push(Row::Header {
            label: "Effets".into(),
            depth: 0,
        });
        for (index, e) in layer.effects.iter().enumerate() {
            out.push(Row::Header {
                label: effect_label(e),
                depth: 1,
            });
            for &field in effect_fields(e) {
                out.push(Row::Prop {
                    id: PropId::Effect { index, field },
                    depth: 2,
                });
            }
        }
    }
    out.push(Row::Header {
        label: "Transform".into(),
        depth: 0,
    });
    for f in TransformField::ALL {
        out.push(Row::Prop {
            id: PropId::Transform(f),
            depth: 1,
        });
    }
    out
}

/// Toutes les propriétés d'un calque (sans les titres).
pub fn prop_ids(layer: &Layer) -> Vec<PropId> {
    rows(layer)
        .into_iter()
        .filter_map(|r| match r {
            Row::Prop { id, .. } => Some(id),
            Row::Header { .. } => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetik_core::{ShapeLayer, TextLayer};

    fn shape_layer() -> Layer {
        let group = ShapeGroup::new(vec![
            ShapeItem::rect(DVec2::new(100.0, 50.0), DVec2::ZERO, 0.0),
            ShapeItem::stroke(Color::BLACK, 4.0),
            ShapeItem::trim(0.0, 100.0, 0.0),
        ]);
        Layer::new(
            "forme",
            LayerKind::Shape(ShapeLayer {
                groups: vec![group],
            }),
        )
    }

    #[test]
    fn rows_follow_ae_order() {
        let l = shape_layer();
        let ids = prop_ids(&l);
        assert!(ids.contains(&PropId::Shape {
            path: vec![0, 2],
            field: ShapeField::End
        }));
        assert!(ids.contains(&PropId::Shape {
            path: vec![0],
            field: ShapeField::Transform(TransformField::Position)
        }));
        assert_eq!(
            ids.last(),
            Some(&PropId::Transform(TransformField::Opacity))
        );
        let text = Layer::new(
            "t",
            LayerKind::Text(Box::new(TextLayer::new("A", "Inter", 50.0))),
        );
        assert_eq!(prop_ids(&text)[0], PropId::TextSize);
    }

    #[test]
    fn stopwatch_keys_and_values() {
        let mut l = shape_layer();
        let end = PropId::Shape {
            path: vec![0, 2],
            field: ShapeField::End,
        };
        let p = prop_mut(&mut l, &end).unwrap();
        assert!(!p.is_animated());
        p.set_components(0.0, &[0.0], None);
        p.toggle_stopwatch(0.0, None);
        assert!(p.is_animated());
        // Changer la valeur à 1 s crée une keyframe (AE).
        p.set_components(1.0, &[100.0], None);
        assert_eq!(p.key_times(None), vec![0.0, 1.0]);
        assert_eq!(p.components_at(0.5, None), vec![50.0]);
        let i = p.move_key(1, 2.0, None);
        assert_eq!((i, p.key_times(None)), (1, vec![0.0, 2.0]));
        p.set_eases(1, Some(Ease::easy_ease()), None);
        assert_eq!(p.key_eases(1).unwrap().0, Ease::easy_ease());
        // Copier-coller au même instant qu'une clé : remplacement.
        let clip = p.key_clip(1).unwrap();
        assert_eq!(p.paste_key(&clip, 0.0, None), Some(0));
        assert_eq!(p.key_components(0), Some(vec![100.0]));
        // Mauvais type : refusé.
        let pos = prop_mut(&mut l, &PropId::Transform(TransformField::Position)).unwrap();
        assert_eq!(pos.paste_key(&clip, 0.0, None), None);
        // Retirer toutes les clés rend la propriété statique.
        let p = prop_mut(&mut l, &end).unwrap();
        p.remove_key(1);
        p.remove_key(0);
        assert!(!p.is_animated());
        assert_eq!(p.components_at(3.0, None), vec![100.0]);
    }

    #[test]
    fn shifting_key_groups() {
        let mut p: Property<f64> = Property::Static(0.0);
        for t in [0.0, 1.0, 2.0, 3.0] {
            let i = p.add_key(t, None);
            p.set_key_components(i, &[t * 10.0]);
        }
        // Clés 0 et 1 décalées de +2,5 s : elles passent après 2 et 3.
        let new = p.shift_keys(&[0, 1], 2.5, None);
        assert_eq!(p.key_times(None), vec![2.0, 2.5, 3.0, 3.5]);
        assert_eq!(new, vec![1, 3]);
        assert_eq!(p.key_components(3), Some(vec![10.0]));
        // Atterrir sur une clé non déplacée la remplace.
        let new = p.shift_keys(&[1], 0.5, None);
        assert_eq!(p.key_times(None), vec![2.0, 3.0, 3.5]);
        assert_eq!((new, p.key_components(1)), (vec![1], Some(vec![0.0])));
    }

    #[test]
    fn keys_are_stored_in_beats_with_a_tempo() {
        let tempo = Tempo::new(120.0, 0.25, 4);
        let mut l = shape_layer();
        let p = prop_mut(&mut l, &PropId::Transform(TransformField::Rotation)).unwrap();
        p.add_key(1.0, Some(&tempo));
        let LayerKind::Shape(_) = &l.kind else {
            panic!()
        };
        let Property::Animated(keys) = &l.transform.rotation else {
            panic!()
        };
        // Durée locale de 1 s = 2 temps (sans l'offset du tempo).
        assert_eq!((keys[0].t, keys[0].t_beats), (None, Some(2.0)));
    }

    #[test]
    fn colors_round_trip_in_srgb() {
        let c = Color::from_hex("#FF7300").unwrap();
        let back = Color::from_components(&c.to_components());
        assert_eq!(back.to_hex(), "#FF7300");
    }
}
