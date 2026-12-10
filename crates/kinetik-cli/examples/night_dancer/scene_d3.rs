//! Scène D — cartes en 3D (`buildD`) : ciel, sol, cartes qui tombent, bâtons et points qui
//! volent, caméra qui plonge.
//!
//! CSS → AE : Y vers le bas dans les deux repères, mais Z vers le spectateur en CSS et vers le
//! fond en AE ; `rotateX(θ)` et `rotateY(θ)` CSS sont donc des rotations de −θ en AE, `rotateZ`
//! est inchangée. La perspective CSS (1150 px, origine 50 % 46 %) est une caméra AE de zoom
//! 1150 reculée de 1150 px ; son centre de projection (y = 496,8) n'étant pas celui de l'écran,
//! la scène est une précomp plus haute (centre à 584), remontée de 87,2 px.

use crate::gfx;
use crate::kit::*;
use kinetik_anim::Rng;
use kinetik_core::{
    CameraLayer, Composition, DVec3, Layer, LayerKind, LineCap, ShapeGroup, ShapeItem, Transform,
};

const IQ: E = E::InOutQuart;
const CW: f64 = 580.0;
const CH: f64 = 330.0;
/// Hauteur de la précomp 3D et décalage de son centre sur l'origine de la perspective.
pub const PH: f64 = 1168.0;
pub const OY: f64 = PH / 2.0 - 1080.0 * 0.46;
const CARDS: [&str; 6] = [
    "「嫌い」",
    "「冗談でしょ」",
    "「なんで許してくれないの」",
    "「過去形になった」",
    "「戻れない」",
    "「好き」",
];
/// (x, z, rotation Y, départ) des cartes, en CSS.
const CONF: [(f64, f64, f64, f64); 6] = [
    (0.0, 0.0, 0.0, 0.0),
    (-760.0, -360.0, 14.0, 0.5),
    (760.0, -320.0, -12.0, 0.75),
    (-1450.0, -900.0, 18.0, 1.0),
    (1450.0, -850.0, -16.0, 1.25),
    (980.0, -1500.0, -4.0, 2.0),
];

/// Clés de la caméra (`camAt`).
pub struct Keys {
    pub x: Vec<(f64, f64, E)>,
    pub y: Vec<(f64, f64, E)>,
    pub z: Vec<(f64, f64, E)>,
    pub rx: Vec<(f64, f64, E)>,
    pub ry: Vec<(f64, f64, E)>,
}

pub fn keys() -> Keys {
    Keys {
        x: vec![
            (0.0, 0.0, E::Linear),
            (0.75, 0.0, E::OutExpo),
            (1.5, 260.0, IQ),
            (2.0, -40.0, E::InOutQuint),
            (2.5, 120.0, E::OutExpo),
            (3.0, 520.0, IQ),
            (3.75, 900.0, IQ),
        ],
        y: vec![
            (0.0, -700.0, E::Linear),
            (0.75, -260.0, E::OutExpo),
            (3.75, -250.0, IQ),
        ],
        z: vec![
            (0.0, 1900.0, E::Linear),
            (0.75, 560.0, E::OutExpo),
            (1.5, 700.0, IQ),
            (2.0, -140.0, E::InOutQuint),
            (2.5, 520.0, E::OutExpo),
            (3.0, 360.0, IQ),
            (3.75, -900.0, IQ),
        ],
        rx: vec![
            (0.0, 32.0, E::Linear),
            (0.75, 6.0, E::OutExpo),
            (2.0, 2.0, IQ),
            (2.5, 5.0, E::OutExpo),
            (3.75, 3.0, IQ),
        ],
        ry: vec![
            (0.0, 0.0, E::Linear),
            (0.75, 0.0, IQ),
            (1.5, -10.0, IQ),
            (2.0, 0.0, E::InOutQuint),
            (2.5, -8.0, E::OutExpo),
            (3.0, -14.0, IQ),
            (3.75, -4.0, IQ),
        ],
    }
}

