//! Templates de typographie cinétique et assistant « paroles → animation »
//! (`docs/product/style-kinetic-guide.md`).
//!
//! [`generate`] construit un projet complet à partir de lignes de paroles et d'un tempo : une
//! scène (précomp) par ligne, calée sur des mesures entières, puis une carte titre. Chaque mot
//! entre sur un quart de temps ; le mot le plus long est le héros de sa ligne. Tout est en beats :
//! changer le BPM recale le montage. Pure : aucune E/S (l'analyse de la musique est faite par
//! l'appelant).

pub mod style;

use glam::DVec2;
use kinetik_core::{
    BlendMode, Color, CompAudio, Composition, Ease, EasingFn, Effect, FrameRate, Gradient,
    Keyframe, Layer, LayerId, LayerKind, LineCap, LineJoin, MotionBlur, Path, Project, Property,
    ShapeGroup, ShapeItem, ShapeLayer, SolidLayer, Tempo, TextAnimator, TextGradient, TextLayer,
    TextPreset, TextStroke, Transform, TrimMode,
};
use kinetik_text::{FontDb, TextStyle, layout_text};
pub use style::{Layout, Style};

/// Demande à l'assistant.
#[derive(Debug, Clone)]
pub struct Request {
    pub style: Style,
    /// Une ligne par phrase.
    pub lyrics: Vec<String>,
    /// Titre de la carte de fin (sinon la première ligne).
    pub title: Option<String>,
    pub bpm: f64,
    pub beats_per_bar: u8,
    /// Durée du montage en secondes (arrondie à la mesure).
    pub seconds: f64,
    pub size: (u32, u32),
    /// Musique : chemin (asset) et position dans le fichier du temps 0 (un temps fort).
    pub music: Option<(String, f64)>,
}

impl Request {
    pub fn new(style: Style, lyrics: Vec<String>, bpm: f64) -> Self {
        Self {
            style,
            lyrics,
            title: None,
            bpm,
            beats_per_bar: 4,
            seconds: 20.0,
            size: (1920, 1080),
            music: None,
        }
    }
}

