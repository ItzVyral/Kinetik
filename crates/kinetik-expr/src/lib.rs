//! Expressions JavaScript (QuickJS) : API compatible After Effects, plus `beat`, `onBeat()`, `audio.amp()`.

/// Nom de la crate (sert de test de fumée pour le workspace).
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(super::CRATE_NAME, "kinetik-expr");
    }
}
