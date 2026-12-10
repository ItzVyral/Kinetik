//! Calques texte, text animators et presets (`docs/after-effects/02-texte-et-animators.md`).
//!
//! Le modèle est déclaratif : les valeurs absentes prennent les défauts d'AE (animators) ou ceux
//! du preset, définis avec les formules dans `kinetik-anim`. Les défauts sont omis à l'écriture.

use crate::{Color, Gradient, Property};
use glam::DVec2;
use serde::{Deserialize, Serialize};

fn f(v: f64) -> Property<f64> {
    Property::Static(v)
}
fn f0() -> Property<f64> {
    f(0.0)
}
fn f100() -> Property<f64> {
    f(100.0)
}
fn is_f0(p: &Property<f64>) -> bool {
    *p == f0()
}
fn is_f100(p: &Property<f64>) -> bool {
    *p == f100()
}
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
fn yes() -> bool {
    true
}
fn not(b: &bool) -> bool {
    !*b
}
fn is_true(b: &bool) -> bool {
    *b
}
fn w400() -> f64 {
    400.0
}
fn is_w400(w: &f64) -> bool {
    *w == 400.0
}
fn a180() -> f64 {
    180.0
}
fn is_a180(a: &f64) -> bool {
    *a == 180.0
}
fn ink() -> Option<Property<Color>> {
    Some(Property::Static(Color::BLACK))
}
fn is_ink(c: &Option<Property<Color>>) -> bool {
    *c == ink()
}

// --- Calque texte ---------------------------------------------------------------------------

/// Alignement des lignes (texte ponctuel : par rapport à l'origine du calque).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Remplissage dégradé du texte (`linear-gradient` CSS).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextGradient {
    pub stops: Property<Gradient>,
    /// Angle CSS en degrés : 180 = de haut en bas, 90 = de gauche à droite.
    #[serde(default = "a180", skip_serializing_if = "is_a180")]
    pub angle: f64,
    /// `true` : le dégradé couvre la boîte de **chaque caractère** (ずっと dans la référence) ;
    /// `false` : la boîte du texte entier.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub per_char: bool,
}

/// Contour du texte, centré sur le tracé des glyphes (comme `-webkit-text-stroke`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStroke {
    pub color: Property<Color>,
    pub width: Property<f64>,
    /// `true` (défaut) : le contour est dessiné par-dessus le remplissage.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub over_fill: bool,
}

/// Calque texte.
///
/// Origine (texte ponctuel horizontal) : ligne de base de la première ligne, à gauche, au centre
/// ou à droite selon `align` — comme AE. Texte vertical : haut de la première colonne, centre de
/// la colonne ; les colonnes vont de droite à gauche (`vertical-rl`). Texte de paragraphe
/// (`box_size`) : coin supérieur gauche de la boîte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayer {
    pub text: String,
    /// Nom de famille (`Shippori Mincho`, `Dela Gothic One`…).
    pub font: String,
    /// Graisse CSS (100–900) ; axe `wght` des fontes variables.
    #[serde(default = "w400", skip_serializing_if = "is_w400")]
    pub weight: f64,
    #[serde(default, skip_serializing_if = "not")]
    pub italic: bool,
    pub size: Property<f64>,
    /// Remplissage uni ; `None` = texte en contour seul. Défaut : noir.
    #[serde(default = "ink", skip_serializing_if = "is_ink")]
    pub fill: Option<Property<Color>>,
    /// Remplissage dégradé (remplace `fill`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<TextGradient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<TextStroke>,
    /// Interlettrage en millièmes de cadratin (unité AE).
    #[serde(default = "f0", skip_serializing_if = "is_f0")]
    pub tracking: Property<f64>,
    /// Interligne en px ; `None` = automatique (120 % du corps, comme AE).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leading: Option<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub align: TextAlign,
    /// Écriture verticale (`vertical-rl`) avec les formes verticales de la fonte (`vert`).
    #[serde(default, skip_serializing_if = "not")]
    pub vertical: bool,
    /// Texte de paragraphe : boîte (largeur, hauteur) dans laquelle le texte revient à la ligne.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_size: Option<DVec2>,
    /// Point de pivot de chaque caractère, en fraction de sa boîte (`transform-origin` CSS, ex.
    /// `(0.5, 0.7)` dans la référence). `None` = centre de la chasse sur la ligne de base (AE).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char_origin: Option<DVec2>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub animators: Vec<TextAnimator>,
}

