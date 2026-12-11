//! Entrées/sorties : fichiers de projet `.kinetik` (RON), import SVG et Lottie (phase 8).
//!
//! Le format lui-même (chaînes ↔ projet) est dans `kinetik-core::format` ; cette crate ne fait
//! que l'accès disque.

pub mod media;
pub mod svg;

pub use svg::{SvgError, import_svg};

use kinetik_core::{FormatError, Layer, LayerKind, Project, from_ron_str, to_ron_string};
use std::fmt;
use std::path::{Path, PathBuf};

/// Extension des fichiers de projet.
pub const PROJECT_EXTENSION: &str = "kinetik";

/// Erreur de lecture ou d'écriture d'un fichier projet.
#[derive(Debug)]
pub enum IoError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Format {
        path: PathBuf,
        source: Box<FormatError>,
    },
}

impl fmt::Display for IoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IoError::Io { path, source } => write!(f, "{} : {source}", path.display()),
            IoError::Format { path, source } => write!(f, "{} : {source}", path.display()),
        }
    }
}

impl std::error::Error for IoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            IoError::Io { source, .. } => Some(source),
            IoError::Format { source, .. } => Some(source.as_ref()),
        }
    }
}

/// Calque de forme d'un fichier SVG, nommé d'après le fichier (coordonnées du SVG = repère du
/// calque).
pub fn svg_layer(path: impl AsRef<Path>) -> Result<Layer, Box<dyn std::error::Error>> {
    let path = path.as_ref();
    let data = std::fs::read(path)?;
    let (shape, _) = import_svg(&data)?;
    let name = path
        .file_stem()
        .map_or_else(|| "SVG".into(), |s| s.to_string_lossy().into_owned());
    Ok(Layer::new(name, LayerKind::Shape(shape)))
}

/// Charge un projet `.kinetik`.
pub fn load_project(path: impl AsRef<Path>) -> Result<Project, IoError> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path).map_err(|source| IoError::Io {
        path: path.to_owned(),
        source,
    })?;
    from_ron_str(&text).map_err(|source| IoError::Format {
        path: path.to_owned(),
        source: Box::new(source),
    })
}

/// Enregistre un projet de façon **atomique** (écriture dans un fichier temporaire voisin puis
/// renommage) : un plantage pendant l'écriture ne corrompt jamais le fichier existant.
pub fn save_project(path: impl AsRef<Path>, project: &Project) -> Result<(), IoError> {
    let path = path.as_ref();
    let text = to_ron_string(project).map_err(|source| IoError::Format {
        path: path.to_owned(),
        source: Box::new(source),
    })?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let io = |source| IoError::Io {
        path: path.to_owned(),
        source,
    };
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetik_core::{Composition, FrameRate};

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kinetik-io-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_then_load() {
        let dir = tmp_dir("rt");
        let path = dir.join("p.kinetik");
        let p = Project::new().with_comp(
            "main",
            Composition::new("m", (10, 10), FrameRate::FPS_30, 1.0),
        );
        save_project(&path, &p).unwrap();
        assert_eq!(load_project(&path).unwrap(), p);
        assert!(!dir.join("p.kinetik.tmp").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn errors_name_the_file() {
        let missing = load_project("/nonexistent/x.kinetik").unwrap_err();
        assert!(missing.to_string().starts_with("/nonexistent/x.kinetik"));
        let dir = tmp_dir("bad");
        let path = dir.join("bad.kinetik");
        std::fs::write(&path, "(version: 1, comps: {").unwrap();
        let err = load_project(&path).unwrap_err();
        assert!(matches!(err, IoError::Format { .. }), "{err}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn example_projects_load() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for entry in std::fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == PROJECT_EXTENSION) {
                load_project(&path).unwrap_or_else(|e| panic!("{e}"));
            }
        }
    }
}