fn col(hex: &str) -> Color {
    Color::from_hex(hex).unwrap_or(Color::BLACK)
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// Keyframes en beats ; easing du segment qui arrive.
fn kf<T: Clone>(keys: &[(f64, T, EasingFn)]) -> Property<T> {
    Property::Animated(
        keys.iter()
            .enumerate()
            .map(|(i, (b, val, e))| {
                let k = Keyframe::at_beats(*b, val.clone());
                if i == 0 {
                    k
                } else {
                    k.ease_in(Ease::Named(*e))
                }
            })
            .collect(),
    )
}

/// Preset d'un template (`{a}` remplacé par le départ en beats `at`).
pub fn preset(template: &str, at: f64) -> Option<TextAnimator> {
    let src = template.replace("{a}", &format!("{at:?}"));
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str::<TextPreset>(&src)
        .ok()
        .map(TextAnimator::Preset)
}

/// Vrai si le texte est japonais (kana, kanji) : polices japonaises, découpe sans espaces.
pub fn is_cjk(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{FF00}'..='\u{FFEF}'))
}

/// Mots d'une ligne : séparés par des espaces, ou (japonais) groupes de deux caractères, la
/// ponctuation restant collée au mot qui la précède.
pub fn words(line: &str) -> Vec<String> {
    if !is_cjk(line) || line.contains(' ') {
        return line.split_whitespace().map(str::to_owned).collect();
    }
    let punct = |c: char| "、。！？!?,.・…」』）".contains(c);
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in line.chars().filter(|c| !c.is_whitespace()) {
        if punct(c) || cur.chars().count() < 2 {
            cur.push(c);
        } else {
            out.push(std::mem::take(&mut cur));
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        // Un caractère seul en fin de ligne rejoint le mot précédent (« すべ » + « て »).
        if cur.chars().all(punct) || cur.chars().count() == 1 {
            if let Some(last) = out.last_mut() {
                last.push_str(&cur);
            }
        } else {
            out.push(cur);
        }
    }
    out
}

/// Constructeur des calques d'une comp (ordre de dessin : le dernier ajouté est au-dessus).
struct Comp {
    layers: Vec<Layer>,
    next: u32,
    /// Parent des calques de contenu (caméra).
    world: Option<LayerId>,
}

impl Comp {
    fn new() -> Self {
        Self {
            layers: Vec::new(),
            next: 0,
            world: None,
        }
    }

    fn push(&mut self, mut l: Layer) -> LayerId {
        self.next += 1;
        let id = LayerId(self.next);
        l.id = Some(id);
        if l.parent.is_none() && !matches!(l.kind, LayerKind::Null) {
            l.parent = self.world;
        }
        self.layers.push(l);
        id
    }

    fn finish(self, name: &str, size: (u32, u32), beats: f64, bpm: f64, bg: Color) -> Composition {
        let mut c = Composition::new(name, size, FrameRate(30, 1), beats * 60.0 / bpm);
        c.bg = bg;
        c.tempo = Some(Tempo::new(bpm, 0.0, 4));
        c.layers = self.layers.into_iter().rev().collect();
        c
    }
}

fn shape(name: &str, pos: DVec2, items: Vec<ShapeItem>) -> Layer {
    Layer::new(
        name,
        LayerKind::Shape(ShapeLayer {
            groups: vec![ShapeGroup::new(items)],
        }),
    )
    .with_transform(Transform::at(pos))
}

fn stroke(c: Color, w: f64) -> ShapeItem {
    ShapeItem::Stroke {
        color: c.into(),
        opacity: 100.0.into(),
        width: w.into(),
        cap: LineCap::Round,
        join: LineJoin::Round,
        miter_limit: 4.0.into(),
        dashes: Vec::new(),
        dash_offset: 0.0.into(),
    }
}

/// Apparition d'un élément : échelle 0 → 100 % (outBack) à partir de `at`.
fn pop_in(l: &mut Layer, at: f64) {
    l.in_beats = Some(at);
    l.transform.scale = kf(&[
        (at, v(0.0, 0.0), EasingFn::Linear),
        (at + 0.5, v(100.0, 100.0), EasingFn::OutBackStrong),
    ]);
}

/// Mot à placer.
struct Word {
    text: String,
    font: &'static str,
    weight: f64,
    size: f64,
    width: f64,
}

/// Générateur d'un projet.
struct Gen<'a> {
    req: &'a Request,
    fonts: &'a mut FontDb,
    cjk: bool,
    w: f64,
    h: f64,
}

impl Gen<'_> {
    fn font(&self, f: style::Font) -> &'static str {
        if self.cjk { f.jp } else { f.latin }
    }

    fn measure(&mut self, text: &str, font: &str, weight: f64, size: f64) -> f64 {
        let style = TextStyle {
            weight,
            ..TextStyle::new(text, font, size)
        };
        let l = layout_text(self.fonts, &style);
        l.chars.iter().map(|c| c.bounds.x1).fold(0.0, f64::max)
    }

    /// Taille pour que `text` tienne dans `max_w`, au plus `max`.
    fn fit(&mut self, text: &str, font: &'static str, weight: f64, max: f64, max_w: f64) -> Word {
        let w1 = self.measure(text, font, weight, 100.0).max(1.0);
        let size = (max_w / w1 * 100.0).min(max).max(24.0);
        Word {
            text: text.to_owned(),
            font,
            weight,
            size,
            width: w1 * size / 100.0,
        }
    }

    /// Calque texte (origine : ligne de base à gauche, ou centre si `center`).
    #[allow(clippy::too_many_arguments, reason = "description d'un mot")]
    fn text(
        &self,
        w: &Word,
        pos: DVec2,
        color: Color,
        preset_src: &str,
        at: f64,
        center: bool,
        hero: bool,
    ) -> Layer {
        let mut t = TextLayer::new(w.text.clone(), w.font, w.size);
        t.weight = w.weight;
        t.fill = Some(color.into());
        t.char_origin = Some(v(0.5, 0.7));
        if center {
            t.align = kinetik_core::TextAlign::Center;
        }
        let s = &self.req.style;
        if hero {
            if let Some(g) = s.hero_gradient {
                t.gradient = Some(TextGradient {
                    stops: Gradient(vec![(0.0, col(g[0])), (0.5, col(g[1])), (1.0, col(g[2]))])
                        .into(),
                    angle: 180.0,
                    per_char: true,
                });
            }
            if let Some((c, width)) = s.hero_stroke {
                t.stroke = Some(TextStroke {
                    color: col(c).into(),
                    width: width.into(),
                    over_fill: true,
                });
            }
        }
        if let Some(a) = preset(preset_src, at) {
            t.animators.push(a);
        }
        let mut l = Layer::new(w.text.clone(), LayerKind::Text(Box::new(t)))
            .with_transform(Transform::at(pos));
        if hero && s.hero_glow {
            l.effects.push(Effect::Glow {
                threshold: 55.0.into(),
                radius: 18.0.into(),
                intensity: 0.8.into(),
            });
        }
        l
    }

    fn caption(&mut self, text: &str, pos: DVec2, at: f64) -> Layer {
        let s = &self.req.style;
        let font = self.font(s.caption);
        let w = Word {
            text: text.to_owned(),
            font,
            weight: s.caption.weight,
            size: 13.0,
            width: 0.0,
        };
        let mut l = self.text(
            &w,
            pos,
            col(s.muted),
            "Typewriter(start_beats: {a}, stagger_beats: 0.03, cursor: false)",
            at,
            false,
            false,
        );
        l.in_beats = Some(at);
        l
    }

    /// Scène d'une ligne (précomp de `beats` temps).
    fn line_scene(&mut self, k: usize, line: &str, beats: f64) -> Composition {
        let s = self.req.style.clone();
        let mut c = Comp::new();
        if s.camera {
            // Caméra « snap & drift » : à-coup sur chaque mesure, dérive lente, pulsation des
            // temps (expression), légère rotation.
            let mut cam = Layer::new("caméra", LayerKind::Null);
            let center = v(self.w / 2.0, self.h / 2.0);
            cam.transform.anchor = center.into();
            let bar = f64::from(self.req.beats_per_bar);
            let mut pos = Vec::new();
            let mut rot = Vec::new();
            let mut b = 0.0;
            let mut i = 0;
            while b <= beats + 1e-9 {
                let dir = if (k + i) % 2 == 0 { 1.0 } else { -1.0 };
                // En portrait, l'image est étroite : la dérive horizontale est réduite et
                // revient en arrière une mesure sur deux.
                let p = if self.h > self.w * 1.2 {
                    center
                        + v(
                            if i % 2 == 0 { -12.0 } else { 12.0 },
                            18.0 * dir - 10.0 * i as f64,
                        )
                } else {
                    center + v(-40.0 * i as f64, 18.0 * dir)
                };
                let drift = if self.h > self.w * 1.2 {
                    v(0.0, -18.0)
                } else {
                    v(-30.0, 0.0)
                };
                pos.push((b, p, EasingFn::Snap));
                pos.push((b + bar - 0.5, p + drift, EasingFn::Linear));
                rot.push((b, 0.8 * dir, EasingFn::Snap));
                b += bar;
                i += 1;
            }
            pos.truncate(pos.len().saturating_sub(1));
            cam.transform.position = kf(&pos);
            cam.transform.rotation = kf(&rot);
            cam.expressions.insert(
                "transform.scale".into(),
                "k = 1.02 + 0.009*onBeat() + (Math.floor(beat) % 4 == 2 ? 0.009*onBeat() : 0); \
                 [100*k, 100*k]"
                    .into(),
            );
            c.world = Some(c.push(cam));
        }
        let ws = words(line);
        let hero = ws
            .iter()
            .enumerate()
            .max_by_key(|(i, w)| (w.chars().count(), *i))
            .map_or(0, |(i, _)| i);
        // Entrées sur des quarts de temps, réparties sur les 3/5 de la scène.
        let span = (beats * 0.6).max(1.0);
        let at = |j: usize| ((j as f64 * span / ws.len().max(1) as f64) * 4.0).round() / 4.0;
        match s.layout {
            style::Layout::Collage => self.collage(&mut c, k, &ws, hero, &at, beats),
            style::Layout::Grid => self.grid(&mut c, k, &ws, hero, &at),
            style::Layout::Stack => self.stack(&mut c, k, &ws, hero, &at),
            style::Layout::Center => self.center(&mut c, &ws, beats),
        }
        c.finish(
            &format!("Ligne {}", k + 1),
            self.req.size,
            beats,
            self.req.bpm,
            Color::TRANSPARENT,
        )
    }

    fn collage(
        &mut self,
        c: &mut Comp,
        k: usize,
        ws: &[String],
        hero: usize,
        at: &dyn Fn(usize) -> f64,
        beats: f64,
    ) {
        let s = self.req.style.clone();
        let (w, h) = (self.w, self.h);
        let [a0, a1, a2] = s.accents;
        // Portrait (9:16) : héros sur toute la largeur, soutiens empilés une ligne chacun,
        // décors en bas de l'image (le haut reçoit les mots).
        let portrait = h > w * 1.2;
        let squares = if portrait {
            v(w * 0.56, h * 0.76)
        } else {
            v(w * 0.12, h * 0.18)
        };
        // Carrés superposés (jaune / encre / bleu) qui pivotent en apparaissant.
        for (i, (dx, color)) in [(0.0, a2), (90.0, s.ink), (180.0, a1)].iter().enumerate() {
            let mut sq = shape(
                "carré",
                squares + v(*dx, *dx),
                vec![
                    ShapeItem::rect(v(220.0, 220.0), DVec2::ZERO, 0.0),
                    ShapeItem::fill(col(color)),
                ],
            );
            let t0 = i as f64 * 0.25;
            pop_in(&mut sq, t0);
            sq.transform.rotation = kf(&[
                (t0, -20.0 + 15.0 * i as f64, EasingFn::Linear),
                (t0 + 0.8, 0.0, EasingFn::OutExpo),
            ]);
            c.push(sq);
        }
        // Mots : héros géant au centre, soutiens au-dessus et au-dessous.
        let hero_font = self.font(s.hero);
        let support_font = self.font(s.support);
        let hw = if portrait {
            self.fit(&ws[hero], hero_font, s.hero.weight, 330.0, w * 0.86)
        } else {
            self.fit(&ws[hero], hero_font, s.hero.weight, 240.0, w * 0.72)
        };
        let hero_y = if portrait { h * 0.52 } else { h * 0.58 };
        let hero_x = (w - hw.width) / 2.0;
        // Barre d'accent sous le héros, zigzag qui se dessine à sa droite.
        let mut bar = shape(
            "barre",
            v(hero_x - 20.0, hero_y + 24.0),
            vec![
                ShapeItem::rect(
                    v(hw.width + 40.0, 26.0),
                    v((hw.width + 40.0) / 2.0, 0.0),
                    0.0,
                ),
                ShapeItem::fill(col(a0)),
            ],
        );
        let ta = at(hero);
        bar.in_beats = Some(ta + 0.25);
        bar.transform.scale = kf(&[
            (ta + 0.25, v(0.0, 100.0), EasingFn::Linear),
            (ta + 0.95, v(100.0, 100.0), EasingFn::OutExpo),
        ]);
        c.push(bar);
        let zig = Path::polyline(
            (0..6).map(|i| v(f64::from(i) * 34.0, if i % 2 == 0 { 0.0 } else { 46.0 })),
            false,
        );
        let mut z = shape(
            "zigzag",
            v(
                (hero_x + hw.width + 30.0).min(w - 220.0),
                hero_y - hw.size * 0.55,
            ),
            vec![
                ShapeItem::Path { path: zig.into() },
                ShapeItem::TrimPaths {
                    start: 0.0.into(),
                    end: kf(&[
                        (ta + 0.5, 0.0, EasingFn::Linear),
                        (ta + 1.2, 100.0, EasingFn::InOutCubic),
                    ]),
                    offset: 0.0.into(),
                    mode: TrimMode::Simultaneous,
                },
                stroke(col(a0), 22.0),
            ],
        );
        z.in_beats = Some(ta + 0.5);
        c.push(z);
        let hl = self.text(
            &hw,
            v(hero_x, hero_y),
            col(s.ink),
            s.hero_preset,
            ta,
            false,
            true,
        );
        c.push(hl);
        // Soutiens : avant le héros au-dessus, après au-dessous, en lignes centrées.
        let mut rows: [Vec<(usize, Word)>; 2] = [Vec::new(), Vec::new()];
        for (j, t) in ws.iter().enumerate() {
            if j == hero {
                continue;
            }
            let size = if j % 2 == 0 { 120.0 } else { 92.0 };
            let ww = if portrait {
                self.fit(t, support_font, s.support.weight, size * 1.35, w * 0.8)
            } else {
                self.fit(t, support_font, s.support.weight, size, w * 0.4)
            };
            rows[usize::from(j > hero)].push((j, ww));
        }
        if portrait {
            // Au-dessus du héros, de bas en haut ; au-dessous, de haut en bas ; légèrement
            // décalés à gauche et à droite (collage).
            let mut y = hero_y - hw.size * 0.95;
            for (n, (j, ww)) in rows[0].iter().rev().enumerate() {
                let x = (w - ww.width) / 2.0 + if n % 2 == 0 { -40.0 } else { 40.0 };
                let color = if j % 3 == 1 { col(a0) } else { col(s.ink) };
                let src = s.support_presets[j % 2];
                c.push(self.text(ww, v(x.max(50.0), y), color, src, at(*j), false, false));
                y -= ww.size * 1.15;
            }
            let mut y = hero_y + 70.0 + rows[1].first().map_or(0.0, |(_, ww)| ww.size);
            for (n, (j, ww)) in rows[1].iter().enumerate() {
                let x = (w - ww.width) / 2.0 + if n % 2 == 0 { 40.0 } else { -40.0 };
                let color = if j % 3 == 1 { col(a0) } else { col(s.ink) };
                let src = s.support_presets[j % 2];
                c.push(self.text(ww, v(x.max(50.0), y), color, src, at(*j), false, false));
                y += ww.size * 1.15;
            }
            rows = [Vec::new(), Vec::new()];
        }
        for (r, row) in rows.iter().enumerate() {
            let total: f64 = row.iter().map(|(_, ww)| ww.width + 40.0).sum::<f64>() - 40.0;
            let mut x = ((w - total) / 2.0).max(80.0);
            let y = if r == 0 {
                hero_y - hw.size * 0.95
            } else {
                hero_y + 70.0 + 90.0
            };
            for (j, ww) in row {
                let color = if j % 3 == 1 { col(a0) } else { col(s.ink) };
                let src = s.support_presets[j % 2];
                let l = self.text(ww, v(x, y), color, src, at(*j), false, false);
                c.push(l);
                x += ww.width + 40.0;
            }
        }
        // Grille légère à droite (balayage) et billet fantôme qui pivote derrière.
        let mut grid_items = Vec::new();
        for i in 0..=8 {
            let x = f64::from(i) * 40.0;
            grid_items.push(ShapeItem::Path {
                path: Path::polyline([v(x, 0.0), v(x, 240.0)], false).into(),
            });
        }
        for i in 0..=6 {
            let y = f64::from(i) * 40.0;
            grid_items.push(ShapeItem::Path {
                path: Path::polyline([v(0.0, y), v(320.0, y)], false).into(),
            });
        }
        grid_items.push(stroke(col(s.muted), 1.0));
        let grid_at = if portrait {
            v(w * 0.08, h * 0.78)
        } else {
            v(w * 0.76, h * 0.62)
        };
        let mut grid = shape("grille", grid_at, grid_items);
        grid.transform.opacity = kf(&[
            (0.75, 0.0, EasingFn::Linear),
            (1.5, 35.0, EasingFn::OutCubic),
        ]);
        c.push(grid);
        let mut ghost = shape(
            "billet fantôme",
            if portrait {
                v(w * 0.3, h * 0.9)
            } else {
                v(w * 0.72, h * 0.3)
            },
            vec![
                ShapeItem::rect(v(420.0, 200.0), DVec2::ZERO, 18.0),
                stroke(col(s.muted), 2.0),
            ],
        );
        ghost.transform.opacity = kf(&[
            (0.5, 0.0, EasingFn::Linear),
            (1.4, 30.0, EasingFn::OutCubic),
        ]);
        ghost.transform.rotation = kf(&[
            (0.5, -14.0, EasingFn::Linear),
            (beats, -6.0, EasingFn::Linear),
        ]);
        c.push(ghost);
        // Légendes et sprinkles quantifiés.
        let num = format!("#{:02}.", k + 1);
        let l = self.caption(&num, v(w * 0.08, h * 0.1), 0.0);
        c.push(l);
        let l = self.caption(
            &format!("— {:.0} bpm", self.req.bpm),
            v(w * 0.78, h * 0.9),
            0.5,
        );
        c.push(l);
        let mut seed = 0x9E37_79B9u32.wrapping_mul(k as u32 + 1);
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed) / f64::from(u32::MAX)
        };
        for i in 0..18 {
            let p = v(80.0 + rnd() * (w - 160.0), 80.0 + rnd() * (h - 160.0));
            let t0 = (rnd() * beats * 0.8 * 4.0).round() / 4.0;
            let item = match i % 4 {
                0 => vec![
                    ShapeItem::Ellipse {
                        size: v(10.0, 10.0).into(),
                        position: DVec2::ZERO.into(),
                        reversed: false,
                    },
                    ShapeItem::fill(col(s.ink)),
                ],
                1 => vec![
                    ShapeItem::rect(v(34.0, 5.0), DVec2::ZERO, 0.0),
                    ShapeItem::fill(col(a0)),
                ],
                2 => vec![
                    ShapeItem::Path {
                        path: Path::polyline([v(-9.0, 9.0), v(9.0, -9.0), v(-3.0, -9.0)], false)
                            .into(),
                    },
                    stroke(col(s.ink), 2.0),
                ],
                _ => vec![
                    ShapeItem::Polystar {
                        kind: kinetik_core::PolystarKind::Star,
                        points: 4.0.into(),
                        position: DVec2::ZERO.into(),
                        rotation: 0.0.into(),
                        outer_radius: 12.0.into(),
                        inner_radius: 3.0.into(),
                        outer_roundness: 0.0.into(),
                        inner_roundness: 0.0.into(),
                        reversed: false,
                    },
                    ShapeItem::fill(col(a1)),
                ],
            };
            let mut l = shape("sprinkle", p, item);
            pop_in(&mut l, t0);
            c.push(l);
        }
    }

    fn grid(
        &mut self,
        c: &mut Comp,
        k: usize,
        ws: &[String],
        hero: usize,
        at: &dyn Fn(usize) -> f64,
    ) {
        let s = self.req.style.clone();
        let (w, h) = (self.w, self.h);
        // Grille de 12 colonnes et bandeau rouge.
        let mut lines = Vec::new();
        for i in 0..=12 {
            let x = 120.0 + f64::from(i) * (w - 240.0) / 12.0;
            lines.push(ShapeItem::Path {
                path: Path::polyline([v(x, 60.0), v(x, h - 60.0)], false).into(),
            });
        }
        lines.push(stroke(col("#DADAD6"), 1.0));
        let mut g = shape("grille", DVec2::ZERO, lines);
        g.transform.opacity = kf(&[
            (0.0, 0.0, EasingFn::Linear),
            (0.5, 100.0, EasingFn::OutCubic),
        ]);
        c.push(g);
        let mut band = shape(
            "bandeau",
            v(120.0, h * 0.2),
            vec![
                ShapeItem::rect(v(w * 0.3, 18.0), v(w * 0.15, 0.0), 0.0),
                ShapeItem::fill(col(s.accents[0])),
            ],
        );
        band.transform.scale = kf(&[
            (0.0, v(0.0, 100.0), EasingFn::Linear),
            (0.7, v(100.0, 100.0), EasingFn::OutExpo),
        ]);
        c.push(band);
        let l = self.caption(&format!("{:02}", k + 1), v(w - 200.0, h * 0.2), 0.0);
        c.push(l);
        let hero_font = self.font(s.hero);
        let support_font = self.font(s.support);
        let mut y = h * 0.36;
        for (j, t) in ws.iter().enumerate() {
            let (font, weight, size) = if j == hero {
                (hero_font, s.hero.weight, 210.0)
            } else {
                (support_font, s.support.weight, 84.0)
            };
            let ww = self.fit(t, font, weight, size, w - 240.0);
            y += ww.size * 0.95;
            if y > h - 80.0 {
                break;
            }
            let src = if j == hero {
                s.hero_preset
            } else {
                s.support_presets[j % 2]
            };
            let color = if j == hero {
                col(s.ink)
            } else {
                col("#3A3A3A")
            };
            let l = self.text(&ww, v(120.0, y), color, src, at(j), false, j == hero);
            c.push(l);
        }
    }

    fn stack(
        &mut self,
        c: &mut Comp,
        k: usize,
        ws: &[String],
        hero: usize,
        at: &dyn Fn(usize) -> f64,
    ) {
        let s = self.req.style.clone();
        let (w, h) = (self.w, self.h);
        let font = self.font(s.hero);
        // Barres noires et repère.
        for (i, (y, len)) in [(90.0, 0.55), (h - 110.0, 0.3)].iter().enumerate() {
            let mut b = shape(
                "barre",
                v(80.0, *y),
                vec![
                    ShapeItem::rect(v(w * len, 16.0), v(w * len / 2.0, 0.0), 0.0),
                    ShapeItem::fill(col(s.ink)),
                ],
            );
            b.transform.scale = kf(&[
                (i as f64 * 0.5, v(0.0, 100.0), EasingFn::Linear),
                (i as f64 * 0.5 + 0.25, v(100.0, 100.0), EasingFn::Linear),
            ]);
            c.push(b);
        }
        let l = self.caption(
            &format!("[{:02}] {:.0} BPM", k + 1, self.req.bpm),
            v(w - 420.0, 140.0),
            0.0,
        );
        c.push(l);
        let mut y = 230.0;
        for (j, t) in ws.iter().enumerate() {
            let text = if self.cjk {
                t.clone()
            } else {
                t.to_uppercase()
            };
            let size = if j == hero { 190.0 } else { 96.0 };
            let ww = self.fit(&text, font, s.hero.weight, size, w - 160.0);
            y += ww.size;
            if y > h - 130.0 {
                break;
            }
            let src = if j == hero {
                s.hero_preset
            } else {
                s.support_presets[j % 2]
            };
            let color = if j == hero {
                col(s.ink)
            } else {
                col(s.accents[1])
            };
            let l = self.text(&ww, v(80.0, y), color, src, at(j), false, j == hero);
            c.push(l);
            y += 18.0;
        }
    }

    fn center(&mut self, c: &mut Comp, ws: &[String], beats: f64) {
        let s = self.req.style.clone();
        let (w, h) = (self.w, self.h);
        let font = self.font(s.hero);
        let n = ws.len().max(1);
        let step = (beats / n as f64).max(0.5);
        for (j, t) in ws.iter().enumerate() {
            let a = ((j as f64 * step) * 4.0).round() / 4.0;
            let ww = self.fit(t, font, s.hero.weight, 260.0, w * 0.8);
            let mut l = self.text(
                &ww,
                v(w / 2.0, h / 2.0 + ww.size * 0.3),
                col(s.ink),
                s.hero_preset,
                a,
                true,
                true,
            );
            l.in_beats = Some(a);
            if j + 1 < n {
                l.out_beats = Some(((j + 1) as f64 * step * 4.0).round() / 4.0);
            }
            c.push(l);
        }
    }

    /// Carte titre de fin.
    fn end_card(&mut self, beats: f64) -> Composition {
        let s = self.req.style.clone();
        let mut c = Comp::new();
        let mut bg = Layer::new(
            "fond",
            LayerKind::Solid(SolidLayer {
                color: col(s.end_bg),
                size: None,
            }),
        );
        bg.transform.opacity = 100.0.into();
        c.push(bg);
        let title = self
            .req
            .title
            .clone()
            .or_else(|| self.req.lyrics.first().cloned())
            .unwrap_or_else(|| "Kinetik".into());
        let font = self.font(s.support);
        // En portrait, le titre est plus grand : l'image est vue sur un téléphone.
        let size = if self.h > self.w * 1.2 { 124.0 } else { 84.0 };
        let mut ww = self.fit(&title, font, s.support.weight, size, self.w * 0.8);
        ww.width = 0.0;
        let mut l = self.text(
            &ww,
            v(self.w / 2.0, self.h / 2.0),
            col(s.end_ink),
            "Rise(start_beats: {a}, stagger_beats: 0.045, duration_beats: 1.2, distance: 0.13, blur: 10.0, skew: 0.0, fade: 2.5)",
            0.15,
            true,
            false,
        );
        if let LayerKind::Text(t) = &mut l.kind {
            t.tracking = 250.0.into();
        }
        c.push(l);
        let mut rule = shape(
            "filet",
            v(self.w / 2.0, self.h / 2.0 + 50.0),
            vec![
                ShapeItem::rect(v(160.0, 1.5), DVec2::ZERO, 0.0),
                ShapeItem::fill(col(s.muted)),
            ],
        );
        rule.transform.scale = kf(&[
            (0.7, v(0.0, 100.0), EasingFn::Linear),
            (1.9, v(100.0, 100.0), EasingFn::OutExpo),
        ]);
        c.push(rule);
        c.finish("Fin", self.req.size, beats, self.req.bpm, col(s.end_bg))
    }
}