impl TextLayer {
    /// Texte ponctuel noir, sans animator.
    pub fn new(text: impl Into<String>, font: impl Into<String>, size: f64) -> Self {
        Self {
            text: text.into(),
            font: font.into(),
            weight: 400.0,
            italic: false,
            size: size.into(),
            fill: ink(),
            gradient: None,
            stroke: None,
            tracking: f0(),
            leading: None,
            align: TextAlign::Left,
            vertical: false,
            box_size: None,
            char_origin: None,
            animators: Vec::new(),
        }
    }
}

// --- Text animators AE ----------------------------------------------------------------------

/// Unités de Start/End/Offset d'un Range Selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SelectorUnits {
    #[default]
    Percentage,
    Index,
}

/// Unités sur lesquelles porte la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BasedOn {
    #[default]
    Characters,
    CharactersExcludingSpaces,
    Words,
    Lines,
}

/// Combinaison d'un sélecteur avec ceux placés au-dessus de lui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SelectorMode {
    #[default]
    Add,
    Subtract,
    Intersect,
    Min,
    Max,
    Difference,
}

/// Forme de la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SelectorShape {
    #[default]
    Square,
    RampUp,
    RampDown,
    Triangle,
    Round,
    Smooth,
}

/// Range Selector (`02-texte-et-animators.md` §3). Start/End/Offset en % (ou en index).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RangeSelector {
    #[serde(default = "f0", skip_serializing_if = "is_f0")]
    pub start: Property<f64>,
    #[serde(default = "f100", skip_serializing_if = "is_f100")]
    pub end: Property<f64>,
    #[serde(default = "f0", skip_serializing_if = "is_f0")]
    pub offset: Property<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub units: SelectorUnits,
    #[serde(default, skip_serializing_if = "is_default")]
    pub based_on: BasedOn,
    #[serde(default, skip_serializing_if = "is_default")]
    pub mode: SelectorMode,
    /// −100 à 100 %.
    #[serde(default = "f100", skip_serializing_if = "is_f100")]
    pub amount: Property<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub shape: SelectorShape,
    /// Adoucissement des bords (forme Square), 0–100 %.
    #[serde(default = "f100", skip_serializing_if = "is_f100")]
    pub smoothness: Property<f64>,
    #[serde(default = "f0", skip_serializing_if = "is_f0")]
    pub ease_high: Property<f64>,
    #[serde(default = "f0", skip_serializing_if = "is_f0")]
    pub ease_low: Property<f64>,
    #[serde(default, skip_serializing_if = "not")]
    pub randomize: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub seed: u32,
}

impl Default for RangeSelector {
    fn default() -> Self {
        Self {
            start: f0(),
            end: f100(),
            offset: f0(),
            units: SelectorUnits::Percentage,
            based_on: BasedOn::Characters,
            mode: SelectorMode::Add,
            amount: f100(),
            shape: SelectorShape::Square,
            smoothness: f100(),
            ease_high: f0(),
            ease_low: f0(),
            randomize: false,
            seed: 0,
        }
    }
}

/// Sélecteur d'un animator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Selector {
    Range(RangeSelector),
}

/// Text Animator AE : chaque propriété présente est un décalage (ou une cible pour Scale,
/// Opacity et les couleurs) appliqué à chaque caractère selon l'influence des sélecteurs.
/// Sans sélecteur, l'influence vaut 100 % partout.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Animator {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selectors: Vec<Selector>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Property<DVec2>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Property<DVec2>>,
    /// Échelle cible en %.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Property<DVec2>>,
    /// Inclinaison en degrés.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew: Option<Property<f64>>,
    /// Axe de l'inclinaison en degrés.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew_axis: Option<Property<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Property<f64>>,
    /// Opacité cible en %.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<Property<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<Property<Color>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_color: Option<Property<Color>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<Property<f64>>,
    /// Interlettrage en millièmes de cadratin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking: Option<Property<f64>>,
    /// Décalage du code du caractère (A→B→C…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char_offset: Option<Property<f64>>,
    /// Flou par caractère en px.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<Property<f64>>,
}

