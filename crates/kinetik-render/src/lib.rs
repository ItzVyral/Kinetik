//! Rendu : construction de la scène Vello, 2,5D, effets, motion blur.
//!
//! Le rendu est une fonction pure `render(project, comp, t) -> Image`.

/// Nom de la crate (sert de test de fumée pour le workspace).
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(super::CRATE_NAME, "kinetik-render");
    }
}
