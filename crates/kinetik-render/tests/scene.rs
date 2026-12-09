//! Rendu de compositions sur le vrai GPU : vérifications de pixels analytiques.

#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use glam::DVec2;
use kinetik_core::{
    BlendMode, Color, Composition, FrameRate, Layer, LayerKind, Project, ShapeGroup, ShapeItem,
    ShapeLayer, SolidLayer, Transform,
};
use kinetik_render::Renderer;
use std::sync::{Mutex, OnceLock};

/// Un seul moteur par binaire de test (compilation des shaders une fois).
fn renderer() -> &'static Mutex<Renderer> {
    static R: OnceLock<Mutex<Renderer>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Renderer::new().expect("GPU")))
}

fn render(project: &Project, t: f64) -> kinetik_render::Image {
    renderer()
        .lock()
        .unwrap()
        .render(project, "main", t)
        .unwrap()
}

fn hex(s: &str) -> Color {
    Color::from_hex(s).unwrap()
}

fn comp(layers: Vec<Layer>) -> Project {
    let mut c = Composition::new("main", (64, 48), FrameRate::FPS_30, 4.0);
    c.bg = hex("#EFEEF1");
    c.layers = layers;
    Project::new().with_comp("main", c)
}

fn solid(name: &str, color: &str, size: (u32, u32), pos: (f64, f64)) -> Layer {
    Layer::new(
        name,
        LayerKind::Solid(SolidLayer {
            color: hex(color),
            size: Some(size),
        }),
    )
    .with_transform(Transform::at(DVec2::new(pos.0, pos.1)))
}

fn rgb(p: Option<[u8; 4]>) -> [u8; 3] {
    let p = p.unwrap();
    [p[0], p[1], p[2]]
}

fn near(a: [u8; 3], b: [u8; 3], tol: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= tol)
}

#[test]
fn background_and_solid_colors_are_exact() {
    let img = render(
        &comp(vec![solid("s", "#FF7300", (20, 20), (10.0, 10.0))]),
        0.0,
    );
    assert_eq!(rgb(img.pixel(0, 0)), [0xEF, 0xEE, 0xF1]);
    assert_eq!(rgb(img.pixel(20, 20)), [0xFF, 0x73, 0x00]);
    assert_eq!(img.pixel(20, 20).unwrap()[3], 255);
    assert_eq!(rgb(img.pixel(31, 31)), [0xEF, 0xEE, 0xF1]); // juste après le bord (30)
}

#[test]
fn first_layer_is_on_top() {
    let img = render(
        &comp(vec![
            solid("dessus", "#1236FF", (10, 10), (15.0, 15.0)),
            solid("dessous", "#111113", (30, 30), (0.0, 0.0)),
        ]),
        0.0,
    );
    assert_eq!(rgb(img.pixel(20, 20)), [0x12, 0x36, 0xFF]);
    assert_eq!(rgb(img.pixel(5, 5)), [0x11, 0x11, 0x13]);
}

#[test]
fn opacity_blends_in_srgb_like_ae() {
    let mut l = solid("s", "#000000", (64, 48), (0.0, 0.0));
    l.transform.opacity = 50.0.into();
    let img = render(&comp(vec![l]), 0.0);
    // Fusion en sRGB (défaut AE) : (0xEF + 0) / 2 ≈ 0x78.
    assert!(
        near(rgb(img.pixel(10, 10)), [0x78, 0x77, 0x79], 1),
        "{:?}",
        img.pixel(10, 10)
    );
}

#[test]
fn in_out_points_and_switches() {
    let mut late = solid("tard", "#FF7300", (64, 48), (0.0, 0.0));
    late.in_point = Some(1.0);
    late.out_point = Some(2.0);
    let p = comp(vec![late]);
    assert_eq!(rgb(render(&p, 0.5).pixel(1, 1)), [0xEF, 0xEE, 0xF1]);
    assert_eq!(rgb(render(&p, 1.0).pixel(1, 1)), [0xFF, 0x73, 0x00]);
    assert_eq!(rgb(render(&p, 2.0).pixel(1, 1)), [0xEF, 0xEE, 0xF1]); // out exclu

    let mut hidden = solid("caché", "#FF7300", (64, 48), (0.0, 0.0));
    hidden.switches.visible = false;
    assert_eq!(
        rgb(render(&comp(vec![hidden]), 0.0).pixel(1, 1)),
        [0xEF, 0xEE, 0xF1]
    );

    let mut solo = solid("solo", "#1236FF", (8, 8), (0.0, 0.0));
    solo.switches.solo = true;
    let img = render(
        &comp(vec![solo, solid("autre", "#FF7300", (64, 48), (0.0, 0.0))]),
        0.0,
    );
    assert_eq!(rgb(img.pixel(2, 2)), [0x12, 0x36, 0xFF]);
    assert_eq!(rgb(img.pixel(30, 30)), [0xEF, 0xEE, 0xF1]); // l'autre est masqué par le solo
}

