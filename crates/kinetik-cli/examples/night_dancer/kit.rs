//! Briques du générateur : temps et keyframes, éléments (`mk`, `svgEl`, `T` de la référence),
//! apparitions (`popIn`), caméra à nulls, échantillonnage des mouvements procéduraux.

use kinetik_anim::ease;
use kinetik_core::{
    BlurDimensions, Color, Composition, DVec2, Ease, EasingFn, Effect, FrameRate, Gradient,
    GradientKind, Keyframe, Layer, LayerId, LayerKind, LineCap, LineJoin, Mask, Path, Property,
    ShapeGroup, ShapeItem, ShapeLayer, SolidLayer, Tempo, TextAlign, TextGradient, TextLayer,
    TextStroke, TrimMode,
};
use kinetik_text::{FontDb, TextStyle, layout_text};
use std::collections::HashMap;

pub const BPM: f64 = 117.0;
pub const W: f64 = 1920.0;
pub const H: f64 = 1080.0;
/// Une image à 30 i/s, en beats.
pub const FRAME_BEATS: f64 = BPM / 60.0 / 30.0;
/// Motion blur de la référence (`render.mjs`) : 4 sous-images sur 0,75 image, centrées.
pub const SHUTTER_SAMPLES: u32 = 4;
pub const SHUTTER_ANGLE: f64 = 270.0;

/// Décalages (beats) des sous-images autour d'une image.
pub fn subframes() -> Vec<f64> {
    (0..SHUTTER_SAMPLES)
        .map(|k| {
            ((f64::from(k) + 0.5) / f64::from(SHUTTER_SAMPLES) - 0.5) * SHUTTER_ANGLE / 360.0
                * FRAME_BEATS
        })
        .collect()
}

pub type E = EasingFn;

// Palette `C` de la référence.
pub const BG: &str = "#EFEEF1";
pub const INK: &str = "#111113";
pub const OR: &str = "#FF7300";
pub const OR2: &str = "#FF9B30";
pub const GOLD: &str = "#F7B441";
pub const BLUE: &str = "#1236FF";
pub const YEL: &str = "#FFD20A";
pub const RED: &str = "#E23B2E";

// Polices `F` de la référence.
pub const MIN: &str = "Shippori Mincho";
pub const DELA: &str = "Dela Gothic One";
pub const GOTH: &str = "Zen Kaku Gothic New";
pub const BOD: &str = "Bodoni Moda";
pub const INTER: &str = "Inter";

pub fn col(hex: &str) -> Color {
    Color::from_hex(hex).expect("couleur hex de la référence")
}

/// `rgba(r,g,b,a)` CSS.
pub fn rgba(r: u8, g: u8, b: u8, a: f64) -> Color {
    Color::from_srgb8(r, g, b, (a * 255.0).round() as u8)
}

pub fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

pub fn lerp(a: f64, b: f64, u: f64) -> f64 {
    a + (b - a) * u
}

/// `P(lt, a, d, e)` de la référence.
pub fn p(lt: f64, a: f64, d: f64, e: E) -> f64 {
    ease(e, clamp01((lt - a) / d))
}

pub fn tempo() -> Tempo {
    Tempo::new(BPM, 0.0, 4)
}

// --- Keyframes ------------------------------------------------------------------------------

/// Keyframes `[[beat, valeur, easing], …]` de `kf()` : l'easing est celui du segment qui
/// **arrive** sur la clé. Deux clés au même temps (décalage de caméra de A') : la seconde est
/// repoussée d'un millionième de beat (saut).
pub fn kf<T: Clone>(keys: &[(f64, T, E)]) -> Property<T> {
    let mut out: Vec<Keyframe<T>> = Vec::with_capacity(keys.len());
    let mut last = f64::NEG_INFINITY;
    for (i, (b, val, e)) in keys.iter().enumerate() {
        let b = if *b <= last { last + 1e-6 } else { *b };
        last = b;
        let k = Keyframe::at_beats(b, val.clone());
        out.push(if i == 0 {
            k
        } else {
            k.ease_in(Ease::Named(*e))
        });
    }
    Property::Animated(out)
}