/// Flou de caméra de D (`applyMB(persp, …)`).
pub fn sigma(k: &Keys) -> impl Fn(f64) -> (f64, f64) + use<> {
    let (x, y, z, ry) = (k.x.clone(), k.y.clone(), k.z.clone(), k.ry.clone());
    move |lt| {
        let at = |t: f64| {
            (
                kf_eval(&x, t),
                kf_eval(&y, t),
                kf_eval(&z, t),
                kf_eval(&ry, t),
            )
        };
        let (cx, cy, cz, cr) = at(lt);
        let (x0, y0, z0, r0) = at(lt - FRAME_BEATS);
        let vx = (cx - x0) + (cr - r0) * 18.0;
        let vz = cz - z0;
        (vx * 0.14 + vz * 0.02, (cy - y0) * 0.12 + vz * 0.01)
    }
}

fn negate(keys: &[(f64, f64, E)]) -> Vec<(f64, f64, E)> {
    keys.iter().map(|&(b, x, e)| (b, -x, e)).collect()
}

fn nested(groups: Vec<ShapeGroup>, tr: Transform) -> ShapeGroup {
    let mut g = group(groups.into_iter().rev().map(ShapeItem::Group).collect());
    g.transform = tr;
    g
}

/// Précomp 3D de la scène D et ses précomps de cartes.
pub fn build(fonts: &mut Fonts, gb0: f64, end: f64) -> Vec<Composition> {
    let k = keys();
    let mut out = Vec::new();
    let mut w = Scene::new(gb0, end);

    let mut cam = Layer::new(
        "caméra (perspective 1150 px)",
        LayerKind::Camera(CameraLayer {
            zoom: 1150.0.into(),
            point_of_interest: None,
        }),
    );
    cam.transform.position = v(W / 2.0, PH / 2.0).into();
    cam.transform.position_z = (-1150.0).into();
    w.root(three_d(cam));
    // Monde : rotateX(−rx) rotateY(ry) translate3d(−x, −y, −z), origine au centre de l'écran.
    let null = |name: &str| three_d(Layer::new(name, LayerKind::Null));
    let mut n1 = null("monde : rotations");
    n1.transform.position = v(W / 2.0, H / 2.0 + OY).into();
    n1.transform.rotation_x = kf(&k.rx);
    n1.transform.rotation_y = kf(&negate(&k.ry));
    let i1 = w.root(n1);
    let mut n2 = null("monde : x");
    n2.parent = w.id(i1);
    let xs: Vec<(f64, kinetik_core::DVec2, E)> =
        k.x.iter().map(|&(b, x, e)| (b, v(-x, 0.0), e)).collect();
    n2.transform.position = kf(&xs);
    let i2 = w.root(n2);
    let mut n3 = null("monde : y");
    n3.parent = w.id(i2);
    let ys: Vec<(f64, kinetik_core::DVec2, E)> =
        k.y.iter().map(|&(b, y, e)| (b, v(0.0, -y), e)).collect();
    n3.transform.position = kf(&ys);
    let i3 = w.root(n3);
    let mut n4 = null("monde : z");
    n4.parent = w.id(i3);
    n4.transform.position_z = kf(&k.z);
    let i4 = w.root(n4);
    w.world = w.id(i4);

    let mut r = Rng::new(301);
    // Ciel : plan lointain (translateZ(−6000)), dégradé et billets tournés.
    let mut g = vec![group(vec![
        rect_item(0.0, 0.0, 28000.0, 9000.0),
        lin_grad(
            v(0.0, 0.0),
            v(0.0, 9000.0),
            &[
                (0.0, col("#7E7E84")),
                (0.55, col("#A9A9AE")),
                (1.0, col("#DADADD")),
            ],
        ),
    ])];
    for _ in 0..26 {
        let tw = 700.0 + r.next_f64() * 900.0;
        let th = tw * 0.5;
        let tx = 9000.0 + r.next_f64() * 10000.0;
        let ty = 3500.0 + r.next_f64() * 4500.0;
        let rot = r.next_f64() * 360.0;
        g.push(nested(
            gfx::ticket(tw, th, rgba(60, 60, 66, 0.16), Some(rgba(50, 50, 56, 0.12))),
            Transform {
                anchor: v(tw / 2.0, th / 2.0).into(),
                position: v(tx + tw / 2.0, ty + th / 2.0).into(),
                rotation: rot.into(),
                ..Transform::default()
            },
        ));
    }
    let mut sky = shape_layer("ciel", Bx::new(-14000.0, -9000.0, 28000.0, 9000.0), g);
    sky.transform.position_z = 6000.0.into();
    w.add(three_d(sky));

    // Sol : rotateX(90deg) ; couleur, grilles, dégradé radial, ombres des cartes.
    let line = rgba(0, 0, 0, 0.07);
    let mut g = vec![group(vec![
        rect_item(0.0, 0.0, 20000.0, 20000.0),
        ShapeItem::fill(col("#E6E6E9")),
    ])];
    let mut vlines: Vec<ShapeItem> = (0..50)
        .map(|i| rect_item(f64::from(i) * 400.0, 0.0, 2.0, 20000.0))
        .collect();
    vlines.push(ShapeItem::fill(line));
    g.push(group(vlines));
    let mut hlines: Vec<ShapeItem> = (0..50)
        .map(|i| rect_item(0.0, 20000.0 - f64::from(i) * 400.0 - 2.0, 20000.0, 2.0))
        .collect();
    hlines.push(ShapeItem::fill(line));
    g.push(group(hlines));
    let rad = 10000.0 * std::f64::consts::SQRT_2;
    g.push(group(vec![
        rect_item(0.0, 0.0, 20000.0, 20000.0),
        ShapeItem::GradientFill {
            kind: kinetik_core::GradientKind::Radial,
            start: v(10000.0, 10000.0).into(),
            end: v(10000.0 + rad, 10000.0).into(),
            stops: kinetik_core::Gradient(vec![
                (0.0, rgba(250, 250, 251, 1.0)),
                (0.22, rgba(238, 238, 240, 0.96)),
                (0.45, rgba(218, 218, 222, 0.9)),
                (0.7, rgba(189, 189, 194, 1.0)),
            ])
            .into(),
            opacity: 100.0.into(),
            rule: Default::default(),
        },
    ]));
    for &(cx, cz, _, at) in &CONF {
        // Ombre de contact : dégradé radial elliptique (rapport de la boîte), 28 % → 0 à 70 %.
        let (sw, sh) = (CW * 1.1, 120.0);
        let r0 = sw / 2.0 * std::f64::consts::SQRT_2;
        let mut sg = group(vec![
            rect_item(-sw / 2.0, -sw / 2.0, sw, sw),
            ShapeItem::GradientFill {
                kind: kinetik_core::GradientKind::Radial,
                start: v(0.0, 0.0).into(),
                end: v(r0, 0.0).into(),
                stops: kinetik_core::Gradient(vec![
                    (0.0, rgba(0, 0, 0, 0.28)),
                    (0.7, rgba(0, 0, 0, 0.0)),
                ])
                .into(),
                opacity: 100.0.into(),
                rule: Default::default(),
            },
        ]);
        sg.transform = Transform {
            position: v(
                10000.0 + cx - CW * 0.55 + sw / 2.0,
                10000.0 + cz - 30.0 + sh / 2.0,
            )
            .into(),
            scale: v(100.0, 100.0 * sh / sw).into(),
            opacity: kf(&[(at, 0.0, E::Linear), (at + 0.275, 100.0, E::Linear)]),
            ..Transform::default()
        };
        g.push(sg);
    }
    let mut floor = shape_layer("sol", Bx::new(-10000.0, -10000.0, 20000.0, 20000.0), g);
    floor.transform.rotation_x = (-90.0).into();
    w.add(three_d(floor));

    // Cartes : précomps (overflow: hidden) posées en 3D, origine au milieu du bord bas.
    for (i, (&(cx, cz, ry, at), text)) in CONF.iter().zip(CARDS).enumerate() {
        let id = format!("D · carte {}", i + 1);
        out.push(card(fonts, &id, i, text, gb0, end));
        let mut l = precomp_layer(&format!("carte {} {text}", i + 1), &id);
        l.in_beats = Some(at);
        l.transform.anchor = v(CW / 2.0, CH).into();
        l.transform.position = kf(&[
            (at, v(cx, -70.0 - 500.0), E::Linear),
            (at + 0.55, v(cx, -70.0), E::OutBack),
        ]);
        l.transform.position_z = (-cz).into();
        l.transform.rotation_x = kf(&[(at, -50.0, E::Linear), (at + 0.55, 0.0, E::OutExpo)]);
        let phase = i as f64;
        l.transform.orientation = as_vec3(
            bake1(
                |lt| -(ry + (lt * 0.9 + phase).sin() * 2.0),
                at,
                end,
                gb0,
                0.01,
            ),
            |y| DVec3::new(0.0, y, 0.0),
        );
        l.transform.opacity = kf(&[(at, 0.0, E::Linear), (at + 0.55 / 3.0, 100.0, E::Linear)]);
        w.add(three_d(l));
    }
    let (mut l, _) = T::mk("言って、好きって", CONF[5].0, -40.0, 22.0, MIN, "#2a2a2e")
        .center()
        .layer(fonts);
    l.transform.position_z = (-CONF[5].1).into();
    l.transform.opacity = kf(&[(2.75, 0.0, E::Linear), (3.35, 100.0, E::OutExpo)]);
    w.add(three_d(l));

    // Bâtons orange (et bleus) qui volent.
    for i in 0..46u32 {
        let blue = i % 9 == 0;
        let flat = i % 7 == 3;
        let len = if flat {
            150.0
        } else {
            260.0 + r.next_f64() * 420.0
        };
        let th = if flat {
            46.0
        } else if blue {
            7.0
        } else {
            5.0 + r.next_f64() * 6.0
        };
        let x = -1600.0 + r.next_f64() * 3600.0;
        let y = -1100.0 + r.next_f64() * 1000.0;
        let z = -1900.0 + r.next_f64() * 2100.0;
        let (rx, ry, rz) = (
            r.next_f64() * 360.0,
            r.next_f64() * 360.0,
            r.next_f64() * 360.0,
        );
        let vel = (r.next_f64() - 0.5) * 140.0;
        let at = ((2.25 + r.next_f64()) * 8.0).round() / 8.0;
        // 6,28 et non 2π : littéral de la référence.
        #[allow(clippy::approx_constant, reason = "littéral de la référence")]
        let dir = r.next_f64() * 6.28;
        let b = Bx::new(-th / 2.0, -len / 2.0, th, len);
        let mut l = div(
            &format!("bâton {i}"),
            b,
            col(if blue { BLUE } else { OR }),
            false,
        );
        l.in_beats = Some(at);
        let (dx, dz) = (dir.cos() * 900.0, dir.sin() * 900.0);
        l.transform.position = kf(&[
            (at, v(x + dx, y - 540.0), E::Linear),
            (at + 0.5, v(x, y), E::OutExpo),
        ]);
        l.transform.position_z = kf(&[(at, -(z + dz), E::Linear), (at + 0.5, -z, E::OutExpo)]);
        l.transform.rotation_x = kf(&[
            (at, -rx, E::Linear),
            (end, -(rx + (end - at) * vel), E::Linear),
        ]);
        l.transform.rotation_y = kf(&[
            (at, -ry, E::Linear),
            (end, -(ry + (end - at) * vel * 0.6), E::Linear),
        ]);
        l.transform.rotation = rz.into();
        l.transform.scale = kf(&[
            (at, v(100.0, 0.0), E::Linear),
            (at + 0.5, s2(100.0), E::OutExpo),
        ]);
        w.add(three_d(l));
    }
    for i in 0..5 {
        let x = -900.0 + r.next_f64() * 2600.0;
        let y = -900.0 + r.next_f64() * 700.0;
        let z = -1600.0 + r.next_f64() * 1500.0;
        let at = ((2.5 + r.next_f64() * 0.75) * 4.0).round() / 4.0;
        let b = Bx::new(x - 16.0, y - 16.0, 32.0, 32.0);
        let mut l = div(&format!("point {i}"), b, col(BLUE), true);
        // `u > 0` : visible juste après le départ.
        l.in_beats = Some(at + 1e-6);
        l.transform.position_z = (-z).into();
        l.transform.scale = kf(&[
            (at, s2(0.0), E::Linear),
            (at + 0.4, s2(100.0), E::OutBackStrong),
        ]);
        w.add(three_d(l));
    }

    let mut c = w.into_comp("D · 3D", "#00000000");
    c.size = (W as u32, PH as u32);
    out.insert(0, c);
    out
}

