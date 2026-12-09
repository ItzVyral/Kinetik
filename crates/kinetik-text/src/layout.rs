//! Mise en page d'un calque texte en **caractères** (grappes de graphèmes) positionnés, chacun
//! avec ses glyphes : c'est l'unité des text animators.
//!
//! - Horizontal : Parley (mise en forme HarfRust, crénage, repli de polices, retour à la ligne).
//!   Ligatures désactivées pour que chaque caractère reste animable séparément, comme AE.
//! - Vertical (`vertical-rl`) : les polices sont choisies par Parley, puis chaque colonne est
//!   remise en forme par HarfRust en direction verticale (formes verticales `vert`/`vrt2`,
//!   métriques `vmtx`/`VORG`). Le latin reste droit (`text-orientation: upright`).

use crate::fonts::{FontDb, FontInstance};
use glam::DVec2;
use kinetik_core::TextAlign;
use kurbo::Rect;
use parley::{
    Alignment, AlignmentOptions, FontFamily, FontFeatures, FontStyle, FontWeight, Layout,
    LineHeight, PositionedLayoutItem, StyleProperty,
};
use std::borrow::Cow;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// Interligne automatique (AE) : 120 % du corps.
pub const AUTO_LEADING: f64 = 1.2;

/// Style de mise en page (valeurs déjà évaluées à l'instant t).
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle<'a> {
    pub text: &'a str,
    pub font: &'a str,
    pub weight: f64,
    pub italic: bool,
    /// Corps en px.
    pub size: f64,
    /// Interlettrage en millièmes de cadratin.
    pub tracking: f64,
    /// Interligne (ou pas entre colonnes en vertical) en px ; `None` = automatique.
    pub leading: Option<f64>,
    pub align: TextAlign,
    pub vertical: bool,
    pub box_size: Option<DVec2>,
}

impl<'a> TextStyle<'a> {
    /// Style par défaut : texte ponctuel horizontal, aligné à gauche.
    pub fn new(text: &'a str, font: &'a str, size: f64) -> Self {
        Self {
            text,
            font,
            weight: 400.0,
            italic: false,
            size,
            tracking: 0.0,
            leading: None,
            align: TextAlign::Left,
            vertical: false,
            box_size: None,
        }
    }

    fn line_pitch(&self) -> f64 {
        self.leading.unwrap_or(self.size * AUTO_LEADING)
    }
}

/// Glyphe placé, relativement à l'origine de son caractère (px).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedGlyph {
    pub font: Arc<FontInstance>,
    pub id: u32,
    pub offset: DVec2,
}

impl PlacedGlyph {
    /// Facteur d'échelle unités de fonte → px pour un corps donné.
    pub fn scale(&self, size: f64) -> f64 {
        size / self.font.upem
    }
}

/// Caractère (grappe de graphèmes) mis en page.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidChar {
    pub text: String,
    /// Origine : point de chasse sur la ligne de base (horizontal) ou centre de colonne en haut
    /// du caractère (vertical), dans l'espace du calque.
    pub origin: DVec2,
    /// Chasse (horizontale ou verticale) en px, interlettrage compris.
    pub advance: f64,
    /// Boîte du caractère (boîte en ligne CSS : chasse × hauteur de ligne).
    pub bounds: Rect,
    /// Ligne (ou colonne) et mot, comptés depuis 0.
    pub line: usize,
    pub word: usize,
    pub is_space: bool,
    pub glyphs: Vec<PlacedGlyph>,
}

/// Résultat de la mise en page.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLayout {
    pub chars: Vec<LaidChar>,
    /// Corps en px (échelle des glyphes).
    pub size: f64,
    pub vertical: bool,
    pub lines: usize,
    /// Caractères sans glyphe dans aucune police (« tofu »), sans doublon.
    pub missing: Vec<char>,
}

impl TextLayout {
    /// Boîte englobant les boîtes de tous les caractères (vide : rectangle nul à l'origine).
    pub fn bounds(&self) -> Rect {
        self.chars
            .iter()
            .map(|c| c.bounds)
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::ZERO)
    }

    /// Nombre de mots.
    pub fn words(&self) -> usize {
        self.chars
            .iter()
            .filter(|c| !c.is_space)
            .map(|c| c.word + 1)
            .max()
            .unwrap_or(0)
    }
}

/// Grappes de graphèmes : (octet de début, texte).
fn graphemes(text: &str) -> Vec<(usize, &str)> {
    text.grapheme_indices(true).collect()
}