/// Valeurs tenues (marches d'escalier).
pub fn steps<T: Clone>(keys: &[(f64, T)]) -> Property<T> {
    Property::Animated(
        keys.iter()
            .map(|(b, val)| Keyframe::at_beats(*b, val.clone()).ease_out(Ease::Hold))
            .collect(),
    )
}

/// `kf(t, keys)` de la référence, évalué ici (pour les mouvements qui en dépendent).
pub fn kf_eval(keys: &[(f64, f64, E)], t: f64) -> f64 {
    let Some(first) = keys.first() else {
        return 0.0;
    };
    if t <= first.0 {
        return first.1;
    }
    for w in keys.windows(2) {
        let ((t0, v0, _), (t1, v1, e)) = (w[0], w[1]);
        if t <= t1 {
            let u = if t1 > t0 {
                clamp01((t - t0) / (t1 - t0))
            } else {
                1.0
            };
            return lerp(v0, v1, ease(e, u));
        }
    }
    keys.last().map_or(0.0, |k| k.1)
}

/// Échantillonne `f` aux instants des sous-images de motion blur (4 par image à 30 i/s) entre
/// `from` et `to` (temps local en beats, `gb0` = beat global du temps local 0), puis retire
/// les clés que l'interpolation linéaire retrouve à `tol` près. Exact aux instants rendus (un
/// saut, comme le repli des formes floues, reste entre deux sous-images).
pub fn bake(f: impl Fn(f64) -> DVec2, from: f64, to: f64, gb0: f64, tol: f64) -> Property<DVec2> {
    let n0 = ((from + gb0) / FRAME_BEATS).floor() as i64 - 1;
    let n1 = ((to + gb0) / FRAME_BEATS).ceil() as i64 + 1;
    let offs = subframes();
    let samples: Vec<(f64, DVec2)> = (n0..=n1)
        .flat_map(|n| offs.iter().map(move |o| n as f64 * FRAME_BEATS + o - gb0))
        .filter(|lt| *lt >= from - FRAME_BEATS && *lt <= to + FRAME_BEATS)
        .map(|lt| (lt, f(lt)))
        .collect();
    let mut keep = vec![0usize];
    let mut i = 0;
    while i + 1 < samples.len() {
        let mut j = i + 1;
        while j + 1 < samples.len() {
            let (ta, va) = samples[i];
            let (tb, vb) = samples[j + 1];
            let ok = (i + 1..=j).all(|k| {
                let (t, val) = samples[k];
                let u = (t - ta) / (tb - ta);
                (va + (vb - va) * u - val).length() <= tol
            });
            if !ok {
                break;
            }
            j += 1;
        }
        keep.push(j);
        i = j;
    }
    if keep.len() == 1 {
        return Property::Static(samples[0].1);
    }
    Property::Animated(
        keep.iter()
            .map(|&k| Keyframe::at_beats(samples[k].0, samples[k].1))
            .collect(),
    )
}

/// Version scalaire de [`bake`].
pub fn bake1(f: impl Fn(f64) -> f64, from: f64, to: f64, gb0: f64, tol: f64) -> Property<f64> {
    match bake(|t| v(f(t), 0.0), from, to, gb0, tol) {
        Property::Static(d) => Property::Static(d.x),
        Property::Animated(ks) => Property::Animated(
            ks.into_iter()
                .map(|k| Keyframe {
                    t: k.t,
                    t_beats: k.t_beats,
                    v: k.v.x,
                    ease_in: k.ease_in,
                    ease_out: k.ease_out,
                })
                .collect(),
        ),
    }
}

pub fn s2(s: f64) -> DVec2 {
    v(s, s)
}

// --- Polices --------------------------------------------------------------------------------

/// Mesures de texte (mise en page Kinetik) et métriques des polices (interligne `normal`).
pub struct Fonts {
    db: FontDb,
    normal: HashMap<String, f64>,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Fonts")
    }
}

impl Fonts {
    pub fn new() -> Self {
        Self {
            db: FontDb::bundled_only().expect("polices embarquées"),
            normal: HashMap::new(),
        }
    }

