//! Les cinq templates (`docs/product/style-kinetic-guide.md` §5) : palette, polices, presets,
//! mise en page, décors et ambiance.

/// Mise en page d'une ligne de paroles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Collage éditorial : mot héros géant, mots de soutien autour, décors.
    Collage,
    /// Grille suisse : mots alignés à gauche sur une grille stricte.
    Grid,
    /// Pile brutaliste : lignes en monospace, blocs noirs.
    Stack,
    /// Un mot par temps, seul au centre.
    Center,
}

/// Polices : (latin, japonais) et graisse.
#[derive(Debug, Clone, Copy)]
pub struct Font {
    pub latin: &'static str,
    pub jp: &'static str,
    pub weight: f64,
}

/// Style d'un template.
#[derive(Debug, Clone)]
pub struct Style {
    pub id: &'static str,
    pub name: &'static str,
    pub layout: Layout,
    pub bg: &'static str,
    pub ink: &'static str,
    /// Accent principal puis secondaires.
    pub accents: [&'static str; 3],
    pub muted: &'static str,
    pub hero: Font,
    pub support: Font,
    pub caption: Font,
    /// Preset du mot héros et des mots de soutien (alternés) ; `{a}` = départ en beats.
    pub hero_preset: &'static str,
    pub support_presets: [&'static str; 2],
    /// Dégradé (haut → bas) du mot héros, contour (couleur, épaisseur), glow.
    pub hero_gradient: Option<[&'static str; 3]>,
    pub hero_stroke: Option<(&'static str, f64)>,
    pub hero_glow: bool,
    /// Caméra « snap & drift » avec pulsation sur les temps.
    pub camera: bool,
    pub grain: bool,
    /// Éclair aux coupes (couleur).
    pub flash: Option<&'static str>,
    /// Carte titre : fond, encre.
    pub end_bg: &'static str,
    pub end_ink: &'static str,
}

const INTER: &str = "Inter";

/// Les cinq templates, dans l'ordre du guide.
pub fn all() -> [Style; 5] {
    [
        Style {
            id: "editorial-night",
            name: "Editorial Night",
            layout: Layout::Collage,
            bg: "#EFEEF1",
            ink: "#111113",
            accents: ["#FF7300", "#1236FF", "#FFD20A"],
            muted: "#55555C",
            hero: Font {
                latin: "Archivo Black",
                jp: "Dela Gothic One",
                weight: 400.0,
            },
            support: Font {
                latin: "Bodoni Moda",
                jp: "Shippori Mincho",
                weight: 400.0,
            },
            caption: Font {
                latin: INTER,
                jp: "Zen Kaku Gothic New",
                weight: 400.0,
            },
            hero_preset: "Pop(start_beats: {a}, stagger_beats: 0.12, duration_beats: 0.55, rotation: -14.0, alternate: true, drop: -0.2)",
            support_presets: [
                "Rise(start_beats: {a}, stagger_beats: 0.1, duration_beats: 0.9)",
                "Slide(start_beats: {a}, stagger_beats: 0.06, duration_beats: 0.7)",
            ],
            hero_gradient: None,
            hero_stroke: None,
            hero_glow: false,
            camera: true,
            grain: true,
            flash: Some("#FFFFFF"),
            end_bg: "#1C1B1F",
            end_ink: "#ECECEE",
        },
        Style {
            id: "swiss-grid",
            name: "Swiss Grid",
            layout: Layout::Grid,
            bg: "#F4F4F2",
            ink: "#0A0A0A",
            accents: ["#E30613", "#0A0A0A", "#E30613"],
            muted: "#8A8A8A",
            hero: Font {
                latin: INTER,
                jp: "Zen Kaku Gothic New",
                weight: 800.0,
            },
            support: Font {
                latin: INTER,
                jp: "Zen Kaku Gothic New",
                weight: 400.0,
            },
            caption: Font {
                latin: INTER,
                jp: "Zen Kaku Gothic New",
                weight: 600.0,
            },
            hero_preset: "Slide(start_beats: {a}, stagger_beats: 0.03, duration_beats: 0.6, blur: 0.0)",
            support_presets: [
                "Slide(start_beats: {a}, stagger_beats: 0.03, duration_beats: 0.6, blur: 0.0)",
                "Typewriter(start_beats: {a}, stagger_beats: 0.04, cursor: false)",
            ],
            hero_gradient: None,
            hero_stroke: None,
            hero_glow: false,
            camera: false,
            grain: false,
            flash: None,
            end_bg: "#E30613",
            end_ink: "#FFFFFF",
        },
        Style {
            id: "y2k-chrome",
            name: "Y2K Chrome",
            layout: Layout::Collage,
            bg: "#07070D",
            ink: "#F2F4FF",
            accents: ["#FF3DF2", "#3DE8FF", "#C9D2FF"],
            muted: "#7C80A0",
            hero: Font {
                latin: "Archivo Black",
                jp: "Dela Gothic One",
                weight: 400.0,
            },
            support: Font {
                latin: INTER,
                jp: "Zen Kaku Gothic New",
                weight: 600.0,
            },
            caption: Font {
                latin: INTER,
                jp: "Zen Kaku Gothic New",
                weight: 400.0,
            },
            hero_preset: "Pop(start_beats: {a}, stagger_beats: 0.08, duration_beats: 0.6, overshoot: 3.0)",
            support_presets: [
                "Slide(start_beats: {a}, stagger_beats: 0.05, duration_beats: 0.7)",
                "Decode(start_beats: {a}, stagger_beats: 0.06, duration_beats: 0.6)",
            ],
            hero_gradient: Some(["#FFFFFF", "#8F97B5", "#EEF1FF"]),
            hero_stroke: Some(("#3DE8FF", 2.0)),
            hero_glow: true,
            camera: true,
            grain: true,
            flash: Some("#C9D2FF"),
            end_bg: "#07070D",
            end_ink: "#F2F4FF",
        },
        Style {
            id: "brutalist-mono",
            name: "Brutalist Mono",
            layout: Layout::Stack,
            bg: "#E6E6E1",
            ink: "#000000",
            accents: ["#000000", "#FF2E00", "#000000"],
            muted: "#555555",
            hero: Font {
                latin: "Noto Sans Mono",
                jp: "Zen Kaku Gothic New",
                weight: 400.0,
            },
            support: Font {
                latin: "Noto Sans Mono",
                jp: "Zen Kaku Gothic New",
                weight: 400.0,
            },
            caption: Font {
                latin: "Noto Sans Mono",
                jp: "Zen Kaku Gothic New",
                weight: 400.0,
            },
            hero_preset: "BlockReveal(start_beats: {a}, duration_beats: 1.0)",
            support_presets: [
                "Typewriter(start_beats: {a}, stagger_beats: 0.05)",
                "Glitch(start_beats: {a}, stagger_beats: 0.06, duration_beats: 0.5)",
            ],
            hero_gradient: None,
            hero_stroke: None,
            hero_glow: false,
            camera: false,
            grain: true,
            flash: Some("#000000"),
            end_bg: "#000000",
            end_ink: "#E6E6E1",
        },
        Style {
            id: "lyric-minimal",
            name: "Lyric Minimal",
            layout: Layout::Center,
            bg: "#141210",
            ink: "#F2EDE4",
            accents: ["#D9B98C", "#F2EDE4", "#D9B98C"],
            muted: "#8C8478",
            hero: Font {
                latin: "Bodoni Moda",
                jp: "Shippori Mincho",
                weight: 400.0,
            },
            support: Font {
                latin: "Bodoni Moda",
                jp: "Shippori Mincho",
                weight: 400.0,
            },
            caption: Font {
                latin: INTER,
                jp: "Zen Kaku Gothic New",
                weight: 400.0,
            },
            hero_preset: "Rise(start_beats: {a}, stagger_beats: 0.06, duration_beats: 0.8, distance: 0.3)",
            support_presets: [
                "Rise(start_beats: {a}, stagger_beats: 0.06, duration_beats: 0.8, distance: 0.3)",
                "Rise(start_beats: {a}, stagger_beats: 0.06, duration_beats: 0.8, distance: 0.3)",
            ],
            hero_gradient: None,
            hero_stroke: None,
            hero_glow: false,
            camera: false,
            grain: true,
            flash: None,
            end_bg: "#141210",
            end_ink: "#F2EDE4",
        },
    ]
}

/// Template par identifiant (`editorial-night`…) ou nom.
pub fn find(id: &str) -> Option<Style> {
    let id = id.to_lowercase();
    all()
        .into_iter()
        .find(|s| s.id == id || s.name.to_lowercase() == id)
}