fn grapheme_at(starts: &[(usize, &str)], byte: usize) -> usize {
    starts
        .partition_point(|(s, _)| *s <= byte)
        .saturating_sub(1)
}

fn is_space(g: &str) -> bool {
    g.chars().all(char::is_whitespace)
}

/// Indices de mots : un mot = suite de caractères hors espaces (règle AE).
fn word_indices(graphemes: &[(usize, &str)]) -> Vec<usize> {
    let mut word = 0usize;
    let mut seen_word = false;
    let mut prev_space = true;
    graphemes
        .iter()
        .map(|(_, g)| {
            let space = is_space(g);
            if !space && prev_space && seen_word {
                word += 1;
            }
            if !space {
                seen_word = true;
            }
            prev_space = space;
            word
        })
        .collect()
}

fn note_missing(missing: &mut Vec<char>, text: &str, glyphs: &[PlacedGlyph]) {
    if is_space(text) || text.chars().all(char::is_control) {
        return;
    }
    if glyphs.is_empty() || glyphs.iter().any(|g| g.id == 0) {
        if let Some(c) = text.chars().next() {
            if !missing.contains(&c) {
                missing.push(c);
            }
        }
    }
}

/// Met en page `style` (fonction pure des entrées et des polices disponibles).
pub fn layout_text(db: &mut FontDb, style: &TextStyle<'_>) -> TextLayout {
    let parley = parley_layout(db, style);
    if style.vertical {
        vertical_layout(style, &parley)
    } else {
        horizontal_layout(style, &parley)
    }
}

fn parley_layout(db: &mut FontDb, style: &TextStyle<'_>) -> Layout<()> {
    let size = style.size.max(0.0) as f32;
    let mut b = db.lcx.ranged_builder(&mut db.fcx, style.text, 1.0, true);
    b.push_default(StyleProperty::FontFamily(FontFamily::Source(
        Cow::Borrowed(style.font),
    )));
    b.push_default(StyleProperty::FontSize(size));
    b.push_default(StyleProperty::FontWeight(FontWeight::new(
        style.weight as f32,
    )));
    if style.italic {
        b.push_default(StyleProperty::FontStyle(FontStyle::Italic));
    }
    b.push_default(StyleProperty::LetterSpacing(
        (style.tracking / 1000.0 * style.size) as f32,
    ));
    b.push_default(StyleProperty::LineHeight(LineHeight::Absolute(
        style.line_pitch() as f32,
    )));
    b.push_default(StyleProperty::FontFeatures(FontFeatures::from(
        "\"liga\" 0, \"clig\" 0",
    )));
    let mut layout: Layout<()> = b.build(style.text);
    let wrap = style
        .box_size
        .filter(|_| !style.vertical)
        .map(|b| b.x as f32);
    if wrap.is_some() {
        let alignment = match style.align {
            TextAlign::Left => Alignment::Start,
            TextAlign::Center => Alignment::Center,
            TextAlign::Right => Alignment::End,
        };
        layout.set_alignment(alignment, AlignmentOptions::default());
    }
    layout.break_all_lines(wrap);
    layout
}

/// Instance de fonte d'une passe Parley, partagée entre les glyphes.
fn instance(
    cache: &mut Vec<Arc<FontInstance>>,
    run: &parley::Run<'_, ()>,
) -> Option<Arc<FontInstance>> {
    let font = run.font();
    let coords: Vec<i16> = run
        .normalized_coords()
        .iter()
        .map(|c| c.to_bits())
        .collect();
    if let Some(f) = cache
        .iter()
        .find(|f| f.data.id() == font.data.id() && f.index == font.index && f.coords == coords)
    {
        return Some(f.clone());
    }
    let f = Arc::new(FontInstance::new(font.data.clone(), font.index, &coords)?);
    cache.push(f.clone());
    Some(f)
}