    /// Interligne CSS `normal` en cadratins : ascendante + descendante + interligne de `hhea`
    /// (ou OS/2 si USE_TYPO_METRICS), comme Chrome.
    pub fn normal_lh(&mut self, font: &str) -> f64 {
        if let Some(lh) = self.normal.get(font) {
            return *lh;
        }
        use skrifa::MetadataProvider;
        let file = match font {
            MIN => "ShipporiMincho/ShipporiMincho-Regular.ttf",
            DELA => "DelaGothicOne/DelaGothicOne-Regular.ttf",
            GOTH => "ZenKakuGothicNew/ZenKakuGothicNew-Regular.ttf",
            BOD => "BodoniModa/BodoniModa-VF.ttf",
            _ => "Inter/Inter-VF.ttf",
        };
        let lh = kinetik_text::bundled_font_dirs()
            .iter()
            .find_map(|d| std::fs::read(d.join(file)).ok())
            .and_then(|data| {
                let f = skrifa::FontRef::new(&data).ok()?;
                let m = f.metrics(
                    skrifa::instance::Size::unscaled(),
                    skrifa::instance::LocationRef::default(),
                );
                let upem = f64::from(m.units_per_em);
                Some(f64::from(m.ascent - m.descent + m.leading) / upem)
            })
            .unwrap_or(1.2);
        self.normal.insert(font.to_owned(), lh);
        lh
    }

    /// (distance haut de boîte → ligne de base, largeur).
    pub fn measure(&mut self, t: &T) -> (f64, f64) {
        let style = TextStyle {
            text: &t.text,
            font: t.font,
            weight: t.weight,
            italic: t.italic,
            size: t.size,
            tracking: t.ls * 1000.0,
            leading: Some(t.line_height(self)),
            align: TextAlign::Left,
            vertical: false,
            box_size: None,
        };
        let l = layout_text(&mut self.db, &style);
        let top = l.chars.iter().map(|c| c.bounds.y0).fold(0.0, f64::min);
        let width = l.chars.iter().map(|c| c.bounds.x1).fold(0.0, f64::max);
        (-top, width)
    }
}

// --- Calques --------------------------------------------------------------------------------

/// Contenu d'une scène (une comp), dans l'ordre du DOM (le dernier ajouté est au-dessus).
#[derive(Debug)]
pub struct Scene {
    pub layers: Vec<Layer>,
    next: u32,
    /// Dernier null de la chaîne caméra : parent des éléments du `world`.
    pub world: Option<LayerId>,
    /// Beat global du temps local 0 (pulsation, mouvements échantillonnés).
    pub gb0: f64,
    /// Fin de la scène, en temps local.
    pub end: f64,
}

impl Scene {
    pub fn new(gb0: f64, end: f64) -> Self {
        Self {
            layers: Vec::new(),
            next: 0,
            world: None,
            gb0,
            end,
        }
    }

    /// Ajoute un calque à la racine de la scène.
    pub fn root(&mut self, mut l: Layer) -> usize {
        self.next += 1;
        l.id = Some(LayerId(self.next));
        self.layers.push(l);
        self.layers.len() - 1
    }

    /// Ajoute un calque du `world` (enfant de la caméra).
    pub fn add(&mut self, mut l: Layer) -> usize {
        if l.parent.is_none() {
            l.parent = self.world;
        }
        self.root(l)
    }

    pub fn id(&self, i: usize) -> Option<LayerId> {
        self.layers[i].id
    }

    pub fn into_comp(self, name: &str, bg: &str) -> Composition {
        let mut c = Composition::new(
            name,
            (W as u32, H as u32),
            FrameRate(30, 1),
            self.end * 60.0 / BPM,
        );
        c.bg = col(bg);
        c.tempo = Some(tempo());
        c.layers = self.layers.into_iter().rev().collect();
        c
    }
}

/// Boîte d'un élément `mk`/`svgEl` : coin `(x, y)`, taille, `transform-origin` en px.
#[derive(Debug, Clone, Copy)]
pub struct Bx {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub ox: f64,
    pub oy: f64,
}

impl Bx {
    /// `transform-origin` CSS par défaut : 50 % 50 %.
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            x,
            y,
            w,
            h,
            ox: w / 2.0,
            oy: h / 2.0,
        }
    }

    /// `transform-origin` en fractions de la boîte.
    pub fn origin(mut self, fx: f64, fy: f64) -> Self {
        self.ox = self.w * fx;
        self.oy = self.h * fy;
        self
    }

    pub fn pos(&self) -> DVec2 {
        v(self.x + self.ox, self.y + self.oy)
    }

    /// Place un calque dont le contenu est dessiné dans `[0, w] × [0, h]`.
    pub fn place(&self, l: &mut Layer) {
        l.transform.anchor = v(self.ox, self.oy).into();
        l.transform.position = self.pos().into();
    }
}

