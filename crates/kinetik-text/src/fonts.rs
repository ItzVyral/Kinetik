//! Base de polices : polices livrées (`assets/fonts`, prioritaires) + polices système (repli),
//! cache des contours de glyphes.
//!
//! Déterminisme : une famille livrée avec Kinetik est toujours prise dans `assets/fonts`, même si
//! une version différente est installée sur le système, et les replis pour le japonais pointent
//! vers les polices livrées. Le rendu ne dépend donc pas de la machine pour les polices livrées.

use kurbo::BezPath;
use parley::fontique::{
    Blob, Collection, CollectionOptions, FallbackKey, FamilyId, GenericFamily, Language, Script,
    SourceCache,
};
use parley::{FontContext, LayoutContext};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{GlyphId, MetadataProvider};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Instance de fonte utilisée par une mise en page : données partagées, index dans une
/// collection et coordonnées de variation normalisées (fontes variables).
#[derive(Clone)]
pub struct FontInstance {
    pub data: Blob<u8>,
    pub index: u32,
    /// Coordonnées normalisées (F2Dot14 brut).
    pub coords: Vec<i16>,
    /// Unités par cadratin.
    pub upem: f64,
}

impl fmt::Debug for FontInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "FontInstance(blob {}, index {}, {} axes)",
            self.data.id(),
            self.index,
            self.coords.len()
        )
    }
}

impl PartialEq for FontInstance {
    fn eq(&self, other: &Self) -> bool {
        self.data.id() == other.data.id()
            && self.index == other.index
            && self.coords == other.coords
    }
}

impl FontInstance {
    pub(crate) fn new(data: Blob<u8>, index: u32, coords: &[i16]) -> Option<Self> {
        let font = skrifa::FontRef::from_index(data.as_ref(), index).ok()?;
        let upem = f64::from(
            font.metrics(Size::unscaled(), LocationRef::default())
                .units_per_em,
        );
        Some(Self {
            data,
            index,
            coords: coords.to_vec(),
            upem,
        })
    }

    fn key(&self, glyph: u32) -> GlyphKey {
        GlyphKey {
            blob: self.data.id(),
            index: self.index,
            coords: self.coords.clone(),
            glyph,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct GlyphKey {
    blob: u64,
    index: u32,
    coords: Vec<i16>,
    glyph: u32,
}

/// Erreur de chargement de polices.
#[derive(Debug)]
pub struct FontError(pub String);

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FontError {}

/// Familles livrées utilisées comme replis pour le japonais et le latin.
const JA_SANS: &str = "Zen Kaku Gothic New";
const JA_SERIF: &str = "Shippori Mincho";
/// Repli des symboles (blocs, formes géométriques : glyphes du Glitch).
const SYMBOLS: &str = "Noto Sans Mono";
const LATIN_SANS: &str = "Inter";
const LATIN_SERIF: &str = "Bodoni Moda";

/// Dossiers où chercher les polices livrées, dans l'ordre : `KINETIK_FONT_DIR`, installation
/// (`<préfixe>/share/kinetik/fonts` à côté de l'exécutable, puis `/usr/share/kinetik/fonts`),
/// sources du dépôt (cherchées au-dessus de l'exécutable).
pub fn bundled_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("KINETIK_FONT_DIR") {
        dirs.push(PathBuf::from(d));
    }
    if let Some(prefix) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent()?.parent().map(Path::to_path_buf))
    {
        dirs.push(prefix.join("share/kinetik/fonts"));
    }
    dirs.push(PathBuf::from("/usr/share/kinetik/fonts"));
    // Dépôt : `assets/fonts` d'un dossier parent de l'exécutable (`target/release/kinetik`),
    // sans chemin de compilation codé en dur (un paquet ne doit pas référencer `$srcdir`).
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1) {
            let fonts = dir.join("assets/fonts");
            if fonts.is_dir() {
                dirs.push(fonts);
                break;
            }
        }
    }
    #[cfg(debug_assertions)]
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"));
    dirs
}