#[test]
fn parenting_moves_children() {
    let parent = Layer::new("parent", LayerKind::Null)
        .with_id(1)
        .with_transform(Transform::at(DVec2::new(30.0, 20.0)));
    let child = solid("enfant", "#111113", (6, 6), (2.0, 2.0)).with_parent(1);
    let img = render(&comp(vec![child, parent]), 0.0);
    assert_eq!(rgb(img.pixel(34, 24)), [0x11, 0x11, 0x13]);
    assert_eq!(rgb(img.pixel(4, 4)), [0xEF, 0xEE, 0xF1]);
}

#[test]
fn multiply_and_add_blend_modes() {
    let mut m = solid("mult", "#808080", (64, 48), (0.0, 0.0));
    m.blend = BlendMode::Multiply;
    let img = render(
        &comp(vec![m, solid("fond", "#FF7300", (64, 48), (0.0, 0.0))]),
        0.0,
    );
    // Multiply : 0xFF × 0x80/0xFF = 0x80, 0x73 × 0x80/0xFF ≈ 0x3A.
    assert!(
        near(rgb(img.pixel(5, 5)), [0x80, 0x3A, 0x00], 1),
        "{:?}",
        img.pixel(5, 5)
    );

    let mut a = solid("add", "#202020", (64, 48), (0.0, 0.0));
    a.blend = BlendMode::Add;
    let img = render(
        &comp(vec![a, solid("fond", "#404040", (64, 48), (0.0, 0.0))]),
        0.0,
    );
    assert!(
        near(rgb(img.pixel(5, 5)), [0x60, 0x60, 0x60], 1),
        "{:?}",
        img.pixel(5, 5)
    );
}

#[test]
fn shape_layer_fill_and_stroke() {
    let shape = ShapeLayer {
        groups: vec![ShapeGroup::new(vec![
            ShapeItem::rect(DVec2::new(20.0, 20.0), DVec2::new(32.0, 24.0), 0.0),
            ShapeItem::stroke(hex("#111113"), 4.0),
            ShapeItem::fill(hex("#FFD20A")),
        ])],
    };
    let img = render(
        &comp(vec![Layer::new("forme", LayerKind::Shape(shape))]),
        0.0,
    );
    assert_eq!(rgb(img.pixel(32, 24)), [0xFF, 0xD2, 0x0A]); // intérieur
    assert_eq!(rgb(img.pixel(22, 24)), [0x11, 0x11, 0x13]); // sur le bord gauche (x = 22 ± 2)
    assert_eq!(rgb(img.pixel(2, 2)), [0xEF, 0xEE, 0xF1]);
}

#[test]
fn precomp_is_rendered_and_clipped() {
    let mut inner = Composition::new("inner", (10, 10), FrameRate::FPS_30, 4.0);
    inner.bg = Color::TRANSPARENT;
    inner.layers = vec![solid("grand", "#1236FF", (40, 40), (0.0, 0.0))];
    let mut main = Composition::new("main", (64, 48), FrameRate::FPS_30, 4.0);
    main.bg = hex("#EFEEF1");
    main.layers = vec![
        Layer::new("pre", LayerKind::Comp("inner".into()))
            .with_transform(Transform::at(DVec2::new(20.0, 20.0))),
    ];
    let p = Project::new()
        .with_comp("main", main)
        .with_comp("inner", inner);
    let img = render(&p, 0.0);
    assert_eq!(rgb(img.pixel(25, 25)), [0x12, 0x36, 0xFF]);
    assert_eq!(rgb(img.pixel(35, 25)), [0xEF, 0xEE, 0xF1]); // hors des 10 px de la précomp
}

#[test]
fn unknown_comp_is_an_error() {
    let err = renderer()
        .lock()
        .unwrap()
        .render(&comp(vec![]), "nope", 0.0)
        .unwrap_err();
    assert!(err.to_string().contains("nope"));
}