/// Projet complet : une précomp par ligne de paroles, sur des mesures entières, puis la carte
/// titre (une mesure). Comp principale `main`.
pub fn generate(req: &Request, fonts: &mut FontDb) -> Project {
    let lines: Vec<String> = req
        .lyrics
        .iter()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    let bar = f64::from(req.beats_per_bar.max(1));
    let total = ((req.seconds * req.bpm / 60.0 / bar).round().max(2.0)) * bar;
    let end = bar;
    let n = lines.len().max(1);
    let per = (((total - end) / n as f64 / bar).floor() * bar).max(bar);
    let mut builder = Gen {
        req,
        fonts,
        cjk: lines.iter().any(|l| is_cjk(l)),
        w: f64::from(req.size.0),
        h: f64::from(req.size.1),
    };
    let s = req.style.clone();
    let mut project = Project::new();
    let mut main = Comp::new();
    let mut cuts = Vec::new();
    let mut start = 0.0;
    for (k, line) in lines.iter().enumerate() {
        let len = if k + 1 == n {
            (total - end - start).max(bar)
        } else {
            per
        };
        let comp = builder.line_scene(k, line, len);
        let id = format!("ligne-{}", k + 1);
        project.comps.insert(id.clone(), comp);
        let mut l = Layer::new(format!("Ligne {} — {line}", k + 1), LayerKind::Comp(id));
        l.start_beats = Some(start);
        l.in_beats = Some(start);
        l.out_beats = Some(start + len);
        l.switches.motion_blur = true;
        main.push(l);
        if k > 0 {
            cuts.push(start);
        }
        start += len;
    }
    let card = builder.end_card(end);
    project.comps.insert("fin".into(), card);
    let mut l = Layer::new("Carte titre", LayerKind::Comp("fin".into()));
    l.start_beats = Some(start);
    l.in_beats = Some(start);
    l.transform.opacity = kf(&[
        (end - 0.8, 100.0, EasingFn::Linear),
        (end, 0.0, EasingFn::InCubic),
    ]);
    main.push(l);
    cuts.push(start);
    if let Some(f) = s.flash {
        let mut flash = Layer::new(
            "éclair",
            LayerKind::Solid(SolidLayer {
                color: col(f),
                size: None,
            }),
        );
        let mut keys = vec![(0.0, 0.0, EasingFn::Linear)];
        for c in &cuts {
            keys.push((c - 1e-4, 0.0, EasingFn::Linear));
            keys.push((*c, 55.0, EasingFn::Linear));
            keys.push((c + bar / 12.0, 0.0, EasingFn::Linear));
        }
        flash.transform.opacity = kf(&keys);
        main.push(flash);
    }
    if s.grain {
        let mut grain = Layer::new(
            "grain",
            LayerKind::Solid(SolidLayer {
                color: Color::BLACK,
                size: None,
            }),
        );
        let offsets: Vec<Keyframe<DVec2>> = (0..(total * 15.0) as i64)
            .map(|i| {
                Keyframe::at_beats(
                    i as f64 / 15.0,
                    v(((i * 73) % 240) as f64, ((i * 37) % 240) as f64),
                )
                .ease_out(Ease::Hold)
            })
            .collect();
        grain.effects.push(Effect::Turbulence {
            base_frequency: 0.9,
            octaves: 2,
            seed: 0,
            fractal: true,
            tile: Some((240, 240)),
            offset: Property::Animated(offsets),
        });
        grain.transform.opacity = 5.0.into();
        grain.blend = BlendMode::Multiply;
        main.push(grain);
    }
    let mut comp = main.finish(
        &format!("{} — paroles", s.name),
        req.size,
        total,
        req.bpm,
        col(s.bg),
    );
    comp.motion_blur = MotionBlur {
        enabled: true,
        shutter_angle: 180.0,
        shutter_phase: -90.0,
        samples: 8,
        adaptive: true,
    };
    for c in project.comps.values_mut() {
        for l in &mut c.layers {
            l.switches.motion_blur = true;
        }
    }
    for l in &mut comp.layers {
        l.switches.motion_blur = true;
    }
    if let Some((path, start_in_file)) = &req.music {
        project.assets.insert(
            "musique".into(),
            kinetik_core::Asset {
                path: path.clone(),
                sha256: None,
                size: None,
                ..Default::default()
            },
        );
        comp.audio = Some(CompAudio {
            asset: "musique".into(),
            start_in_file: *start_in_file,
            fade_in: 0.02,
            fade_out: 1.0,
        });
    }
    project.comps.insert("main".into(), comp);
    project
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    fn word_splitting() {
        assert_eq!(words("dance all night"), vec!["dance", "all", "night"]);
        assert_eq!(words("ねえ、今夜は"), vec!["ねえ、", "今夜は"]);
        assert_eq!(words("夜のすべて"), vec!["夜の", "すべて"]);
        assert_eq!(words("  "), Vec::<String>::new());
    }

    #[test]
    fn every_template_builds_a_full_project() {
        let mut fonts = FontDb::bundled_only().unwrap();
        for style in style::all() {
            let mut req = Request::new(
                style.clone(),
                vec![
                    "We dance all night".into(),
                    "under the neon moon".into(),
                    "ねえ、今夜は".into(),
                    "never let me go".into(),
                ],
                117.0,
            );
            req.music = Some(("song.mp3".into(), 74.04));
            let p = generate(&req, &mut fonts);
            let main = p.comps.get("main").unwrap();
            // 20 s à 117 BPM : 39 temps → 40 (10 mesures), 4 scènes de 2 mesures + la fin.
            assert!(
                (main.duration - 40.0 * 60.0 / 117.0).abs() < 1e-9,
                "{}",
                style.id
            );
            assert_eq!(p.comps.len(), 6, "{}", style.id);
            let scenes: Vec<&Layer> = main
                .layers
                .iter()
                .filter(|l| matches!(l.kind, LayerKind::Comp(_)))
                .collect();
            assert_eq!(scenes.len(), 5);
            // Scènes sur des mesures entières, sans trou.
            let mut starts: Vec<f64> = scenes.iter().filter_map(|l| l.start_beats).collect();
            starts.sort_by(f64::total_cmp);
            assert_eq!(starts, vec![0.0, 8.0, 16.0, 24.0, 36.0]);
            assert!(main.audio.is_some());
            // Chaque ligne a ses mots.
            let l1 = p.comps.get("ligne-1").unwrap();
            let texts = l1
                .layers
                .iter()
                .filter(|l| matches!(l.kind, LayerKind::Text(_)))
                .count();
            assert!(texts >= 4, "{} : {texts}", style.id);
        }
    }

    #[test]
    fn templates_are_found_by_id_or_name() {
        assert_eq!(
            style::find("editorial-night").unwrap().name,
            "Editorial Night"
        );
        assert_eq!(style::find("Lyric Minimal").unwrap().id, "lyric-minimal");
        assert!(style::find("inconnu").is_none());
    }
}
