//! Mise en page typographique (Parley/fontique), conversion glyphes → chemins, presets de texte.

/// Nom de la crate (sert de test de fumée pour le workspace).
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(super::CRATE_NAME, "kinetik-text");
    }
}
