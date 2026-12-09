//! Modèle de données pur de Kinetik : projets, compositions, calques, propriétés et keyframes.
//!
//! Cette crate n'a **aucune** dépendance GPU, UI ou I/O (cf. `CLAUDE.md`).

/// Version du format de projet `.kinetik` produit par cette version du moteur.
pub const PROJECT_FORMAT_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_version_is_set() {
        assert!(PROJECT_FORMAT_VERSION >= 1);
    }
}