pub fn group(items: Vec<ShapeItem>) -> ShapeGroup {
    ShapeGroup::new(items)
}

/// Calque de forme : `groups` dans l'ordre du document SVG (le dernier est dessiné dessus).
pub fn shape_layer(name: &str, b: Bx, mut groups: Vec<ShapeGroup>) -> Layer {
    groups.reverse();
    let mut l = Layer::new(name, LayerKind::Shape(ShapeLayer { groups }));
    b.place(&mut l);
    l
}

/// `div` uni (rectangle ou cercle si `round`).
pub fn div(name: &str, b: Bx, color: Color, round: bool) -> Layer {
    let g = if round {
        group(vec![
            ShapeItem::Ellipse {
                size: v(b.w, b.h).into(),
                position: v(b.w / 2.0, b.h / 2.0).into(),
                reversed: false,
            },
            ShapeItem::fill(color),
        ])
    } else {
        group(vec![rect_item(0.0, 0.0, b.w, b.h), ShapeItem::fill(color)])
    };
    shape_layer(name, b, vec![g])
}

pub fn rect_item(x: f64, y: f64, w: f64, h: f64) -> ShapeItem {
    ShapeItem::rect(v(w, h), v(x + w / 2.0, y + h / 2.0), 0.0)
}

pub fn ellipse_item(cx: f64, cy: f64, rx: f64, ry: f64) -> ShapeItem {
    ShapeItem::Ellipse {
        size: v(2.0 * rx, 2.0 * ry).into(),
        position: v(cx, cy).into(),
        reversed: false,
    }
}

/// Contours d'un attribut `d` (un élément `Path` par sous-chemin `M`).
pub fn path_items(d: &str) -> Vec<ShapeItem> {
    let mut parts: Vec<String> = Vec::new();
    for (i, c) in d.char_indices() {
        if (c == 'M' || c == 'm') && i > 0 {
            parts.push(String::new());
        }
        if parts.is_empty() {
            parts.push(String::new());
        }
        if let Some(last) = parts.last_mut() {
            last.push(c);
        }
    }
    parts
        .iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| ShapeItem::Path {
            path: Path::from_svg(s.trim())
                .expect("chemin SVG de la référence")
                .into(),
        })
        .collect()
}

pub fn poly_item(points: &[DVec2], closed: bool) -> ShapeItem {
    ShapeItem::Path {
        path: Path::polyline(points.iter().copied(), closed).into(),
    }
}

/// Trait SVG (`stroke`, `stroke-width`, `stroke-linecap`).
pub fn stroke(color: Color, width: f64, cap: LineCap) -> ShapeItem {
    ShapeItem::Stroke {
        color: color.into(),
        opacity: 100.0.into(),
        width: width.into(),
        cap,
        join: if cap == LineCap::Round {
            LineJoin::Round
        } else {
            LineJoin::Miter
        },
        miter_limit: 4.0.into(),
        dashes: Vec::new(),
        dash_offset: 0.0.into(),
    }
}

pub fn dashed(color: Color, width: f64, dash: f64, gap: f64) -> ShapeItem {
    let mut s = stroke(color, width, LineCap::Butt);
    if let ShapeItem::Stroke { dashes, .. } = &mut s {
        *dashes = vec![dash.into(), gap.into()];
    }
    s
}

pub fn fill_op(color: Color, opacity: f64) -> ShapeItem {
    ShapeItem::Fill {
        color: color.into(),
        opacity: (opacity * 100.0).into(),
        rule: Default::default(),
    }
}

/// Dégradé linéaire de `start` à `end`.
pub fn lin_grad(start: DVec2, end: DVec2, stops: &[(f64, Color)]) -> ShapeItem {
    ShapeItem::GradientFill {
        kind: GradientKind::Linear,
        start: start.into(),
        end: end.into(),
        stops: Gradient(stops.to_vec()).into(),
        opacity: 100.0.into(),
        rule: Default::default(),
    }
}