fn horizontal_layout(style: &TextStyle<'_>, layout: &Layout<()>) -> TextLayout {
    let gs = graphemes(style.text);
    let words = word_indices(&gs);
    let mut chars: Vec<Option<LaidChar>> = vec![None; gs.len()];
    let mut fonts = Vec::new();
    let mut lines = 0;
    let paragraph = style.box_size.is_some();
    let first_baseline = f64::from(
        layout
            .lines()
            .next()
            .map(|l| l.metrics().baseline)
            .unwrap_or(0.0),
    );

    for (line_index, line) in layout.lines().enumerate() {
        lines = line_index + 1;
        let m = line.metrics();
        // Texte ponctuel : origine sur la ligne de base de la 1re ligne, alignement par ligne.
        let (dx, dy) = if paragraph {
            (0.0, 0.0)
        } else {
            let w = f64::from(m.advance);
            let dx = match style.align {
                TextAlign::Left => 0.0,
                TextAlign::Center => -w / 2.0,
                TextAlign::Right => -w,
            };
            (dx, -first_baseline)
        };
        let baseline = f64::from(m.baseline) + dy;
        let (top, bottom) = (
            f64::from(m.block_min_coord) + dy,
            f64::from(m.block_max_coord) + dy,
        );
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(gr) = item else {
                continue;
            };
            let run = gr.run();
            let Some(font) = instance(&mut fonts, run) else {
                continue;
            };
            let mut x = f64::from(gr.offset()) + dx;
            for cluster in run.visual_clusters() {
                let gi = grapheme_at(&gs, cluster.text_range().start);
                let advance = f64::from(cluster.advance());
                let mut gx = x;
                let entry = chars[gi].get_or_insert_with(|| LaidChar {
                    text: gs[gi].1.to_owned(),
                    origin: DVec2::new(x, baseline),
                    advance: 0.0,
                    bounds: Rect::new(x, top, x, bottom),
                    line: line_index,
                    word: words[gi],
                    is_space: is_space(gs[gi].1),
                    glyphs: Vec::new(),
                });
                for g in cluster.glyphs() {
                    entry.glyphs.push(PlacedGlyph {
                        font: font.clone(),
                        id: g.id,
                        offset: DVec2::new(gx + f64::from(g.x), baseline + f64::from(g.y))
                            - entry.origin,
                    });
                    gx += f64::from(g.advance);
                }
                entry.advance += advance;
                entry.bounds = entry.bounds.union(Rect::new(x, top, x + advance, bottom));
                x += advance;
            }
        }
    }
    finish(chars, style, false, lines)
}

fn finish(
    chars: Vec<Option<LaidChar>>,
    style: &TextStyle<'_>,
    vertical: bool,
    lines: usize,
) -> TextLayout {
    let chars: Vec<LaidChar> = chars.into_iter().flatten().collect();
    let mut missing = Vec::new();
    for c in &chars {
        note_missing(&mut missing, &c.text, &c.glyphs);
    }
    TextLayout {
        chars,
        size: style.size,
        vertical,
        lines,
        missing,
    }
}

/// Police retenue par Parley pour chaque graphème (repli compris).
fn fonts_per_grapheme(gs: &[(usize, &str)], layout: &Layout<()>) -> Vec<Option<Arc<FontInstance>>> {
    let mut out = vec![None; gs.len()];
    let mut cache = Vec::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(gr) = item else {
                continue;
            };
            let Some(font) = instance(&mut cache, gr.run()) else {
                continue;
            };
            for cluster in gr.run().clusters() {
                let gi = grapheme_at(gs, cluster.text_range().start);
                if out[gi].is_none() {
                    out[gi] = Some(font.clone());
                }
            }
        }
    }
    out
}

/// Glyphes d'un segment mis en forme verticalement : (index de graphème, id, décalage x,
/// décalage y, chasse verticale), en unités de fonte, y vers le haut (convention HarfBuzz).
fn shape_vertical(font: &FontInstance, text: &str) -> Vec<(usize, u32, f64, f64, f64)> {
    let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(font.data.clone());
    let Some(hb_font) = harfrust::Font::new(data, font.index) else {
        return Vec::new();
    };
    let hb_font = if font.coords.is_empty() {
        hb_font
    } else {
        hb_font
            .instance_builder()
            .normalized_coords(
                font.coords
                    .iter()
                    .map(|c| harfrust::font::NormalizedCoord::from_bits(*c)),
            )
            .build()
    };
    let shaper = harfrust::ShaperFont::new(&hb_font);
    let mut buffer = harfrust::Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    buffer.set_direction(harfrust::Direction::TopToBottom);
    if harfrust::shape(&shaper, &mut buffer, harfrust::ShapeOptions::new()).is_err() {
        return Vec::new();
    }
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, pos)| {
            (
                info.cluster as usize,
                info.glyph_id,
                f64::from(pos.x_offset),
                f64::from(pos.y_offset),
                -f64::from(pos.y_advance),
            )
        })
        .collect()
}

