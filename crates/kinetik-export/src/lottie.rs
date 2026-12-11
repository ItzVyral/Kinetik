//! Export **Lottie** (JSON bodymovin 5.x) d'une composition, pour le web et les applications
//! (`docs/after-effects/06-motion-blur-rendu.md` §4).
//!
//! La structure est conservée : précomps (assets avec remappage temporel), solides, nuls, calques
//! de forme élément par élément (rectangle, ellipse, polygone, tracé, fond, contour, dégradés,
//! Trim Paths, Repeater, Round Corners, Zig Zag, Pucker & Bloat, Twist, Merge et Offset Paths),
//! masques, caches de piste, modes de fusion et parentage.
//!
//! **Animations échantillonnées.** Les courbes de Kinetik (ressorts, easings nommés, beats,
//! expressions) n'existent pas toutes en Lottie : chaque propriété animée est échantillonnée à
//! chaque image puis simplifiée (une clé n'est gardée que si l'interpolation linéaire entre ses
//! voisines s'écarte de plus d'une tolérance), ce qui reproduit exactement les images entières.
//! Toutes les clés ont `st = 0` : leurs temps sont ceux de la comp qui contient le calque.
//!
//! **Texte.** Converti en formes : un groupe par caractère (contours des glyphes, fond, contour),
//! dont le transform, l'opacité et les couleurs reprennent les text animators image par image.
//! Le flou par caractère, les révélations, le bloc et le curseur, les substitutions de caractères
//! et les effets de calque n'ont pas d'équivalent : ils sont signalés dans les avertissements.

use glam::DVec2;
use kinetik_anim::{CharInfo, TransformHook, evaluate_text, layer_transform, value_at};
use kinetik_core::{
    Animatable, BlendMode, Color, Composition, Gradient, GradientKind, LayerKind, LineCap,
    LineJoin, MaskMode, MatteMode, MergeMode, Path, PolystarKind, Project, Property,
    RepeaterComposite, ShapeGroup, ShapeItem, Tempo, TextLayer, TrimMode, Vertex,
};
use kinetik_render::kurbo::{BezPath, PathEl};
use kinetik_text::{FontDb, TextLayout, TextStyle, layout_text};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// Résultat d'un export Lottie.
#[derive(Debug, Clone)]
pub struct LottieExport {
    /// Document JSON (à écrire tel quel dans un `.json`).
    pub json: Value,
    /// Ce qui n'a pas d'équivalent Lottie (ignoré ou approché).
    pub warnings: Vec<String>,
}

/// Tolérances de simplification des clés échantillonnées, par nature de valeur.
const TOL_PX: f64 = 0.05;
const TOL_PCT: f64 = 0.05;
const TOL_DEG: f64 = 0.02;
const TOL_COLOR: f64 = 0.5 / 255.0;

/// Exporte la composition `comp_id` (et ses précomps) en Lottie. `hook` : expressions.
pub fn export_lottie(
    project: &Project,
    comp_id: &str,
    fonts: &mut FontDb,
    hook: Option<&dyn TransformHook>,
) -> Result<LottieExport, String> {
    let comp = project
        .comp(comp_id)
        .ok_or_else(|| format!("composition « {comp_id} » introuvable"))?;
    let fps = comp.fps.fps();
    let mut cx = Ctx {
        project,
        fonts,
        hook,
        fps,
        assets: Vec::new(),
        exported: BTreeSet::new(),
        warnings: BTreeSet::new(),
    };
    let frames = comp_frames(comp, fps);
    let mut layers = cx.comp_layers(comp, &mut vec![comp_id.to_owned()])?;
    // Fond de la comp : un solide sous tous les calques (Lottie n'a pas de couleur de fond).
    // Un fond transparent (export « RVB + alpha ») n'en ajoute pas.
    if comp.bg.a > 0.0 {
        layers.push(json!({
            "ddd": 0, "ind": comp.layers.len() + 1, "ty": 1, "nm": "Fond",
            "sr": 1, "st": 0, "ip": 0, "op": frames, "ao": 0, "bm": 0,
            "sc": hex(comp.bg), "sw": comp.size.0, "sh": comp.size.1,
            "ks": {
                "a": fixed(&[0.0, 0.0]), "p": fixed(&[0.0, 0.0]), "s": fixed(&[100.0, 100.0]),
                "r": fixed(&[0.0]), "o": fixed(&[f64::from(comp.bg.a) * 100.0]),
            },
        }));
    }
    let json = json!({
        "v": "5.12.1",
        "meta": { "g": concat!("Kinetik ", env!("CARGO_PKG_VERSION")) },
        "nm": comp.name,
        "fr": fps,
        "ip": 0,
        "op": frames,
        "w": comp.size.0,
        "h": comp.size.1,
        "ddd": 0,
        "assets": cx.assets,
        "layers": layers,
        "markers": [],
    });
    Ok(LottieExport {
        json,
        warnings: cx.warnings.into_iter().collect(),
    })
}

/// Nombre d'images d'une comp à la cadence de l'export.
fn comp_frames(comp: &Composition, fps: f64) -> i64 {
    (comp.duration * fps - 1e-6).ceil().max(1.0) as i64
}

struct Ctx<'a> {
    project: &'a Project,
    fonts: &'a mut FontDb,
    hook: Option<&'a dyn TransformHook>,
    fps: f64,
    assets: Vec<Value>,
    exported: BTreeSet<String>,
    warnings: BTreeSet<String>,
}

/// Images d'un calque : `ip..op` (op exclu), échantillonnées de `ip` à `op` inclus, avec le temps
/// local du calque pour chacune.
struct Span {
    ip: i64,
    comp_t: Vec<f64>,
    local_t: Vec<f64>,
}

impl Span {
    fn frame(&self, k: usize) -> i64 {
        self.ip + k as i64
    }
}

/// Valeur Lottie statique (`a: 0`) : nombre seul ou tableau.
fn fixed(v: &[f64]) -> Value {
    match v {
        [x] => json!({ "a": 0, "k": x }),
        _ => json!({ "a": 0, "k": v }),
    }
}