/// `drawP` : tracé révélé par Trim Paths (fin = u), invisible tant que u ≤ 0.
pub fn trimmed(mut paths: Vec<ShapeItem>, paint: ShapeItem, at: f64, dur: f64, e: E) -> ShapeGroup {
    paths.push(ShapeItem::TrimPaths {
        start: 0.0.into(),
        end: kf(&[(at, 0.0, E::Linear), (at + dur, 100.0, e)]),
        offset: 0.0.into(),
        mode: TrimMode::Individual,
    });
    paths.push(paint);
    group(paths)
}

pub fn blur(sigma: Property<f64>) -> Effect {
    let blurriness = match sigma {
        Property::Static(s) => Property::Static(s / kinetik_core::effect::BLURRINESS_TO_SIGMA),
        Property::Animated(ks) => Property::Animated(
            ks.into_iter()
                .map(|mut k| {
                    k.v /= kinetik_core::effect::BLURRINESS_TO_SIGMA;
                    k
                })
                .collect(),
        ),
    };
    Effect::GaussianBlur {
        blurriness,
        dimensions: BlurDimensions::Both,
    }
}

pub fn solid(name: &str, color: &str) -> Layer {
    Layer::new(
        name,
        LayerKind::Solid(SolidLayer {
            color: col(color),
            size: None,
        }),
    )
}

// --- Texte ----------------------------------------------------------------------------------

/// Texte `T()` (découpé en caractères, interligne 1) ou `mk` (interligne `normal`).
#[derive(Debug, Clone)]
pub struct T {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub font: &'static str,
    pub weight: f64,
    pub italic: bool,
    pub color: Option<Color>,
    /// Interligne en cadratins ; `None` = `normal`.
    pub lh: Option<f64>,
    /// `letter-spacing` en cadratins.
    pub ls: f64,
    pub stroke: Option<(Color, f64)>,
    pub grad: Option<Vec<(f64, Color)>>,
    pub align_center: bool,
}

impl T {
    /// `T(parent, text, { x, y, size, font })` : interligne 1, encre.
    pub fn new(text: &str, x: f64, y: f64, size: f64, font: &'static str) -> Self {
        Self {
            text: text.to_owned(),
            x,
            y,
            size,
            font,
            weight: 400.0,
            italic: false,
            color: Some(col(INK)),
            lh: Some(1.0),
            ls: 0.0,
            stroke: None,
            grad: None,
            align_center: false,
        }
    }

    /// Texte d'un `mk` (interligne `normal`), couleur donnée.
    pub fn mk(text: &str, x: f64, y: f64, size: f64, font: &'static str, color: &str) -> Self {
        let mut t = Self::new(text, x, y, size, font);
        t.lh = None;
        t.color = Some(col(color));
        t
    }

    pub fn w(mut self, w: f64) -> Self {
        self.weight = w;
        self
    }
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }
    pub fn ls(mut self, ls: f64) -> Self {
        self.ls = ls;
        self
    }
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
    pub fn lh(mut self, lh: f64) -> Self {
        self.lh = Some(lh);
        self
    }
    /// `-webkit-text-stroke` (couleur du texte transparente).
    pub fn stroke(mut self, c: Color, w: f64) -> Self {
        self.stroke = Some((c, w));
        self.color = None;
        self
    }
    pub fn grad(mut self, stops: Vec<(f64, Color)>) -> Self {
        self.grad = Some(stops);
        self.color = None;
        self
    }
    pub fn center(mut self) -> Self {
        self.align_center = true;
        self
    }

    pub fn line_height(&self, fonts: &mut Fonts) -> f64 {
        self.lh.unwrap_or_else(|| fonts.normal_lh(self.font)) * self.size
    }

    /// Calque texte placé comme la boîte CSS (ligne de base = haut + demi-interligne +
    /// ascendante). Renvoie aussi la boîte de l'élément, en coordonnées du calque.
    pub fn layer(&self, fonts: &mut Fonts) -> (Layer, TextBox) {
        let (bo, width) = fonts.measure(self);
        let lh = self.line_height(fonts);
        let mut t = TextLayer::new(self.text.clone(), self.font, self.size);
        t.weight = self.weight;
        t.italic = self.italic;
        t.fill = self.color.map(Into::into);
        t.leading = Some(lh);
        t.tracking = (self.ls * 1000.0).into();
        t.char_origin = Some(v(0.5, 0.7));
        if self.align_center {
            t.align = TextAlign::Center;
        }
        if let Some((c, w)) = self.stroke {
            t.stroke = Some(TextStroke {
                color: c.into(),
                width: w.into(),
                over_fill: false,
            });
        }
        if let Some(stops) = &self.grad {
            t.gradient = Some(TextGradient {
                stops: Gradient(stops.clone()).into(),
                angle: 180.0,
                per_char: true,
            });
        }
        let name: String = self.text.chars().take(24).collect();
        let mut l = Layer::new(name, LayerKind::Text(Box::new(t)));
        l.transform.position = v(self.x, self.y + bo).into();
        let x0 = if self.align_center { -width / 2.0 } else { 0.0 };
        (
            l,
            TextBox {
                x0,
                top: -bo,
                w: width,
                h: lh,
            },
        )
    }
}