fn vertical_layout(style: &TextStyle<'_>, layout: &Layout<()>) -> TextLayout {
    let gs = graphemes(style.text);
    let words = word_indices(&gs);
    let fonts = fonts_per_grapheme(&gs, layout);
    let size = style.size;
    let pitch = style.line_pitch();
    let tracking = style.tracking / 1000.0 * size;
    let max_height = style.box_size.map(|b| b.y);

    // Chasse verticale et glyphes de chaque graphème, segment par segment de même police.
    let mut shaped: Vec<(f64, Vec<PlacedGlyph>)> = vec![(0.0, Vec::new()); gs.len()];
    let mut i = 0;
    while i < gs.len() {
        let Some(font) = fonts[i].clone() else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < gs.len() && fonts[j].as_ref() == Some(&font) && gs[j].1 != "\n" {
            j += 1;
        }
        let start = gs[i].0;
        let end = gs.get(j).map_or(style.text.len(), |g| g.0);
        let scale = size / font.upem;
        let mut pen = vec![0.0; j - i];
        for (cluster, id, xo, yo, adv) in shape_vertical(&font, &style.text[start..end]) {
            let gi = grapheme_at(&gs, start + cluster).clamp(i, j - 1);
            let k = gi - i;
            shaped[gi].1.push(PlacedGlyph {
                font: font.clone(),
                id,
                offset: DVec2::new(xo * scale, pen[k] - yo * scale),
            });
            pen[k] += adv * scale;
            shaped[gi].0 += adv * scale;
        }
        i = j;
    }

    // Colonnes de droite à gauche ; retour à la colonne sur `\n` ou en bas de la boîte.
    let mut chars: Vec<Option<LaidChar>> = vec![None; gs.len()];
    let (mut column, mut y) = (0usize, 0.0f64);
    let mut columns: Vec<Vec<usize>> = vec![Vec::new()];
    for (gi, (_, g)) in gs.iter().enumerate() {
        if *g == "\n" || *g == "\r\n" {
            column += 1;
            columns.push(Vec::new());
            y = 0.0;
            continue;
        }
        let advance = shaped[gi].0 + tracking;
        if max_height.is_some_and(|h| y + advance > h && y > 0.0) {
            column += 1;
            columns.push(Vec::new());
            y = 0.0;
        }
        let x0 = match style.box_size {
            Some(b) => b.x - pitch / 2.0,
            None => 0.0,
        };
        let cx = x0 - column as f64 * pitch;
        chars[gi] = Some(LaidChar {
            text: g.to_string(),
            origin: DVec2::new(cx, y),
            advance,
            bounds: Rect::new(cx - size / 2.0, y, cx + size / 2.0, y + advance),
            line: column,
            word: words[gi],
            is_space: is_space(g),
            glyphs: std::mem::take(&mut shaped[gi].1),
        });
        columns[column].push(gi);
        y += advance;
    }
    // Alignement des colonnes du texte ponctuel (début / centre / fin).
    if style.box_size.is_none() {
        for col in &columns {
            let height: f64 = col
                .iter()
                .filter_map(|&gi| chars[gi].as_ref().map(|c| c.advance))
                .sum();
            let dy = match style.align {
                TextAlign::Left => 0.0,
                TextAlign::Center => -height / 2.0,
                TextAlign::Right => -height,
            };
            for &gi in col {
                if let Some(c) = chars[gi].as_mut() {
                    c.origin.y += dy;
                    c.bounds = c.bounds + kurbo::Vec2::new(0.0, dy);
                }
            }
        }
    }
    finish(chars, style, true, columns.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, OnceLock};

    fn db() -> std::sync::MutexGuard<'static, FontDb> {
        static DB: OnceLock<Mutex<FontDb>> = OnceLock::new();
        DB.get_or_init(|| Mutex::new(FontDb::bundled_only().unwrap()))
            .lock()
            .unwrap()
    }

    #[test]
    fn japanese_point_text() {
        let l = layout_text(
            &mut db(),
            &TextStyle::new("好きって言って", "Shippori Mincho", 100.0),
        );
        assert_eq!(l.chars.len(), 7);
        assert!(l.missing.is_empty(), "{:?}", l.missing);
        // Chasse pleine (1 cadratin) et origine sur la ligne de base.
        for (i, c) in l.chars.iter().enumerate() {
            assert!((c.advance - 100.0).abs() < 1e-3, "{c:?}");
            assert!((c.origin - DVec2::new(i as f64 * 100.0, 0.0)).length() < 1e-3);
            assert!(!c.glyphs.is_empty() && c.glyphs.iter().all(|g| g.id != 0));
        }
        assert!(l.chars[0].bounds.y0 < 0.0 && l.chars[0].bounds.y1 > 0.0);
    }

    #[test]
    fn alignment_tracking_words() {
        let mut s = TextStyle::new("ab cd", "Inter", 50.0);
        let left = layout_text(&mut db(), &s);
        assert_eq!(left.words(), 2);
        assert_eq!(
            left.chars.iter().map(|c| c.word).collect::<Vec<_>>(),
            [0, 0, 0, 1, 1]
        );
        assert!(left.chars[2].is_space);
        s.align = TextAlign::Center;
        let center = layout_text(&mut db(), &s);
        let width = left.chars.iter().map(|c| c.advance).sum::<f64>();
        assert!((center.chars[0].origin.x + width / 2.0).abs() < 1e-3);
        s.align = TextAlign::Left;
        s.tracking = 100.0; // +5 px par caractère
        let tracked = layout_text(&mut db(), &s);
        assert!((tracked.chars[1].origin.x - left.chars[1].origin.x - 5.0).abs() < 1e-3);
    }

    #[test]
    fn symbols_fall_back_to_bundled_font() {
        let mut db = FontDb::bundled_only().unwrap();
        for font in ["Inter", "Bodoni Moda", "Zen Kaku Gothic New"] {
            let l = layout_text(&mut db, &TextStyle::new("▚▞◢◣■◆▲●▒░夜光星影/#", font, 50.0));
            assert!(l.missing.is_empty(), "{font} : {:?}", l.missing);
            let l = layout_text(&mut db, &TextStyle::new("░", font, 50.0));
            assert!(l.missing.is_empty(), "{font} seul : {:?}", l.missing);
        }
    }

    #[test]
    fn missing_glyphs_are_reported() {
        let l = layout_text(&mut db(), &TextStyle::new("a\u{10FFFD}b", "Inter", 20.0));
        assert_eq!(l.missing, ['\u{10FFFD}']);
    }

    #[test]
    fn fallback_to_bundled_japanese_font() {
        // Inter n'a pas de kana : repli sur une police japonaise livrée, pas de tofu.
        let l = layout_text(&mut db(), &TextStyle::new("Aあ", "Inter", 40.0));
        assert!(l.missing.is_empty(), "{:?}", l.missing);
        assert_ne!(l.chars[0].glyphs[0].font, l.chars[1].glyphs[0].font);
    }

    #[test]
    fn multiline_and_paragraph() {
        let l = layout_text(
            &mut db(),
            &TextStyle {
                leading: Some(60.0),
                ..TextStyle::new("ab\ncd", "Inter", 50.0)
            },
        );
        assert_eq!(l.lines, 2);
        let c = l.chars.iter().find(|c| c.text == "c").unwrap();
        assert_eq!(c.line, 1);
        assert!((c.origin.y - 60.0).abs() < 1e-3 && c.origin.x.abs() < 1e-3);
        let p = layout_text(
            &mut db(),
            &TextStyle {
                box_size: Some(DVec2::new(120.0, 400.0)),
                ..TextStyle::new("mot mot mot", "Inter", 40.0)
            },
        );
        assert!(p.lines >= 2, "{}", p.lines);
        assert!(
            p.chars
                .iter()
                .all(|c| c.bounds.x1 <= 120.0 + 1e-3 || c.is_space)
        );
    }

    #[test]
    fn vertical_japanese() {
        let s = TextStyle {
            vertical: true,
            ..TextStyle::new("夜の、\nはじまり", "Zen Kaku Gothic New", 100.0)
        };
        let l = layout_text(&mut db(), &s);
        assert!(l.vertical && l.lines == 2 && l.missing.is_empty());
        let first = &l.chars[0];
        assert!(first.origin.x.abs() < 1e-3 && first.origin.y.abs() < 1e-3);
        assert!((first.advance - 100.0).abs() < 1e-3, "{first:?}");
        assert!((l.chars[1].origin.y - 100.0).abs() < 1e-3);
        // Deuxième colonne à gauche de la première.
        let ha = l.chars.iter().find(|c| c.text == "は").unwrap();
        assert!((ha.origin.x + 120.0).abs() < 1e-3 && ha.origin.y.abs() < 1e-3);
        // 「、」 vertical : forme verticale (glyphe différent de l'horizontal).
        let h = layout_text(
            &mut db(),
            &TextStyle::new("、", "Zen Kaku Gothic New", 100.0),
        );
        assert_ne!(l.chars[2].glyphs[0].id, h.chars[0].glyphs[0].id);
    }
}