/// Base de polices et contextes de mise en page Parley.
pub struct FontDb {
    pub(crate) fcx: FontContext,
    pub(crate) lcx: LayoutContext<()>,
    outlines: HashMap<GlyphKey, Option<Arc<BezPath>>>,
    bundled_families: Vec<String>,
}

impl fmt::Debug for FontDb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FontDb")
            .field("bundled", &self.bundled_families)
            .finish_non_exhaustive()
    }
}

impl FontDb {
    /// Polices livrées + polices système en repli.
    pub fn new() -> Result<Self, FontError> {
        Self::with_options(true)
    }

    /// Polices livrées uniquement (rendu identique sur toutes les machines : golden tests).
    pub fn bundled_only() -> Result<Self, FontError> {
        Self::with_options(false)
    }

    fn with_options(system_fonts: bool) -> Result<Self, FontError> {
        let collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts,
        });
        let mut db = Self {
            fcx: FontContext {
                collection,
                source_cache: SourceCache::default(),
            },
            lcx: LayoutContext::new(),
            outlines: HashMap::new(),
            bundled_families: Vec::new(),
        };
        let dir = bundled_font_dirs()
            .into_iter()
            .find(|d| d.is_dir())
            .ok_or_else(|| FontError("dossier des polices livrées introuvable (assets/fonts) ; définir KINETIK_FONT_DIR".into()))?;
        db.load_dir(&dir)?;
        db.configure_fallbacks();
        Ok(db)
    }

    /// Copie indépendante pour un autre fil de rendu : mêmes polices (données partagées, sans
    /// relire le disque), caches de mise en page et de contours vides.
    pub fn fork(&self) -> Self {
        Self {
            fcx: FontContext {
                collection: self.fcx.collection.clone(),
                source_cache: SourceCache::default(),
            },
            lcx: LayoutContext::new(),
            outlines: HashMap::new(),
            bundled_families: self.bundled_families.clone(),
        }
    }

    /// Enregistre toutes les polices `.ttf`/`.otf`/`.ttc` d'un dossier (récursivement).
    pub fn load_dir(&mut self, dir: &Path) -> Result<usize, FontError> {
        let mut files = Vec::new();
        collect_font_files(dir, &mut files)
            .map_err(|e| FontError(format!("{} : {e}", dir.display())))?;
        files.sort(); // ordre d'enregistrement déterministe
        for path in &files {
            let bytes =
                std::fs::read(path).map_err(|e| FontError(format!("{} : {e}", path.display())))?;
            for (id, _) in self
                .fcx
                .collection
                .register_fonts(Blob::new(Arc::new(bytes)), None)
            {
                if let Some(name) = self.fcx.collection.family_name(id) {
                    if !self.bundled_families.iter().any(|n| n == name) {
                        self.bundled_families.push(name.to_owned());
                    }
                }
            }
        }
        Ok(files.len())
    }

    fn family(&mut self, name: &str) -> Option<FamilyId> {
        self.fcx.collection.family_id(name)
    }

    fn configure_fallbacks(&mut self) {
        let sans: Vec<FamilyId> = [LATIN_SANS, JA_SANS]
            .iter()
            .filter_map(|n| self.family(n))
            .collect();
        let serif: Vec<FamilyId> = [LATIN_SERIF, JA_SERIF]
            .iter()
            .filter_map(|n| self.family(n))
            .collect();
        let ja: Vec<FamilyId> = [JA_SANS, JA_SERIF]
            .iter()
            .filter_map(|n| self.family(n))
            .collect();
        if !sans.is_empty() {
            self.fcx
                .collection
                .set_generic_families(GenericFamily::SansSerif, sans.iter().copied());
            self.fcx
                .collection
                .set_generic_families(GenericFamily::SystemUi, sans.iter().copied());
        }
        if !serif.is_empty() {
            self.fcx
                .collection
                .set_generic_families(GenericFamily::Serif, serif.iter().copied());
        }
        // Repli japonais (et CJK sans langue précisée) vers les polices livrées.
        let japanese = Language::parse("ja").ok();
        if !ja.is_empty() {
            for script in [*b"Hira", *b"Kana", *b"Hani", *b"Zyyy"] {
                for lang in [japanese.as_ref(), None] {
                    let key = FallbackKey::new(Script::from_bytes(script), lang);
                    self.fcx
                        .collection
                        .append_fallbacks(key, ja.iter().copied());
                }
            }
        }
        // Puis symboles courants (script Zyyy), quelle que soit la langue.
        if let Some(symbols) = self.family(SYMBOLS) {
            // Les symboles isolés héritent du script du texte voisin (ou d'aucun) : repli sur
            // tous les scripts que Kinetik met en page.
            let scripts = [
                *b"Zyyy", *b"Zzzz", *b"Zinh", *b"Latn", *b"Hira", *b"Kana", *b"Hani",
            ];
            for (script, lang) in scripts
                .iter()
                .flat_map(|s| [(*s, japanese.as_ref()), (*s, None)])
            {
                let key = FallbackKey::new(Script::from_bytes(script), lang);
                self.fcx
                    .collection
                    .append_fallbacks(key, std::iter::once(symbols));
            }
        }
    }

    /// Familles livrées avec Kinetik.
    pub fn bundled_families(&self) -> &[String] {
        &self.bundled_families
    }

    /// La famille est-elle disponible (livrée ou système) ?
    pub fn has_family(&mut self, name: &str) -> bool {
        self.family(name).is_some()
    }

    /// Contour d'un glyphe en **unités de fonte**, axe y vers le bas (espace de Kinetik). `None`
    /// si le glyphe n'a pas de contour (espace) ou ne peut être lu.
    pub fn glyph_outline(&mut self, font: &FontInstance, glyph: u32) -> Option<Arc<BezPath>> {
        let key = font.key(glyph);
        if let Some(p) = self.outlines.get(&key) {
            return p.clone();
        }
        let path = draw_outline(font, glyph).map(Arc::new);
        self.outlines.insert(key, path.clone());
        path
    }
}