/// Boîte d'un texte dans l'espace de son calque (origine sur la ligne de base).
#[derive(Debug, Clone)]
pub struct TextBox {
    pub x0: f64,
    pub top: f64,
    pub w: f64,
    pub h: f64,
}

impl TextBox {
    /// Recentre le calque sur un point de sa boîte (fractions), pour tourner ou mettre à
    /// l'échelle autour (`transform-origin`).
    pub fn pivot(&self, l: &mut Layer, fx: f64, fy: f64) {
        let a = v(self.x0 + self.w * fx, self.top + self.h * fy);
        if let Property::Static(p) = l.transform.position {
            l.transform.position = (p + a).into();
        }
        l.transform.anchor = a.into();
    }
}

// --- Apparitions (`popIn`) ------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pop {
    Scale,
    Fade,
    Up,
    WipeX,
    WipeY,
    Sx,
    Sy,
}

/// `popIn(e, lt, at, dur, kind)` : `rect` = boîte de l'élément en coordonnées du calque
/// (x0, y0, w, h), pour les balayages (`clip-path: inset`).
pub fn pop_in(l: &mut Layer, at: f64, dur: f64, kind: Pop, rect: (f64, f64, f64, f64)) {
    l.in_beats = Some(at);
    let end = at + dur;
    let (x0, y0, w, h) = rect;
    let wipe = |f: &dyn Fn(f64) -> [DVec2; 4]| {
        Mask::new(kf(&[
            (at, Path::polyline(f(0.0), true), E::Linear),
            (end, Path::polyline(f(1.0), true), E::OutExpo),
        ]))
    };
    match kind {
        Pop::Scale => {
            l.transform.scale = kf(&[(at, s2(0.0), E::Linear), (end, s2(100.0), E::OutBackStrong)]);
        }
        Pop::Fade => {
            l.transform.opacity = kf(&[(at, 0.0, E::Linear), (end, 100.0, E::OutCubic)]);
            l.effects
                .push(blur(kf(&[(at, 12.0, E::Linear), (end, 0.0, E::OutExpo)])));
        }
        Pop::Up => {
            if let Property::Static(pos) = l.transform.position {
                l.transform.position =
                    kf(&[(at, pos + v(0.0, 60.0), E::Linear), (end, pos, E::OutExpo)]);
            }
            l.transform.opacity = kf(&[(at, 0.0, E::Linear), (at + dur / 3.0, 100.0, E::Linear)]);
            l.effects
                .push(blur(kf(&[(at, 8.0, E::Linear), (end, 0.0, E::OutExpo)])));
        }
        Pop::WipeX => l.masks.push(wipe(&|u| {
            let (a, b) = (y0 - 0.05 * h, y0 + 1.05 * h);
            [v(x0, a), v(x0 + w * u, a), v(x0 + w * u, b), v(x0, b)]
        })),
        Pop::WipeY => l.masks.push(wipe(&|u| {
            let (a, b) = (x0 - 0.05 * w, x0 + 1.05 * w);
            let y = y0 + h * (1.0 - u);
            [v(a, y), v(b, y), v(b, y0 + 1.05 * h), v(a, y0 + 1.05 * h)]
        })),
        Pop::Sx => {
            l.transform.scale = kf(&[(at, v(0.0, 100.0), E::Linear), (end, s2(100.0), E::OutExpo)]);
        }
        Pop::Sy => {
            l.transform.scale = kf(&[(at, v(100.0, 0.0), E::Linear), (end, s2(100.0), E::OutExpo)]);
        }
    }
}