/// Indices des échantillons à garder : l'interpolation linéaire entre deux clés gardées reproduit
/// tous les échantillons intermédiaires à `tol` près.
fn simplify(samples: &[Vec<f64>], tol: f64) -> Vec<usize> {
    let n = samples.len();
    if n <= 2 {
        return (0..n).collect();
    }
    let fits = |a: usize, b: usize| {
        (a + 1..b).all(|m| {
            let u = (m - a) as f64 / (b - a) as f64;
            samples[m]
                .iter()
                .zip(samples[a].iter().zip(&samples[b]))
                .all(|(v, (x, y))| (x + (y - x) * u - v).abs() <= tol)
        })
    };
    let mut keep = vec![0];
    let mut a = 0;
    let mut b = 2;
    while b < n {
        if fits(a, b) {
            b += 1;
        } else {
            a = b - 1;
            keep.push(a);
            b = a + 2;
        }
    }
    keep.push(n - 1);
    keep
}

/// Propriété Lottie à partir d'échantillons (un par image du calque).
fn keyed(span: &Span, samples: Vec<Vec<f64>>, tol: f64) -> Value {
    let Some(first) = samples.first() else {
        return fixed(&[0.0]);
    };
    if samples
        .iter()
        .all(|s| s.iter().zip(first).all(|(a, b)| (a - b).abs() <= tol))
    {
        return fixed(first);
    }
    let keep = simplify(&samples, tol);
    let last = keep.len() - 1;
    let keys: Vec<Value> = keep
        .iter()
        .enumerate()
        .map(|(i, &k)| {
            let mut key = json!({ "t": span.frame(k), "s": samples[k] });
            if i < last {
                key["o"] = json!({ "x": [0.0], "y": [0.0] });
                key["i"] = json!({ "x": [1.0], "y": [1.0] });
            }
            key
        })
        .collect();
    json!({ "a": 1, "k": keys })
}

fn srgb(c: Color) -> Vec<f64> {
    let s = c.to_srgb();
    vec![f64::from(s[0]), f64::from(s[1]), f64::from(s[2]), 1.0]
}

fn hex(c: Color) -> String {
    let s = c.to_srgb8();
    format!("#{:02x}{:02x}{:02x}", s[0], s[1], s[2])
}

fn v2(v: DVec2) -> Vec<f64> {
    vec![v.x, v.y]
}

/// Tracé AE → objet `{i, o, v, c}` de Lottie (tangentes relatives aux sommets, comme AE).
fn path_json(p: &Path) -> Value {
    let pts = |f: fn(&Vertex) -> DVec2| -> Vec<[f64; 2]> {
        p.vertices
            .iter()
            .map(|v| {
                let q = f(v);
                [q.x, q.y]
            })
            .collect()
    };
    json!({
        "i": pts(|v| v.in_tangent),
        "o": pts(|v| v.out_tangent),
        "v": pts(|v| v.point),
        "c": p.closed,
    })
}

fn path_numbers(p: &Path) -> Vec<f64> {
    p.vertices
        .iter()
        .flat_map(|v| {
            [
                v.point.x,
                v.point.y,
                v.in_tangent.x,
                v.in_tangent.y,
                v.out_tangent.x,
                v.out_tangent.y,
            ]
        })
        .collect()
}

/// Dégradé → `[pos, r, g, b, …, pos, a, …]` (couleurs sRGB puis opacités, convention Lottie).
fn gradient_numbers(g: &Gradient) -> Vec<f64> {
    let mut v = Vec::new();
    for (p, c) in &g.0 {
        let s = srgb(*c);
        v.extend([*p, s[0], s[1], s[2]]);
    }
    for (p, c) in &g.0 {
        v.extend([*p, f64::from(c.a)]);
    }
    v
}

fn blend_mode(b: BlendMode) -> Option<u8> {
    Some(match b {
        BlendMode::Normal => 0,
        BlendMode::Multiply => 1,
        BlendMode::Screen => 2,
        BlendMode::Overlay => 3,
        BlendMode::Darken => 4,
        BlendMode::Lighten => 5,
        BlendMode::ColorDodge => 6,
        BlendMode::ColorBurn => 7,
        BlendMode::HardLight => 8,
        BlendMode::SoftLight => 9,
        BlendMode::Difference => 10,
        BlendMode::Exclusion => 11,
        BlendMode::Hue => 12,
        BlendMode::Saturation => 13,
        BlendMode::Color => 14,
        BlendMode::Luminosity => 15,
        BlendMode::Add | BlendMode::LinearDodge => 16,
        BlendMode::HardMix => 17,
        _ => return None,
    })
}

fn cap(c: LineCap) -> u8 {
    match c {
        LineCap::Butt => 1,
        LineCap::Round => 2,
        LineCap::Square => 3,
    }
}

fn join(j: LineJoin) -> u8 {
    match j {
        LineJoin::Miter => 1,
        LineJoin::Round => 2,
        LineJoin::Bevel => 3,
    }
}

