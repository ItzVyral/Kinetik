//! Format texte `.kinetik` (RON), cf. `docs/engine/format-projet.md`.
//!
//! Ce module convertit chaînes ↔ [`Project`] ; la lecture/écriture de fichiers est dans
//! `kinetik-io` (cette crate reste sans I/O). L'écriture est **canonique** : un projet relu puis
//! réécrit donne exactement le même texte.

use crate::{PROJECT_FORMAT_VERSION, Project};
use std::fmt;

/// Erreur de lecture ou d'écriture d'un projet.
#[derive(Debug)]
pub enum FormatError {
    /// Syntaxe ou structure RON invalide (avec position).
    Parse(ron::error::SpannedError),
    /// Échec de sérialisation.
    Write(ron::Error),
    /// Fichier produit par une version plus récente de Kinetik.
    UnsupportedVersion { found: u32, supported: u32 },
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatError::Parse(e) => write!(f, "projet invalide : {e}"),
            FormatError::Write(e) => write!(f, "écriture du projet impossible : {e}"),
            FormatError::UnsupportedVersion { found, supported } => write!(
                f,
                "projet en version {found}, cette version de Kinetik lit jusqu'à la version {supported}"
            ),
        }
    }
}

impl std::error::Error for FormatError {}

fn pretty() -> ron::ser::PrettyConfig {
    ron::ser::PrettyConfig::new()
        .indentor("  ".to_owned())
        .new_line("\n".to_owned())
        .separate_tuple_members(false)
        .enumerate_arrays(false)
        .struct_names(false)
}

/// Options RON communes : `implicit_some` permet d'écrire `in_beats: 0.0` au lieu de
/// `in_beats: Some(0.0)` (forme de `docs/engine/format-projet.md`) ; `Some(…)` reste accepté.
fn options() -> ron::Options {
    ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
}

/// Écrit un projet en RON canonique (avec saut de ligne final).
pub fn to_ron_string(project: &Project) -> Result<String, FormatError> {
    let mut s = options()
        .to_string_pretty(project, pretty())
        .map_err(FormatError::Write)?;
    s.push('\n');
    Ok(s)
}

/// Lit un projet RON, en appliquant les migrations de version.
pub fn from_ron_str(s: &str) -> Result<Project, FormatError> {
    let project: Project = options().from_str(s).map_err(FormatError::Parse)?;
    migrate(project)
}