/// `popIn` d'un élément à boîte (`mk`/`svgEl`).
pub fn pop_box(l: &mut Layer, b: &Bx, at: f64, dur: f64, kind: Pop) {
    pop_in(l, at, dur, kind, (0.0, 0.0, b.w, b.h));
}

/// `popIn` d'un texte.
pub fn pop_text(l: &mut Layer, b: &TextBox, at: f64, dur: f64, kind: Pop) {
    pop_in(l, at, dur, kind, (b.x0, b.top, b.w, b.h));
}

/// Preset de texte écrit comme dans un fichier `.kinetik`.
pub fn preset(src: &str) -> kinetik_core::TextAnimator {
    let p: kinetik_core::TextPreset = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(src)
        .expect("preset RON");
    kinetik_core::TextAnimator::Preset(p)
}

pub fn animate(l: &mut Layer, a: kinetik_core::TextAnimator) {
    if let LayerKind::Text(t) = &mut l.kind {
        t.animators.push(a);
    }
}

// --- Caméra ---------------------------------------------------------------------------------

/// Clés de caméra 2D (`camAt`) : centre de l'écran `c`, point visé `(x, y)`, échelle, rotation.
#[derive(Debug, Clone)]
pub struct Cam {
    pub center: DVec2,
    pub x: Vec<(f64, f64, E)>,
    pub y: Vec<(f64, f64, E)>,
    pub s: Vec<(f64, f64, E)>,
    pub r: Vec<(f64, f64, E)>,
    /// Pulsation sur les temps (`pulse(GB, …)`).
    pub pulse: bool,
}

/// `camT` en chaîne de nulls : T(c)·S(pulse)·T(−c) → T(c)·R·S → T(−x, 0) → T(0, −y). Les
/// clés x et y gardent ainsi leurs temps et easings propres. Renvoie le dernier null.
pub fn camera(sc: &mut Scene, cam: &Cam, parent: Option<LayerId>) -> Option<LayerId> {
    let null = |name: &str| Layer::new(name, LayerKind::Null);
    let mut pulse = null("caméra : pulsation");
    pulse.parent = parent;
    pulse.transform.anchor = cam.center.into();
    pulse.transform.position = cam.center.into();
    if cam.pulse {
        pulse.transform.scale = pulse_keys(sc.gb0, 0.0, sc.end);
    }
    let i = sc.root(pulse);
    let mut rs = null("caméra : rotation, échelle");
    rs.parent = sc.id(i);
    rs.transform.position = cam.center.into();
    let sk: Vec<(f64, DVec2, E)> = cam
        .s
        .iter()
        .map(|&(b, s, e)| (b, s2(s * 100.0), e))
        .collect();
    rs.transform.scale = kf(&sk);
    rs.transform.rotation = kf(&cam.r);
    let i = sc.root(rs);
    let mut cx = null("caméra : x");
    cx.parent = sc.id(i);
    let xk: Vec<(f64, DVec2, E)> = cam.x.iter().map(|&(b, x, e)| (b, v(-x, 0.0), e)).collect();
    cx.transform.position = kf(&xk);
    let i = sc.root(cx);
    let mut cy = null("caméra : y");
    cy.parent = sc.id(i);
    let yk: Vec<(f64, DVec2, E)> = cam.y.iter().map(|&(b, y, e)| (b, v(0.0, -y), e)).collect();
    cy.transform.position = kf(&yk);
    let i = sc.root(cy);
    sc.id(i)
}

/// `pulse(GB, floor(GB) % 4 == 2 ? .018 : .009)` : saut sur chaque temps puis décroissance
/// exp(−7·frac) — une clé outExpo par temps (2^(−10u) ≈ e^(−7u)), et le saut suivant.
pub fn pulse_keys(gb0: f64, from: f64, to: f64) -> Property<DVec2> {
    let mut keys = Vec::new();
    let k0 = (gb0 + from).floor().max(0.0) as i64;
    let k1 = (gb0 + to).ceil() as i64;
    for k in k0..=k1 {
        let amt = if k.rem_euclid(4) == 2 { 0.018 } else { 0.009 };
        let l = k as f64 - gb0;
        keys.push(Keyframe::at_beats(l, s2(100.0 * (1.0 + amt))).ease_out(Ease::Named(E::OutExpo)));
        keys.push(Keyframe::at_beats(
            l + 1.0 - 1e-4,
            s2(100.0 * (1.0 + amt * (-7.0f64).exp())),
        ));
    }
    Property::Animated(keys)
}