/// Contenu d'une carte (580 × 330, `overflow: hidden`).
fn card(fonts: &mut Fonts, id: &str, i: usize, text: &str, gb0: f64, end: f64) -> Composition {
    let mut sc = Scene::new(gb0, end);
    let b = Bx::new(0.0, 0.0, CW, CH).origin(0.0, 0.0);
    sc.root(shape_layer(
        "fond et bordure",
        b,
        vec![
            group(vec![
                rect_item(0.0, 0.0, CW, CH),
                css_linear(
                    CW,
                    CH,
                    160.0,
                    &[
                        (0.0, col("#2E2E33")),
                        (0.6, col("#1E1E22")),
                        (1.0, col("#26252a")),
                    ],
                ),
            ]),
            group(vec![
                rect_item(1.0, 1.0, CW - 2.0, CH - 2.0),
                stroke(col(OR), 2.0, LineCap::Butt),
            ]),
        ],
    ));
    let (l, _) = T::new("夜の街", 24.0, 10.0, 150.0, MIN)
        .color(rgba(255, 255, 255, 0.07))
        .layer(fonts);
    sc.root(l);
    sc.root(shape_layer(
        "billet",
        Bx::new(380.0, 30.0, 180.0, 80.0),
        gfx::ticket(
            180.0,
            80.0,
            rgba(255, 255, 255, 0.04),
            Some(rgba(255, 255, 255, 0.08)),
        ),
    ));
    sc.root(shape_layer(
        "reflet",
        b,
        vec![group(vec![
            rect_item(0.0, 0.0, CW, CH),
            css_linear(
                CW,
                CH,
                115.0,
                &[
                    (0.4, rgba(255, 255, 255, 0.0)),
                    (0.5, rgba(255, 255, 255, 0.06)),
                    (0.6, rgba(255, 255, 255, 0.0)),
                ],
            ),
        ])],
    ));
    let n = text.chars().count();
    let size = if n > 8 {
        42.0
    } else if n > 5 {
        60.0
    } else {
        92.0
    };
    let mut t = T::mk(text, CW / 2.0, 0.0, size, MIN, "#F4F4F6")
        .ls(0.04)
        .center();
    t.y = (CH - t.line_height(fonts)) / 2.0;
    sc.root(t.layer(fonts).0);
    let ab = Bx::new(CW - 110.0, CH - 110.0, 84.0, 84.0);
    let mut l = shape_layer("astérisque", ab, gfx::aster(42.0, col(OR), 8.0));
    let r0 = i as f64 * 20.0;
    l.transform.rotation = kf(&[(0.0, r0, E::Linear), (end, r0 + end * 50.0, E::Linear)]);
    sc.root(l);
    let mut c = sc.into_comp(id, "#00000000");
    c.size = (CW as u32, CH as u32);
    c
}