/// Migrations automatiques à l'ouverture (aucune pour l'instant : version 1).
fn migrate(project: Project) -> Result<Project, FormatError> {
    if project.version > PROJECT_FORMAT_VERSION {
        return Err(FormatError::UnsupportedVersion {
            found: project.version,
            supported: PROJECT_FORMAT_VERSION,
        });
    }
    Ok(Project {
        version: PROJECT_FORMAT_VERSION,
        ..project
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Color, Composition, Ease, EasingFn, FrameRate, Keyframe, Layer, LayerKind, Property,
        SolidLayer, Tempo, Transform,
    };
    use glam::DVec2;

    /// Projet canonique couvrant tous les types de la phase 1.
    const MINIMAL: &str = include_str!("../../../examples/minimal.kinetik");

    #[test]
    fn example_file_roundtrip_is_identical() {
        let project = from_ron_str(MINIMAL).unwrap();
        assert_eq!(to_ron_string(&project).unwrap(), MINIMAL);
    }

    #[test]
    fn example_file_content() {
        let p = from_ron_str(MINIMAL).unwrap();
        let c = p.comp("main").unwrap();
        assert_eq!(c.tempo, Some(Tempo::new(117.0, 0.0, 4)));
        assert_eq!(c.layers.len(), 4);
        assert_eq!(c.bg, Color::from_hex("#EFEEF1").unwrap());
        assert_eq!(c.audio.as_ref().map(|a| a.start_in_file), Some(74.04));
        let rot = c.layers[1].transform.rotation.keys();
        assert_eq!(rot[1].ease_out, Ease::Hold);
        assert_eq!(
            c.layers[0].transform.position.keys()[0].ease_out,
            Ease::Named(EasingFn::OutExpo)
        );
        assert!(!c.layers[3].switches.visible);
    }

    #[test]
    fn programmatic_roundtrip_is_lossless() {
        let mut comp = Composition::new("c", (1080, 1920), FrameRate::NTSC_30, 12.0);
        comp.bg = Color::linear(0.123_456_7, 0.5, 1e-5, 0.75); // non représentable en hex
        let mut l = Layer::new(
            "s",
            LayerKind::Solid(SolidLayer {
                color: Color::WHITE,
                size: Some((10, 20)),
            }),
        );
        l.transform = Transform {
            position: Property::Animated(vec![
                Keyframe::at(0.0, DVec2::new(0.1, -0.2)).ease(Ease::easy_ease()),
                Keyframe::at_beats(3.0, DVec2::new(1e6, 1.0 / 3.0)),
            ]),
            ..Transform::default()
        };
        comp.layers.push(l);
        let p = Project::new().with_comp("c", comp);
        let text = to_ron_string(&p).unwrap();
        let back = from_ron_str(&text).unwrap();
        assert_eq!(back, p); // égalité bit à bit des flottants
        assert_eq!(to_ron_string(&back).unwrap(), text);
    }

    #[test]
    fn defaults_are_omitted() {
        let mut comp = Composition::new("c", (100, 100), FrameRate::FPS_30, 1.0);
        comp.layers.push(Layer::new("n", LayerKind::Null));
        let text = to_ron_string(&Project::new().with_comp("c", comp)).unwrap();
        for absent in [
            "transform",
            "stretch",
            "blend",
            "switches",
            "motion_blur",
            "tempo",
            "markers",
            "assets",
        ] {
            assert!(
                !text.contains(absent),
                "« {absent} » ne devrait pas être écrit :\n{text}"
            );
        }
    }

    #[test]
    fn explicit_some_is_accepted() {
        // Forme de docs/engine/format-projet.md : `tempo: Some((…))`.
        let src = r##"(
            version: 1,
            comps: { "main": (
                name: "m", size: (1920, 1080), fps: (30, 1), duration: 20.513, bg: "#EFEEF1",
                tempo: Some((bpm: 117.0, offset: 0.0, beats_per_bar: 4)),
                audio: Some((asset: "night_dancer", start_in_file: 74.040, fade_out: 1.6)),
                layers: [(
                    name: "ねえ、",
                    kind: Text((text: "ねえ、", font: "Dela Gothic One", size: 190.0, fill: "#111113")),
                    transform: ( position: Static((1100.0, 120.0)) ),
                    in_beats: 0.0, out_beats: 9.25,
                )],
            )},
        )"##;
        let p = from_ron_str(src).unwrap();
        let c = p.comp("main").unwrap();
        assert_eq!(c.tempo.map(|t| t.bpm), Some(117.0));
        assert_eq!(c.layers[0].out_beats, Some(9.25));
        assert_eq!(
            c.layers[0].transform.position,
            Property::Static(DVec2::new(1100.0, 120.0))
        );
    }

    #[test]
    fn static_values_are_written_bare_and_read_both_ways() {
        let mut comp = Composition::new("c", (10, 10), FrameRate::FPS_30, 1.0);
        comp.layers.push(
            Layer::new("n", LayerKind::Null).with_transform(Transform::at(DVec2::new(1.5, 2.0))),
        );
        let text = to_ron_string(&Project::new().with_comp("c", comp)).unwrap();
        assert!(text.contains("position: (1.5, 2.0)"), "{text}");
        let tagged = text.replace("position: (1.5, 2.0)", "position: Static((1.5, 2.0))");
        assert_eq!(from_ron_str(&tagged).unwrap(), from_ron_str(&text).unwrap());
    }

    #[test]
    fn doc_zigzag_layer_parses() {
        // Calque « zigzag » de docs/engine/format-projet.md, tel quel.
        let src = r##"(version: 1, comps: { "main": (
            name: "m", size: (1920, 1080), fps: (30, 1), duration: 20.513, bg: "#EFEEF1",
            tempo: Some((bpm: 117.0, offset: 0.0, beats_per_bar: 4)),
            layers: [(
              name: "zigzag", kind: Shape((
                groups: [ ( items: [
                  Path(points: "M20 40 C 140 10, 300 0, 330 30 C 350 60, 60 100, 40 130 C 20 160, 320 120, 340 150"),
                  Stroke(color: "#FF7300", width: 44.0, cap: Round, join: Round),
                  TrimPaths(end: Animated([ (t_beats: 5.0, v: 0.0, ease_out: Named(InOutCubic)), (t_beats: 5.7, v: 100.0) ])),
                ]) ],
              )),
              in_beats: 0.0, out_beats: 9.25,
            )],
        )})"##;
        let p = from_ron_str(src).unwrap();
        let LayerKind::Shape(shape) = &p.comp("main").unwrap().layers[0].kind else {
            panic!()
        };
        let items = &shape.groups[0].items;
        assert_eq!(items.len(), 3);
        assert!(
            matches!(&items[0], crate::ShapeItem::Path { path: Property::Static(path) } if path.len() == 4)
        );
        assert!(matches!(
            &items[1],
            crate::ShapeItem::Stroke {
                cap: crate::LineCap::Round,
                ..
            }
        ));
        assert!(
            matches!(&items[2], crate::ShapeItem::TrimPaths { end: Property::Animated(k), .. } if k.len() == 2)
        );
    }

    #[test]
    fn newer_versions_are_rejected() {
        let src = "(version: 99, comps: {})";
        assert!(matches!(
            from_ron_str(src),
            Err(FormatError::UnsupportedVersion {
                found: 99,
                supported: PROJECT_FORMAT_VERSION
            })
        ));
    }

    #[test]
    fn syntax_errors_carry_a_position() {
        let err = from_ron_str("(version: 1, comps: {\n  \"a\": (name: )\n})").unwrap_err();
        let FormatError::Parse(e) = &err else {
            panic!("{err}")
        };
        assert_eq!(e.span.start.line, 2);
        assert!(err.to_string().starts_with("projet invalide"));
    }

    #[test]
    fn invalid_hex_color_is_an_error() {
        let src = r##"(version: 1, comps: { "a": (name: "a", size: (1, 1), fps: (30, 1), duration: 1.0, bg: "#XYZ") })"##;
        assert!(from_ron_str(src).is_err());
    }
}