/// Flou de caméra de la référence (`applyMB`) : flou gaussien anisotrope d'écarts types
/// `sigma(lt)` (px), plafonnés à 10 et nuls sous 1,2 px sur les deux axes ; échantillonné aux
/// sous-images. Deux effets : horizontal et vertical.
pub fn camera_blur(sigma: impl Fn(f64) -> (f64, f64), gb0: f64, end: f64) -> Vec<Effect> {
    let s = |lt: f64| {
        let (x, y) = sigma(lt);
        let (x, y) = (x.abs().min(10.0), y.abs().min(10.0));
        if x < 1.2 && y < 1.2 {
            v(0.0, 0.0)
        } else {
            v(x, y)
        }
    };
    let keys = bake(s, 0.0, end, gb0, 0.01);
    let axis = |pick: fn(DVec2) -> f64, dims| {
        let p = match &keys {
            Property::Static(d) => Property::Static(pick(*d)),
            Property::Animated(ks) => Property::Animated(
                ks.iter()
                    .map(|k| Keyframe {
                        t: k.t,
                        t_beats: k.t_beats,
                        v: pick(k.v),
                        ease_in: k.ease_in,
                        ease_out: k.ease_out,
                    })
                    .collect(),
            ),
        };
        match blur(p) {
            Effect::GaussianBlur { blurriness, .. } => Effect::GaussianBlur {
                blurriness,
                dimensions: dims,
            },
            e => e,
        }
    };
    vec![
        axis(|d| d.x, BlurDimensions::Horizontal),
        axis(|d| d.y, BlurDimensions::Vertical),
    ]
}

/// Précomp d'une scène (même durée et tempo), en calque.
pub fn precomp_layer(name: &str, id: &str) -> Layer {
    Layer::new(name, LayerKind::Comp(id.to_owned()))
}

/// Écarts types du flou de caméra 2D (`applyMB(cam, …, Δx·s·k, Δy·s·k)`) : déplacement du point
/// visé sur une image, à l'échelle de la caméra.
pub fn cam2d_sigma(cam: &Cam, k: f64) -> impl Fn(f64) -> (f64, f64) + use<> {
    let (xs, ys, ss) = (cam.x.clone(), cam.y.clone(), cam.s.clone());
    move |lt| {
        let at = |t: f64| (kf_eval(&xs, t), kf_eval(&ys, t), kf_eval(&ss, t));
        let (x, y, s) = at(lt);
        let (x0, y0, _) = at(lt - FRAME_BEATS);
        ((x - x0) * s * k, (y - y0) * s * k)
    }
}

/// `linear-gradient(angle)` CSS sur une boîte `w × h` (ligne du dégradé passant par le centre).
pub fn css_linear(w: f64, h: f64, deg: f64, stops: &[(f64, Color)]) -> ShapeItem {
    let a = deg.to_radians();
    let dir = v(a.sin(), -a.cos());
    let half = (w * a.sin().abs() + h * a.cos().abs()) / 2.0;
    let c = v(w / 2.0, h / 2.0);
    lin_grad(c - dir * half, c + dir * half, stops)
}

/// Calque 3D (switch actif).
pub fn three_d(mut l: Layer) -> Layer {
    l.switches.three_d = true;
    l
}

/// Propriété scalaire → propriété DVec3 (même temps et courbes).
pub fn as_vec3(
    p: Property<f64>,
    f: impl Fn(f64) -> kinetik_core::DVec3,
) -> Property<kinetik_core::DVec3> {
    match p {
        Property::Static(x) => Property::Static(f(x)),
        Property::Animated(ks) => Property::Animated(
            ks.into_iter()
                .map(|k| Keyframe {
                    t: k.t,
                    t_beats: k.t_beats,
                    v: f(k.v),
                    ease_in: k.ease_in,
                    ease_out: k.ease_out,
                })
                .collect(),
        ),
    }
}
