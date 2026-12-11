//! Projet : conteneur de compositions et d'assets (`docs/engine/format-projet.md`).

use crate::{Composition, PROJECT_FORMAT_VERSION};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Média référencé par le projet (chemin relatif + empreinte pour la relocalisation).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Asset {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Taille en pixels d'un métrage (vidéo, image) : boîte de ses calques pour les effets, les
    /// caches et la sélection. Absente : taille de la comp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<(u32, u32)>,
    /// Durée d'une vidéo (s) ; absente pour une image fixe ou un son.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// Points d'entrée et de sortie posés dans la bibliothèque (s du média) : la partie du clip
    /// utilisée quand on le glisse dans une composition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marks: Option<(f64, f64)>,
    /// Nom affiché dans la bibliothèque (plans découpés d'un même fichier…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Projet Kinetik. Les maps sont ordonnées (`BTreeMap`) pour une écriture déterministe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assets: BTreeMap<String, Asset>,
    pub comps: BTreeMap<String, Composition>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: PROJECT_FORMAT_VERSION,
            assets: BTreeMap::new(),
            comps: BTreeMap::new(),
        }
    }
}

impl Project {
    /// Projet vide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ajoute (ou remplace) une composition.
    pub fn with_comp(mut self, id: impl Into<String>, comp: Composition) -> Self {
        self.comps.insert(id.into(), comp);
        self
    }

    pub fn comp(&self, id: &str) -> Option<&Composition> {
        self.comps.get(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FrameRate;

    #[test]
    fn project_basics() {
        let p = Project::new().with_comp(
            "main",
            Composition::new("Main", (1920, 1080), FrameRate::FPS_30, 5.0),
        );
        assert_eq!(p.version, PROJECT_FORMAT_VERSION);
        assert_eq!(p.comp("main").map(|c| c.size), Some((1920, 1080)));
        assert!(p.comp("other").is_none());
    }
}