fn collect_font_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_font_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "ttf" | "otf" | "ttc" | "otc"
            )
        }) {
            out.push(path);
        }
    }
    Ok(())
}

/// Stylo skrifa → `BezPath`, en inversant l'axe y (fontes : y vers le haut).
struct Pen(BezPath);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), -f64::from(y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), -f64::from(y)));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(
            (f64::from(cx), -f64::from(cy)),
            (f64::from(x), -f64::from(y)),
        );
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.curve_to(
            (f64::from(ax), -f64::from(ay)),
            (f64::from(bx), -f64::from(by)),
            (f64::from(x), -f64::from(y)),
        );
    }
    fn close(&mut self) {
        self.0.close_path();
    }
}

fn draw_outline(font: &FontInstance, glyph: u32) -> Option<BezPath> {
    let f = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let outlines = f.outline_glyphs();
    let g = outlines.get(GlyphId::new(glyph))?;
    let mut pen = Pen(BezPath::new());
    let coords: Vec<NormalizedCoord> = font
        .coords
        .iter()
        .map(|c| NormalizedCoord::from_bits(*c))
        .collect();
    let location = LocationRef::new(&coords);
    g.draw(DrawSettings::unhinted(Size::unscaled(), location), &mut pen)
        .ok()?;
    (!pen.0.elements().is_empty()).then_some(pen.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_fonts_are_registered() {
        let mut db = FontDb::bundled_only().unwrap();
        for name in [
            "Shippori Mincho",
            "Dela Gothic One",
            "Zen Kaku Gothic New",
            "Bodoni Moda",
            "Inter",
            "Archivo Black",
        ] {
            assert!(
                db.has_family(name),
                "{name} absente ; livrées : {:?}",
                db.bundled_families()
            );
        }
        assert!(!db.has_family("Police Inexistante"));
    }
}