/// Ligne d'un dégradé CSS d'angle `deg` couvrant le rectangle `(x0, y0, x1, y1)`.
fn css_line(b: (f64, f64, f64, f64), deg: f64) -> (DVec2, DVec2) {
    let (s, c) = deg.to_radians().sin_cos();
    let (w, h) = (b.2 - b.0, b.3 - b.1);
    let half = (w * s.abs() + h * c.abs()) / 2.0;
    let center = DVec2::new((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
    let dir = DVec2::new(s, -c);
    (center - dir * half, center + dir * half)
}

/// Contours d'un glyphe (repère du calque) → tracés Lottie, un par sous-chemin.
fn glyph_paths(path: &BezPath, at: impl Fn(DVec2) -> DVec2) -> Vec<Path> {
    let p = |q: kinetik_render::kurbo::Point| at(DVec2::new(q.x, q.y));
    let mut out = Vec::new();
    let mut cur: Vec<Vertex> = Vec::new();
    let mut close = |cur: &mut Vec<Vertex>, closed: bool| {
        if cur.len() > 1
            && let (Some(first), Some(last)) = (cur.first().copied(), cur.last().copied())
            && first.point.distance(last.point) < 1e-9
        {
            cur.pop();
            if let Some(f) = cur.first_mut() {
                f.in_tangent = last.in_tangent;
            }
        }
        if cur.len() > 1 {
            out.push(Path::new(std::mem::take(cur), closed));
        }
        cur.clear();
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(a) => {
                close(&mut cur, false);
                cur.push(Vertex::corner(p(a)));
            }
            PathEl::LineTo(a) => cur.push(Vertex::corner(p(a))),
            PathEl::QuadTo(c, a) => {
                let (c, a) = (p(c), p(a));
                if let Some(prev) = cur.last_mut() {
                    prev.out_tangent = (c - prev.point) * (2.0 / 3.0);
                }
                cur.push(Vertex::smooth(a, (c - a) * (2.0 / 3.0), DVec2::ZERO));
            }
            PathEl::CurveTo(c1, c2, a) => {
                let (c1, c2, a) = (p(c1), p(c2), p(a));
                if let Some(prev) = cur.last_mut() {
                    prev.out_tangent = c1 - prev.point;
                }
                cur.push(Vertex::smooth(a, c2 - a, DVec2::ZERO));
            }
            PathEl::ClosePath => close(&mut cur, true),
        }
    }
    close(&mut cur, false);
    out
}

impl Ctx<'_> {
    fn warn(&mut self, msg: impl Into<String>) {
        self.warnings.insert(msg.into());
    }

    /// Images d'un calque dans sa comp (`None` : jamais visible).
    fn span(&self, comp: &Composition, index: usize) -> Option<Span> {
        let l = comp.layers.get(index)?;
        let tempo = comp.tempo.as_ref();
        let total = comp_frames(comp, self.fps);
        let ip = ((l.in_time(tempo) * self.fps).round() as i64).clamp(0, total);
        let op = ((l.out_time(tempo, comp.duration) * self.fps).round() as i64).clamp(0, total);
        if op <= ip {
            return None;
        }
        let comp_t: Vec<f64> = (ip..=op).map(|f| f as f64 / self.fps).collect();
        let local_t = comp_t.iter().map(|&t| l.local_time(t, tempo)).collect();
        Some(Span {
            ip,
            comp_t,
            local_t,
        })
    }

    /// Propriété Lottie d'une propriété Kinetik (temps local du calque).
    fn prop<T: Animatable + Default + Clone>(
        &self,
        span: &Span,
        tempo: Option<&Tempo>,
        p: &Property<T>,
        enc: impl Fn(&T) -> Vec<f64>,
        tol: f64,
    ) -> Value {
        match p {
            Property::Static(v) => fixed(&enc(v)),
            Property::Animated(_) => keyed(
                span,
                span.local_t
                    .iter()
                    .map(|&t| enc(&value_at(p, t, tempo)))
                    .collect(),
                tol,
            ),
        }
    }

    fn num(&self, span: &Span, tempo: Option<&Tempo>, p: &Property<f64>, tol: f64) -> Value {
        self.prop(span, tempo, p, |v| vec![*v], tol)
    }

    fn vec2(&self, span: &Span, tempo: Option<&Tempo>, p: &Property<DVec2>) -> Value {
        self.prop(span, tempo, p, |v| v2(*v), TOL_PX)
    }

    fn color(&self, span: &Span, tempo: Option<&Tempo>, p: &Property<Color>) -> Value {
        self.prop(span, tempo, p, |c| srgb(*c), TOL_COLOR)
    }

    /// Tracé : clés simplifiées si le nombre de sommets est constant, sinon une clé tenue
    /// (`h: 1`) par image.
    fn path(&self, span: &Span, tempo: Option<&Tempo>, p: &Property<Path>) -> Value {
        let Property::Animated(_) = p else {
            let v = match p {
                Property::Static(v) => path_json(v),
                Property::Animated(_) => Value::Null,
            };
            return json!({ "a": 0, "k": v });
        };
        let paths: Vec<Path> = span
            .local_t
            .iter()
            .map(|&t| value_at(p, t, tempo))
            .collect();
        let same = paths
            .windows(2)
            .all(|w| w[0].vertices.len() == w[1].vertices.len() && w[0].closed == w[1].closed);
        let keep: Vec<usize> = if same {
            let nums: Vec<Vec<f64>> = paths.iter().map(path_numbers).collect();
            simplify(&nums, TOL_PX)
        } else {
            (0..paths.len()).collect()
        };
        let last = keep.len() - 1;
        let keys: Vec<Value> = keep
            .iter()
            .enumerate()
            .map(|(i, &k)| {
                let mut key = json!({ "t": span.frame(k), "s": [path_json(&paths[k])] });
                if i < last {
                    if same {
                        key["o"] = json!({ "x": [0.0], "y": [0.0] });
                        key["i"] = json!({ "x": [1.0], "y": [1.0] });
                    } else {
                        key["h"] = json!(1);
                    }
                }
                key
            })
            .collect();
        json!({ "a": 1, "k": keys })
    }

    fn gradient(&self, span: &Span, tempo: Option<&Tempo>, p: &Property<Gradient>) -> Value {
        let first = match p {
            Property::Static(g) => g.clone(),
            Property::Animated(_) => value_at(p, span.local_t[0], tempo),
        };
        json!({
            "p": first.0.len(),
            "k": self.prop(span, tempo, p, gradient_numbers, TOL_COLOR),
        })
    }

    /// Calques d'une comp (du haut vers le bas, comme AE et Lottie). `stack` : comps en cours,
    /// contre les précomps récursives.
    fn comp_layers(
        &mut self,
        comp: &Composition,
        stack: &mut Vec<String>,
    ) -> Result<Vec<Value>, String> {
        let tempo = comp.tempo.as_ref();
        let ind = |id| comp.layer_index(id).map(|i| i + 1);
        let mut out = Vec::new();
        // Indice de calque de chaque élément de `out`, et caches désignés (position, source).
        let mut sources: Vec<usize> = Vec::new();
        let mut designated: Vec<(usize, usize)> = Vec::new();
        // Caches implicites : le calque au-dessus d'une cible sert de cache (`td`).
        let implicit_mattes: BTreeSet<usize> = comp
            .layers
            .iter()
            .enumerate()
            .filter(|(i, l)| *i > 0 && l.matte.is_some_and(|m| m.layer.is_none()))
            .map(|(i, _)| i - 1)
            .collect();
        for (i, l) in comp.layers.iter().enumerate() {
            let Some(span) = self.span(comp, i) else {
                continue;
            };
            let mut o = Map::new();
            let ty = match &l.kind {
                LayerKind::Comp(_) => 0,
                LayerKind::Solid(_) => 1,
                LayerKind::Null => 3,
                LayerKind::Shape(_) | LayerKind::Text(_) => 4,
                LayerKind::Camera(_) => {
                    self.warn(format!("« {} » : caméra ignorée (Lottie est 2D)", l.name));
                    continue;
                }
                LayerKind::Footage(_) => {
                    self.warn(format!("« {} » : métrage non exporté", l.name));
                    continue;
                }
                LayerKind::Adjustment => {
                    self.warn(format!("« {} » : calque d'effets non exporté", l.name));
                    continue;
                }
                LayerKind::Audio(_) => continue,
                LayerKind::Particles(_) => {
                    self.warn(format!(
                        "« {} » : particules non exportées (simulation, pas d'équivalent Lottie)",
                        l.name
                    ));
                    continue;
                }
            };
            o.insert("ddd".into(), json!(0));
            o.insert("ind".into(), json!(i + 1));
            o.insert("ty".into(), json!(ty));
            o.insert("nm".into(), json!(l.name));
            o.insert("sr".into(), json!(1));
            o.insert("st".into(), json!(0));
            o.insert("ip".into(), json!(span.ip));
            o.insert("op".into(), json!(span.frame(span.comp_t.len() - 1)));
            o.insert("ao".into(), json!(0));
            if let Some(p) = l.parent.and_then(ind) {
                o.insert("parent".into(), json!(p));
            }
            if !l.switches.visible {
                o.insert("hd".into(), json!(true));
            }
            if l.switches.three_d {
                self.warn(format!("« {} » : calque 3D aplati", l.name));
            }
            match blend_mode(l.blend) {
                Some(b) => {
                    o.insert("bm".into(), json!(b));
                }
                None => self.warn(format!(
                    "« {} » : mode de fusion {:?} remplacé par Normal",
                    l.name, l.blend
                )),
            }
            if !l.effects.is_empty() {
                self.warn(format!("« {} » : effets ignorés", l.name));
            }
            o.insert("ks".into(), self.layer_ks(comp, i, &span));
            if implicit_mattes.contains(&i) {
                o.insert("td".into(), json!(1));
            }
            if let Some(m) = l.matte {
                let tt = match m.mode {
                    MatteMode::Alpha => 1,
                    MatteMode::AlphaInverted => 2,
                    MatteMode::Luma => 3,
                    MatteMode::LumaInverted => 4,
                };
                if m.mode == MatteMode::LumaInverted {
                    self.warn(format!(
                        "« {} » : cache luma inversé non lu par lottie-web (SVG)",
                        l.name
                    ));
                }
                o.insert("tt".into(), json!(tt));
                match m.layer.and_then(|id| comp.layer_index(id)) {
                    // Cache désigné : une copie de la source est placée juste au-dessus (seul
                    // cas que lisent tous les lecteurs), l'original garde son rendu propre.
                    Some(src) => designated.push((out.len(), src)),
                    None => {
                        o.insert("tp".into(), json!(i));
                    }
                }
            }
            if !l.masks.is_empty() {
                o.insert("hasMask".into(), json!(true));
                let masks: Vec<Value> = l
                    .masks
                    .iter()
                    .enumerate()
                    .map(|(k, m)| {
                        if m.feather != Property::Static(DVec2::ZERO) {
                            self.warnings
                                .insert(format!("« {} » : contour progressif de masque", l.name));
                        }
                        let mode = match m.mode {
                            MaskMode::Add => "a",
                            MaskMode::Subtract => "s",
                            MaskMode::Intersect => "i",
                            MaskMode::Lighten => "l",
                            MaskMode::Darken => "d",
                            MaskMode::Difference => "f",
                            MaskMode::None => "n",
                        };
                        // Premier masque Add inversé = Subtract (lottie-web ignore `inv` ici).
                        let (mode, inv) = if k == 0 && mode == "a" && m.inverted {
                            ("s", false)
                        } else {
                            (mode, m.inverted)
                        };
                        json!({
                            "nm": m.name.clone().unwrap_or_default(),
                            "inv": inv,
                            "mode": mode,
                            "pt": self.path(&span, tempo, &m.path),
                            "o": self.num(&span, tempo, &m.opacity, TOL_PCT),
                            "x": self.num(&span, tempo, &m.expansion, TOL_PX),
                        })
                    })
                    .collect();
                o.insert("masksProperties".into(), json!(masks));
            }
            match &l.kind {
                LayerKind::Solid(s) => {
                    let (w, h) = s.size.unwrap_or(comp.size);
                    o.insert("sc".into(), json!(hex(s.color)));
                    o.insert("sw".into(), json!(w));
                    o.insert("sh".into(), json!(h));
                }
                LayerKind::Shape(sl) => {
                    let shapes: Vec<Value> = sl
                        .groups
                        .iter()
                        .map(|g| self.group(&span, tempo, g, &l.name))
                        .collect();
                    o.insert("shapes".into(), json!(shapes));
                }
                LayerKind::Text(t) => {
                    let shapes = self.text(&span, tempo, t, &l.name);
                    o.insert("shapes".into(), json!(shapes));
                }
                LayerKind::Comp(id) => {
                    let inner = self
                        .project
                        .comp(id)
                        .ok_or_else(|| format!("précomp « {id} » introuvable"))?;
                    if stack.contains(id) {
                        return Err(format!("précomp récursive : « {id} »"));
                    }
                    if self.exported.insert(id.clone()) {
                        stack.push(id.clone());
                        let layers = self.comp_layers(inner, stack)?;
                        stack.pop();
                        self.assets.push(json!({
                            "id": id,
                            "nm": inner.name,
                            "fr": self.fps,
                            "layers": layers,
                        }));
                    }
                    o.insert("refId".into(), json!(id));
                    o.insert("w".into(), json!(inner.size.0));
                    o.insert("h".into(), json!(inner.size.1));
                    // Temps de la précomp (s) en fonction de l'image : départ, étirement, sens.
                    let tm = keyed(
                        &span,
                        span.local_t.iter().map(|t| vec![*t]).collect(),
                        0.1 / self.fps,
                    );
                    o.insert("tm".into(), tm);
                }
                _ => {}
            }
            sources.push(i);
            out.push(Value::Object(o));
        }
        for (n, (target, src)) in designated.into_iter().enumerate().rev() {
            let Some(pos) = sources.iter().position(|&k| k == src) else {
                self.warn("cache de piste dont la source n'est jamais visible : ignoré");
                continue;
            };
            let mut copy = out[pos].clone();
            let copy_ind = comp.layers.len() + 2 + n;
            if let Some(c) = copy.as_object_mut() {
                c.insert("ind".into(), json!(copy_ind));
                c.insert("td".into(), json!(1));
                c.insert("nm".into(), json!(format!("{} (cache)", l_name(&out[pos]))));
                c.remove("tt");
                c.remove("tp");
                c.remove("hd");
            }
            if let Some(t) = out[target].as_object_mut() {
                t.insert("tp".into(), json!(copy_ind));
            }
            out.insert(target, copy);
            sources.insert(target, usize::MAX);
        }
        Ok(out)
    }

    /// Transform d'un calque (expressions comprises), aplati en 2D.
    fn layer_ks(&self, comp: &Composition, i: usize, span: &Span) -> Value {
        let ev: Vec<_> = span
            .comp_t
            .iter()
            .map(|&t| layer_transform(comp, i, t, self.hook))
            .collect();
        let col = |f: &dyn Fn(&kinetik_anim::EvaluatedTransform) -> Vec<f64>, tol| {
            keyed(span, ev.iter().map(f).collect(), tol)
        };
        json!({
            "a": col(&|e| v2(e.anchor), TOL_PX),
            "p": col(&|e| v2(e.position), TOL_PX),
            "s": col(&|e| v2(e.scale), TOL_PCT),
            "r": col(&|e| vec![e.rotation], TOL_DEG),
            "o": col(&|e| vec![e.opacity], TOL_PCT),
        })
    }

    fn group(&mut self, span: &Span, tempo: Option<&Tempo>, g: &ShapeGroup, layer: &str) -> Value {
        let mut it: Vec<Value> = g
            .items
            .iter()
            .filter_map(|item| self.item(span, tempo, item, layer))
            .collect();
        let t = &g.transform;
        it.push(json!({
            "ty": "tr",
            "a": self.vec2(span, tempo, &t.anchor),
            "p": self.vec2(span, tempo, &t.position),
            "s": self.vec2(span, tempo, &t.scale),
            "r": self.num(span, tempo, &t.rotation, TOL_DEG),
            "o": self.num(span, tempo, &t.opacity, TOL_PCT),
            "sk": fixed(&[0.0]),
            "sa": fixed(&[0.0]),
        }));
        json!({ "ty": "gr", "nm": g.name.clone().unwrap_or_default(), "it": it })
    }

    fn dashes(
        &self,
        span: &Span,
        tempo: Option<&Tempo>,
        dashes: &[Property<f64>],
        offset: &Property<f64>,
    ) -> Option<Value> {
        if dashes.is_empty() {
            return None;
        }
        let mut d: Vec<Value> = dashes
            .iter()
            .enumerate()
            .map(|(k, p)| {
                json!({
                    "n": if k % 2 == 0 { "d" } else { "g" },
                    // Noms uniques : lottie-web ignore le calque si deux entrées se répètent.
                    "nm": format!(
                        "{}{}",
                        if k % 2 == 0 { "dash" } else { "gap" },
                        if k < 2 { String::new() } else { (k / 2 + 1).to_string() }
                    ),
                    "v": self.num(span, tempo, p, TOL_PX),
                })
            })
            .collect();
        d.push(json!({ "n": "o", "nm": "offset", "v": self.num(span, tempo, offset, TOL_PX) }));
        Some(json!(d))
    }

    fn item(
        &mut self,
        span: &Span,
        tempo: Option<&Tempo>,
        item: &ShapeItem,
        layer: &str,
    ) -> Option<Value> {
        let dir = |reversed: bool| if reversed { 3 } else { 1 };
        Some(match item {
            ShapeItem::Group(g) => self.group(span, tempo, g, layer),
            ShapeItem::Rect {
                size,
                position,
                roundness,
                reversed,
            } => json!({
                "ty": "rc",
                "s": self.vec2(span, tempo, size),
                "p": self.vec2(span, tempo, position),
                "r": self.num(span, tempo, roundness, TOL_PX),
                "d": dir(*reversed),
            }),
            ShapeItem::Ellipse {
                size,
                position,
                reversed,
            } => json!({
                "ty": "el",
                "s": self.vec2(span, tempo, size),
                "p": self.vec2(span, tempo, position),
                "d": dir(*reversed),
            }),
            ShapeItem::Polystar {
                kind,
                points,
                position,
                rotation,
                outer_radius,
                inner_radius,
                outer_roundness,
                inner_roundness,
                reversed,
            } => {
                let mut v = json!({
                    "ty": "sr",
                    "sy": if *kind == PolystarKind::Star { 1 } else { 2 },
                    "pt": self.num(span, tempo, points, 0.001),
                    "p": self.vec2(span, tempo, position),
                    "r": self.num(span, tempo, rotation, TOL_DEG),
                    "or": self.num(span, tempo, outer_radius, TOL_PX),
                    "os": self.num(span, tempo, outer_roundness, TOL_PCT),
                    "d": dir(*reversed),
                });
                if *kind == PolystarKind::Star {
                    v["ir"] = self.num(span, tempo, inner_radius, TOL_PX);
                    v["is"] = self.num(span, tempo, inner_roundness, TOL_PCT);
                }
                v
            }
            ShapeItem::Path { path } => json!({ "ty": "sh", "ks": self.path(span, tempo, path) }),
            ShapeItem::Fill {
                color,
                opacity,
                rule,
            } => json!({
                "ty": "fl",
                "c": self.color(span, tempo, color),
                "o": self.num(span, tempo, opacity, TOL_PCT),
                "r": if *rule == kinetik_core::FillRule::EvenOdd { 2 } else { 1 },
            }),
            ShapeItem::Stroke {
                color,
                opacity,
                width,
                cap: c,
                join: j,
                miter_limit,
                dashes,
                dash_offset,
            } => {
                let mut v = json!({
                    "ty": "st",
                    "c": self.color(span, tempo, color),
                    "o": self.num(span, tempo, opacity, TOL_PCT),
                    "w": self.num(span, tempo, width, TOL_PX),
                    "lc": cap(*c),
                    "lj": join(*j),
                    "ml": value_at(miter_limit, 0.0, tempo),
                });
                if let Some(d) = self.dashes(span, tempo, dashes, dash_offset) {
                    v["d"] = d;
                }
                v
            }
            ShapeItem::GradientFill {
                kind,
                start,
                end,
                stops,
                opacity,
                rule,
            } => json!({
                "ty": "gf",
                "t": if *kind == GradientKind::Radial { 2 } else { 1 },
                "s": self.vec2(span, tempo, start),
                "e": self.vec2(span, tempo, end),
                "g": self.gradient(span, tempo, stops),
                "o": self.num(span, tempo, opacity, TOL_PCT),
                "r": if *rule == kinetik_core::FillRule::EvenOdd { 2 } else { 1 },
                "h": fixed(&[0.0]),
                "a": fixed(&[0.0]),
            }),
            ShapeItem::GradientStroke {
                kind,
                start,
                end,
                stops,
                opacity,
                width,
                cap: c,
                join: j,
                miter_limit,
                dashes,
                dash_offset,
            } => {
                let mut v = json!({
                    "ty": "gs",
                    "t": if *kind == GradientKind::Radial { 2 } else { 1 },
                    "s": self.vec2(span, tempo, start),
                    "e": self.vec2(span, tempo, end),
                    "g": self.gradient(span, tempo, stops),
                    "o": self.num(span, tempo, opacity, TOL_PCT),
                    "w": self.num(span, tempo, width, TOL_PX),
                    "lc": cap(*c),
                    "lj": join(*j),
                    "ml": value_at(miter_limit, 0.0, tempo),
                    "h": fixed(&[0.0]),
                    "a": fixed(&[0.0]),
                });
                if let Some(d) = self.dashes(span, tempo, dashes, dash_offset) {
                    v["d"] = d;
                }
                v
            }
            ShapeItem::Repeater {
                copies,
                offset,
                composite,
                anchor,
                position,
                scale,
                rotation,
                start_opacity,
                end_opacity,
            } => json!({
                "ty": "rp",
                "c": self.num(span, tempo, copies, 0.001),
                "o": self.num(span, tempo, offset, 0.001),
                "m": if *composite == RepeaterComposite::Below { 2 } else { 1 },
                "tr": {
                    "ty": "tr",
                    "a": self.vec2(span, tempo, anchor),
                    "p": self.vec2(span, tempo, position),
                    "s": self.vec2(span, tempo, scale),
                    "r": self.num(span, tempo, rotation, TOL_DEG),
                    "so": self.num(span, tempo, start_opacity, TOL_PCT),
                    "eo": self.num(span, tempo, end_opacity, TOL_PCT),
                },
            }),
            ShapeItem::OffsetPaths {
                amount,
                join: j,
                miter_limit,
            } => json!({
                "ty": "op",
                "a": self.num(span, tempo, amount, TOL_PX),
                "lj": join(*j),
                "ml": self.num(span, tempo, miter_limit, 0.01),
            }),
            ShapeItem::RoundCorners { radius } => json!({
                "ty": "rd",
                "r": self.num(span, tempo, radius, TOL_PX),
            }),
            ShapeItem::ZigZag {
                size,
                ridges,
                smooth,
            } => json!({
                "ty": "zz",
                "s": self.num(span, tempo, size, TOL_PX),
                "r": self.num(span, tempo, ridges, 0.001),
                "pt": fixed(&[if *smooth { 2.0 } else { 1.0 }]),
            }),
            ShapeItem::PuckerBloat { amount } => json!({
                "ty": "pb",
                "a": self.num(span, tempo, amount, TOL_PCT),
            }),
            ShapeItem::Twist { angle, center } => {
                self.warn(format!("« {layer} » : Twist n'est pas lu par lottie-web"));
                json!({
                    "ty": "tw",
                    "a": self.num(span, tempo, angle, TOL_DEG),
                    "c": self.vec2(span, tempo, center),
                })
            }
            ShapeItem::MergePaths { mode } => {
                self.warn(format!(
                    "« {layer} » : Merge Paths n'est pas lu par lottie-web (Skottie et rlottie oui)"
                ));
                json!({
                "ty": "mm",
                "mm": match mode {
                    MergeMode::Merge => 1,
                    MergeMode::Add => 2,
                    MergeMode::Subtract => 3,
                    MergeMode::Intersect => 4,
                    MergeMode::Exclude => 5,
                },
                })
            }
            ShapeItem::TrimPaths {
                start,
                end,
                offset,
                mode,
            } => json!({
                "ty": "tm",
                "s": self.num(span, tempo, start, TOL_PCT),
                "e": self.num(span, tempo, end, TOL_PCT),
                "o": self.num(span, tempo, offset, TOL_DEG),
                "m": if *mode == TrimMode::Individual { 2 } else { 1 },
            }),
            ShapeItem::WigglePaths { .. } => {
                self.warn(format!("« {layer} » : Wiggle Paths ignoré"));
                return None;
            }
        })
    }

    /// Texte → un groupe de formes par caractère, animé image par image.
    fn text(
        &mut self,
        span: &Span,
        tempo: Option<&Tempo>,
        t: &TextLayer,
        name: &str,
    ) -> Vec<Value> {
        let t0 = span.local_t[0];
        let size = value_at(&t.size, t0, tempo);
        if size <= 0.0 || t.text.is_empty() {
            return Vec::new();
        }
        if t.size.is_animated() || t.tracking.is_animated() {
            self.warn(format!(
                "« {name} » : taille et interlettrage du texte figés à leur première valeur"
            ));
        }
        let style = TextStyle {
            text: &t.text,
            font: &t.font,
            weight: t.weight,
            italic: t.italic,
            size,
            tracking: value_at(&t.tracking, t0, tempo),
            leading: t.leading,
            align: t.align,
            vertical: t.vertical,
            box_size: t.box_size,
        };
        let layout = layout_text(self.fonts, &style);
        let infos: Vec<CharInfo> = layout
            .chars
            .iter()
            .map(|c| CharInfo {
                is_space: c.is_space,
                word: c.word,
                line: c.line,
            })
            .collect();
        // États par image.
        let mut frames = Vec::with_capacity(span.local_t.len());
        for &lt in &span.local_t {
            let fill = t.fill.as_ref().map(|p| value_at(p, lt, tempo));
            let stroke = t
                .stroke
                .as_ref()
                .map(|s| (value_at(&s.color, lt, tempo), value_at(&s.width, lt, tempo)));
            let f = evaluate_text(t, &infos, lt, tempo, fill, stroke.map(|s| s.0));
            frames.push((f, fill, stroke));
        }
        let fx = frames.iter().map(|(f, _, _)| &f.effects);
        let mut unsupported = Vec::new();
        if fx
            .clone()
            .any(|e| e.reveal.is_some() || e.fill_reveal.is_some())
        {
            unsupported.push("révélation");
        }
        if fx.clone().any(|e| e.block.is_some() || e.cursor.is_some()) {
            unsupported.push("bloc et curseur");
        }
        let states = || frames.iter().flat_map(|(f, _, _)| f.chars.iter());
        if states().any(|s| s.blur > 0.1) {
            unsupported.push("flou par caractère");
        }
        if states().any(|s| s.replace.is_some() || s.char_offset != 0) {
            unsupported.push("substitution de caractères");
        }
        if !unsupported.is_empty() {
            self.warn(format!(
                "« {name} » : texte sans équivalent Lottie : {}",
                unsupported.join(", ")
            ));
        }
        let text_box = layout.bounds();
        let tb = (text_box.x0, text_box.y0, text_box.x1, text_box.y1);
        let mut groups = Vec::new();
        for (i, c) in layout.chars.iter().enumerate() {
            if c.glyphs.is_empty() {
                continue;
            }
            let mut items: Vec<Value> = Vec::new();
            for g in &c.glyphs {
                let Some(outline) = self.fonts.glyph_outline(&g.font, g.id) else {
                    continue;
                };
                let s = g.scale(size);
                let at = c.origin + g.offset;
                for p in glyph_paths(&outline, |q| at + q * s) {
                    items.push(json!({ "ty": "sh", "ks": { "a": 0, "k": path_json(&p) } }));
                }
            }
            if items.is_empty() {
                continue;
            }
            let state = |k: usize| frames[k].0.chars.get(i);
            // Fond : couleur imposée par un animator, sinon dégradé ou couleur du calque.
            let fill_samples: Vec<Option<Color>> = frames
                .iter()
                .map(|(f, fill, _)| f.chars.get(i).and_then(|s| s.fill).or(*fill))
                .collect();
            let fill = match (&t.gradient, fill_samples.iter().all(Option::is_none)) {
                (Some(g), true) => {
                    let cb = (c.bounds.x0, c.bounds.y0, c.bounds.x1, c.bounds.y1);
                    let (s, e) = css_line(if g.per_char { cb } else { tb }, g.angle);
                    Some(json!({
                        "ty": "gf", "t": 1,
                        "s": fixed(&v2(s)), "e": fixed(&v2(e)),
                        "g": self.gradient(span, tempo, &g.stops),
                        "o": fixed(&[100.0]), "r": 1,
                        "h": fixed(&[0.0]), "a": fixed(&[0.0]),
                    }))
                }
                (_, true) => None,
                (_, false) => Some(json!({
                    "ty": "fl",
                    "c": keyed(
                        span,
                        fill_samples.iter().map(|c| srgb(c.unwrap_or(Color::WHITE))).collect(),
                        TOL_COLOR,
                    ),
                    "o": fixed(&[100.0]),
                    "r": 1,
                })),
            };
            let stroke = t.stroke.as_ref().map(|st| {
                let colors = (0..frames.len())
                    .map(|k| {
                        let base = frames[k].2.map_or(Color::BLACK, |s| s.0);
                        srgb(state(k).and_then(|s| s.stroke).unwrap_or(base))
                    })
                    .collect();
                let widths = (0..frames.len())
                    .map(|k| {
                        let base = frames[k].2.map_or(0.0, |s| s.1);
                        vec![base + state(k).map_or(0.0, |s| s.stroke_width)]
                    })
                    .collect();
                (
                    st.over_fill,
                    json!({
                        "ty": "st",
                        "c": keyed(span, colors, TOL_COLOR),
                        "o": fixed(&[100.0]),
                        "w": keyed(span, widths, TOL_PX),
                        "lc": 2, "lj": 2, "ml": 4,
                    }),
                )
            });
            // Ordre Lottie : le premier élément est dessiné au-dessus.
            match stroke {
                Some((true, st)) => items.extend([Some(st), fill].into_iter().flatten()),
                Some((false, st)) => items.extend([fill, Some(st)].into_iter().flatten()),
                None => items.extend(fill),
            }
            // Transform du caractère : pivot, décalage d'interlettrage, état de l'animator.
            let pivot = match t.char_origin {
                Some(f) => DVec2::new(
                    c.bounds.x0 + f.x * c.bounds.width(),
                    c.bounds.y0 + f.y * c.bounds.height(),
                ),
                None if layout.vertical => DVec2::new(c.origin.x, c.origin.y + c.advance / 2.0),
                None => DVec2::new(c.origin.x + c.advance / 2.0, c.origin.y),
            };
            let shifts: Vec<DVec2> = frames
                .iter()
                .map(|(f, _, _)| {
                    let s = tracking_shift(&layout, f, t.align, i);
                    if layout.vertical {
                        DVec2::new(0.0, s)
                    } else {
                        DVec2::new(s, 0.0)
                    }
                })
                .collect();
            let col = |g: &dyn Fn(usize, &kinetik_anim::CharState) -> Vec<f64>, tol| {
                let samples = (0..frames.len())
                    .map(|k| state(k).map_or_else(|| g(k, &Default::default()), |s| g(k, s)))
                    .collect();
                keyed(span, samples, tol)
            };
            items.push(json!({
                "ty": "tr",
                "a": col(&|_, s| v2(pivot + s.anchor), TOL_PX),
                "p": col(&|k, s| v2(shifts[k] + pivot + s.offset), TOL_PX),
                "s": col(&|_, s| v2(s.scale * 100.0), TOL_PCT),
                "r": col(&|_, s| vec![s.rotation], TOL_DEG),
                "o": col(&|_, s| vec![if s.is_hidden() { 0.0 } else { s.opacity * 100.0 }], TOL_PCT),
                "sk": col(&|_, s| vec![-s.skew], TOL_DEG),
                "sa": col(&|_, s| vec![-s.skew_axis], TOL_DEG),
            }));
            groups.push(json!({ "ty": "gr", "nm": c.text, "it": items }));
        }
        // Échelle globale (Kinetic hit) autour du centre du texte.
        let center = DVec2::new((tb.0 + tb.2) / 2.0, (tb.1 + tb.3) / 2.0);
        let scale = keyed(
            span,
            frames
                .iter()
                .map(|(f, _, _)| v2(DVec2::splat(f.effects.scale * 100.0)))
                .collect(),
            TOL_PCT,
        );
        groups.push(json!({
            "ty": "tr",
            "a": fixed(&v2(center)), "p": fixed(&v2(center)), "s": scale,
            "r": fixed(&[0.0]), "o": fixed(&[100.0]),
            "sk": fixed(&[0.0]), "sa": fixed(&[0.0]),
        }));
        vec![json!({ "ty": "gr", "nm": name, "it": groups })]
    }
}