// --- Presets --------------------------------------------------------------------------------

/// Ordre de déclenchement des caractères d'un preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StaggerOrder {
    #[default]
    LeftToRight,
    RightToLeft,
    CenterOut,
    EdgesIn,
    Random,
}

/// Répartition des départs dans le temps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StaggerCurve {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
}

/// Direction d'un balayage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WipeDirection {
    #[default]
    LeftToRight,
    RightToLeft,
    TopToBottom,
    BottomToTop,
}

/// Temps communs à tous les presets (`None` = défaut du preset).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PresetTiming {
    pub start: Option<f64>,
    pub start_beats: Option<f64>,
    pub stagger: Option<f64>,
    pub stagger_beats: Option<f64>,
    pub duration: Option<f64>,
    pub duration_beats: Option<f64>,
    pub order: StaggerOrder,
    pub curve: StaggerCurve,
    pub seed: u32,
}

/// Déclare l'enum des presets : chaque variante est une structure (écrite
/// `Pop(start_beats: 0.5, overshoot: 2.4)` en RON) avec les temps communs, en secondes ou en
/// temps musicaux, puis ses paramètres propres. Tout est optionnel : `None` = défaut du preset.
macro_rules! text_presets {
    ($($(#[$meta:meta])* $variant:ident ($label:literal) { $($(#[$fmeta:meta])* $field:ident : $ty:ty),* $(,)? }),* $(,)?) => {
        /// Preset de texte (`02-texte-et-animators.md` §6), formules exactes de la référence.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        pub enum TextPreset {
            $(
                $(#[$meta])*
                $variant {
                    /// Départ (temps local du calque).
                    #[serde(default, skip_serializing_if = "Option::is_none")]
                    start: Option<f64>,
                    #[serde(default, skip_serializing_if = "Option::is_none")]
                    start_beats: Option<f64>,
                    /// Décalage entre deux caractères successifs.
                    #[serde(default, skip_serializing_if = "Option::is_none")]
                    stagger: Option<f64>,
                    #[serde(default, skip_serializing_if = "Option::is_none")]
                    stagger_beats: Option<f64>,
                    /// Durée de l'animation d'un caractère.
                    #[serde(default, skip_serializing_if = "Option::is_none")]
                    duration: Option<f64>,
                    #[serde(default, skip_serializing_if = "Option::is_none")]
                    duration_beats: Option<f64>,
                    #[serde(default, skip_serializing_if = "is_default")]
                    order: StaggerOrder,
                    #[serde(default, skip_serializing_if = "is_default")]
                    curve: StaggerCurve,
                    /// Graine des choix aléatoires (ordre `Random`, glyphes…).
                    #[serde(default, skip_serializing_if = "is_default")]
                    seed: u32,
                    $($(#[$fmeta])* #[serde(default, skip_serializing_if = "Option::is_none")] $field: Option<$ty>,)*
                },
            )*
        }

        impl TextPreset {
            /// Nom affiché.
            pub fn name(&self) -> &'static str {
                match self {
                    $(TextPreset::$variant { .. } => $label,)*
                }
            }

            /// Temps communs.
            pub fn timing(&self) -> PresetTiming {
                match *self {
                    $(TextPreset::$variant {
                        start, start_beats, stagger, stagger_beats, duration, duration_beats,
                        order, curve, seed, ..
                    } => PresetTiming {
                        start, start_beats, stagger, stagger_beats, duration, duration_beats,
                        order, curve, seed,
                    },)*
                }
            }

            /// Change le départ : en beats si `beats`, sinon en secondes (l'autre unité est effacée).
            pub fn set_start(&mut self, value: f64, beats: bool) {
                match self {
                    $(TextPreset::$variant { start, start_beats, .. } => {
                        *start = (!beats).then_some(value);
                        *start_beats = beats.then_some(value);
                    })*
                }
            }
        }
    };
}

text_presets! {
    /// Lettres qui montent en se défloutant (texte serif de la référence).
    Rise("Rise") {
        /// Distance de montée en cadratins.
        distance: f64,
        /// Flou initial en px.
        blur: f64,
        /// Inclinaison initiale en degrés.
        skew: f64,
        /// Vitesse d'apparition : opacité = min(1, u × fade) (4 dans la référence ; très grand
        /// = apparition immédiate).
        fade: f64,
    },
    /// Échelle 0 → 1 avec dépassement et légère rotation (texte gras).
    Pop("Pop") {
        /// Dépassement de `outBack` (2,4 dans la référence).
        overshoot: f64,
        /// Rotation initiale en degrés.
        rotation: f64,
        /// Alterne le sens de rotation d'un caractère à l'autre (ねえ、).
        alternate: bool,
        /// Décalage vertical initial en cadratins (négatif = vers le haut).
        drop: f64,
    },
    /// Entrée latérale avec flou.
    Slide("Slide") {
        /// −1 = depuis la gauche, 1 = depuis la droite.
        direction: f64,
        /// Distance en cadratins.
        distance: f64,
        blur: f64,
    },
    /// Glyphes aléatoires puis lettre finale, décalages et flash de couleur.
    Glitch("Glitch") {
        glyphs: String,
        color: Color,
        /// Changements de glyphe par temps musical.
        rate: f64,
    },
    /// Apparition instantanée lettre par lettre, avec curseur optionnel.
    Typewriter("Typewriter") {
        cursor: bool,
        cursor_color: Color,
    },
    /// Caractères aléatoires qui se figent un à un sur le texte final.
    Decode("Decode") {
        charset: String,
        rate: f64,
    },
    /// Flash de couleurs puis retour au style du calque (今夜 : orange → bleu → orange → contour).
    ColorFlicker("Color flicker") {
        colors: Vec<Color>,
        /// Durée de chaque couleur, en temps musicaux.
        steps_beats: Vec<f64>,
        /// Montée initiale en cadratins.
        rise: f64,
        /// Échelle de départ (0,6 dans la référence).
        from_scale: f64,
    },
    /// Le remplissage balaie le texte (ずっと : contour puis dégradé). Le contour reste visible.
    FillWipe("Fill wipe") {
        direction: WipeDirection,
    },
    /// Un bloc couvre le texte puis se retire en le révélant (揺れて).
    BlockReveal("Block reveal") {
        color: Color,
        direction: WipeDirection,
        /// Marge du bloc autour du texte en cadratins.
        margin: f64,
    },
    /// Ondulation sinusoïdale continue. `duration` = période.
    Wave("Wave") {
        /// Amplitude en cadratins.
        amplitude: f64,
        /// Déphasage entre caractères, en tours.
        phase: f64,
    },
    /// Le mot « tape » à intervalles réguliers (échelle 1 + intensité → 1).
    KineticHit("Kinetic hit") {
        intensity: f64,
        /// Intervalle entre deux coups.
        every: f64,
        every_beats: f64,
    },
}

/// Animation d'un calque texte : animator AE ou preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TextAnimator {
    Animator(Animator),
    Preset(TextPreset),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FormatError, from_ron_str, to_ron_string};

    fn parse_layer(ron: &str) -> Result<TextLayer, FormatError> {
        let doc = format!(
            "(version: 1, comps: {{ \"m\": (name: \"m\", size: (10, 10), fps: (30, 1), duration: 1.0, \
             bg: \"#FFFFFF\", layers: [(name: \"t\", kind: Text({ron}))]) }})"
        );
        let p = from_ron_str(&doc)?;
        match &p.comps["m"].layers[0].kind {
            crate::LayerKind::Text(t) => Ok((**t).clone()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn doc_example_parses() {
        // Exemple de `docs/engine/format-projet.md`.
        let t = parse_layer(
            r##"(text: "ねえ、", font: "Dela Gothic One", size: 190.0, fill: "#111113",
                animators: [ Preset(Pop(start_beats: 0.5, stagger_beats: 0.25, overshoot: 2.4)) ])"##,
        )
        .unwrap();
        assert_eq!(
            t.fill,
            Some(Property::Static(Color::from_hex("#111113").unwrap()))
        );
        let TextAnimator::Preset(p) = &t.animators[0] else {
            panic!()
        };
        let TextPreset::Pop { overshoot, .. } = p else {
            panic!()
        };
        assert_eq!(*overshoot, Some(2.4));
        let timing = p.timing();
        assert_eq!(
            (
                timing.start_beats,
                timing.stagger_beats,
                timing.duration_beats
            ),
            (Some(0.5), Some(0.25), None)
        );
        assert_eq!(p.name(), "Pop");
    }

    #[test]
    fn defaults_and_outline_text() {
        let t = parse_layer(r#"(text: "今夜", font: "Zen Kaku Gothic New", size: 230.0)"#).unwrap();
        assert_eq!(t.fill, Some(Property::Static(Color::BLACK)));
        assert_eq!(
            (t.weight, t.align, t.vertical),
            (400.0, TextAlign::Left, false)
        );
        let o = parse_layer(
            r##"(text: "今夜", font: "Zen Kaku Gothic New", weight: 900.0, size: 230.0, fill: None,
                stroke: (color: "#111113", width: 3.0))"##,
        )
        .unwrap();
        assert_eq!(o.fill, None);
        assert!(o.stroke.unwrap().over_fill);
    }

    #[test]
    fn animator_with_range_selector() {
        let t = parse_layer(
            r#"(text: "abc", font: "Inter", size: 10.0, animators: [Animator((
                selectors: [Range((offset: Animated([(t: 0.0, v: -100.0), (t: 1.0, v: 100.0)]),
                                   shape: RampUp, ease_low: 100.0, based_on: Words))],
                opacity: 0.0, position: (0.0, 50.0), blur: 10.0))])"#,
        )
        .unwrap();
        let TextAnimator::Animator(a) = &t.animators[0] else {
            panic!()
        };
        let Selector::Range(r) = &a.selectors[0];
        assert_eq!(
            (r.shape, r.based_on, r.mode),
            (SelectorShape::RampUp, BasedOn::Words, SelectorMode::Add)
        );
        assert_eq!(r.end, f100());
        assert!(r.offset.is_animated());
        assert_eq!(a.opacity, Some(f0()));
        assert_eq!(a.scale, None);
    }

    #[test]
    fn preset_start_switches_unit() {
        let mut p = TextPreset::Rise {
            start: Some(0.5),
            start_beats: None,
            stagger: None,
            stagger_beats: None,
            duration: None,
            duration_beats: None,
            order: StaggerOrder::default(),
            curve: StaggerCurve::default(),
            seed: 0,
            distance: None,
            blur: None,
            skew: None,
            fade: None,
        };
        p.set_start(2.0, true);
        assert_eq!(
            (p.timing().start, p.timing().start_beats),
            (None, Some(2.0))
        );
        p.set_start(1.25, false);
        assert_eq!(
            (p.timing().start, p.timing().start_beats),
            (Some(1.25), None)
        );
    }

    #[test]
    fn text_layer_roundtrip_omits_defaults() {
        let mut t = TextLayer::new("ずっと", "Zen Kaku Gothic New", 230.0);
        t.weight = 900.0;
        t.gradient = Some(TextGradient {
            stops: Property::Static(Gradient::new(vec![
                (0.0, Color::WHITE),
                (1.0, Color::BLACK),
            ])),
            angle: 180.0,
            per_char: true,
        });
        t.animators.push(TextAnimator::Preset(TextPreset::FillWipe {
            start: None,
            start_beats: Some(0.5),
            stagger: None,
            stagger_beats: None,
            duration: None,
            duration_beats: Some(1.25),
            order: StaggerOrder::LeftToRight,
            curve: StaggerCurve::Linear,
            seed: 0,
            direction: None,
        }));
        let mut c = crate::Composition::new("m", (10, 10), crate::FrameRate::FPS_30, 1.0);
        c.layers
            .push(crate::Layer::new("t", crate::LayerKind::Text(Box::new(t))));
        let p = crate::Project::new().with_comp("m", c);
        let s = to_ron_string(&p).unwrap();
        assert!(
            !s.contains("align") && !s.contains("per_char") && !s.contains("angle"),
            "{s}"
        );
        assert!(s.contains("FillWipe(\n"), "{s}");
        assert_eq!(from_ron_str(&s).unwrap(), p);
    }
}