fn l_name(v: &Value) -> String {
    v.get("nm")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Décalage d'interlettrage animé du caractère `i` (même règle que le rendu : chaque caractère
/// pousse les suivants de sa ligne, puis la ligne est réalignée).
fn tracking_shift(
    layout: &TextLayout,
    frame: &kinetik_anim::TextFrame,
    align: kinetik_core::TextAlign,
    i: usize,
) -> f64 {
    let Some(target) = layout.chars.get(i) else {
        return 0.0;
    };
    let (mut before, mut total) = (0.0, 0.0);
    for (k, (c, s)) in layout.chars.iter().zip(&frame.chars).enumerate() {
        if c.line != target.line {
            continue;
        }
        let d = s.tracking / 1000.0 * layout.size;
        if k < i {
            before += d;
        }
        total += d;
    }
    let factor = match align {
        kinetik_core::TextAlign::Left => 0.0,
        kinetik_core::TextAlign::Center => 0.5,
        kinetik_core::TextAlign::Right => 1.0,
    };
    before - factor * total
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    fn simplify_keeps_only_corners() {
        // Rampe 0 → 10 sur 10 images puis palier : 3 clés suffisent.
        let s: Vec<Vec<f64>> = (0..=20).map(|k| vec![f64::from(k.min(10))]).collect();
        assert_eq!(simplify(&s, 1e-9), vec![0, 10, 20]);
        // Courbe : toutes les clés gardées reproduisent les échantillons à la tolérance.
        let s: Vec<Vec<f64>> = (0..=30)
            .map(|k| vec![(f64::from(k) / 30.0).powi(3) * 100.0])
            .collect();
        let keep = simplify(&s, 0.05);
        assert!(keep.len() > 3 && keep.len() < 31, "{keep:?}");
        for w in keep.windows(2) {
            for m in w[0]..=w[1] {
                let u = (m - w[0]) as f64 / (w[1] - w[0]) as f64;
                let v = s[w[0]][0] + (s[w[1]][0] - s[w[0]][0]) * u;
                assert!((v - s[m][0]).abs() <= 0.05 + 1e-12);
            }
        }
    }

    #[test]
    fn css_line_matches_css() {
        // 90° : de gauche à droite sur toute la largeur.
        let (s, e) = css_line((0.0, 0.0, 200.0, 100.0), 90.0);
        assert!((s - DVec2::new(0.0, 50.0)).length() < 1e-9, "{s}");
        assert!((e - DVec2::new(200.0, 50.0)).length() < 1e-9, "{e}");
        // 180° : de haut en bas.
        let (s, e) = css_line((0.0, 0.0, 200.0, 100.0), 180.0);
        assert!((s - DVec2::new(100.0, 0.0)).length() < 1e-9);
        assert!((e - DVec2::new(100.0, 100.0)).length() < 1e-9);
    }

    #[test]
    fn glyph_contours_become_closed_paths() {
        let mut b = BezPath::new();
        b.move_to((0.0, 0.0));
        b.line_to((10.0, 0.0));
        b.quad_to((10.0, 10.0), (0.0, 10.0));
        b.line_to((0.0, 0.0));
        b.close_path();
        let paths = glyph_paths(&b, |q| q * 2.0);
        assert_eq!(paths.len(), 1);
        let p = &paths[0];
        assert!(p.closed);
        // Le sommet final confondu avec le premier est fusionné.
        assert_eq!(p.vertices.len(), 3);
        // Quadratique → cubique : poignées aux 2/3 vers le point de contrôle.
        assert!((p.vertices[1].out_tangent - DVec2::new(0.0, 40.0 / 3.0)).length() < 1e-9);
        assert!((p.vertices[2].in_tangent - DVec2::new(40.0 / 3.0, 0.0)).length() < 1e-9);
    }
}
