//! Scène B — « この夜のすべて » (`buildB`), variantes 0 (B) et 1 (B').

use crate::common::{drift, sprinkle};
use crate::gfx;
use crate::kit::*;
use kinetik_anim::Rng;
use kinetik_core::{Animator, Composition, LineCap, Mask, Path, ShapeItem, TextAnimator};

const IQ: E = E::InOutQuart;

/// Textes d'une variante (`TXT.B[v]`).
struct Txt {
    eye: &'static str,
    of: &'static str,
    these: &'static str,
    night: &'static str,
    num: &'static str,
    we: &'static str,
    been: &'static str,
    w1: &'static str,
    amp: &'static str,
    w2: &'static str,
    idx: &'static str,
    icon: &'static str,
}

const TXT: [Txt; 2] = [
    Txt {
        eye: "この",
        of: "夜の",
        these: "すべて",
        night: "夜",
        num: "#02.",
        we: "ふたり",
        been: "*ずっと",
        w1: "踊って",
        amp: "&",
        w2: "揺れて",
        idx: "#01.",
        icon: "note",
    },
    Txt {
        eye: "もしも",
        of: "この",
        these: "夜が",
        night: "夜",
        num: "#06.",
        we: "どこか",
        been: "*へと",
        w1: "続いて",
        amp: "",
        w2: "いくなら",
        idx: "#05.",
        icon: "moon",
    },
];

pub fn build(
    fonts: &mut Fonts,
    id: &str,
    variant: usize,
    seed: i64,
    gb0: f64,
    end: f64,
) -> Vec<Composition> {
    let t = &TXT[variant];
    let mut sc = Scene::new(gb0, end);
    let cam = Cam {
        center: v(W / 2.0, H / 2.0),
        x: vec![
            (0.0, 820.0, E::Linear),
            (0.75, 820.0, IQ),
            (1.25, 980.0, E::OutExpo),
            (1.75, 930.0, IQ),
            (2.75, 960.0, IQ),
            (3.25, 1380.0, E::InOutQuint),
            (4.25, 1300.0, IQ),
            (4.75, 1400.0, E::InOutQuint),
            (7.25, 1360.0, E::OutCubic),
        ],
        y: vec![
            (0.0, 560.0, E::Linear),
            (0.75, 560.0, IQ),
            (1.25, 450.0, E::OutExpo),
            (1.75, 520.0, IQ),
            (2.75, 640.0, IQ),
            (3.25, 1010.0, E::InOutQuint),
            (4.25, 1060.0, IQ),
            (4.75, 1480.0, E::InOutQuint),
            (7.25, 1500.0, E::OutCubic),
        ],
        s: vec![
            (0.0, 1.0, E::Linear),
            (0.75, 1.0, IQ),
            (1.25, 1.35, E::OutExpo),
            (1.75, 1.06, IQ),
            (2.75, 1.0, IQ),
            (3.25, 1.08, E::InOutQuint),
            (4.25, 1.0, IQ),
            (4.75, 1.02, E::InOutQuint),
            (7.25, 1.1, E::OutCubic),
        ],
        r: vec![
            (0.0, 0.0, E::Linear),
            (1.25, -1.5, E::OutExpo),
            (2.75, 0.5, IQ),
            (4.25, 0.0, IQ),
            (7.25, 1.0, IQ),
        ],
        pulse: true,
    };
    let xs = cam.x.clone();
    let drift_id = format!("{id} · formes floues");
    let (drift_comp, drift_layer) = drift(&sc, &drift_id, seed + 2, 16, 0.55, move |lt| {
        -kf_eval(&xs, lt) * 0.05
    });
    sc.root(drift_layer);
    // Le contenu sous la caméra est une précomp : le flou de caméra (`applyMB`) s'y applique.
    let mut w = Scene::new(gb0, end);
    w.world = camera(&mut w, &cam, None);

    b1(&mut w, fonts, t);
    b2(&mut w, fonts, t, seed);
    b3(&mut w, fonts, t);

    // Coin orange (à l'écran, au-dessus du world).
    let b = Bx::new(0.0, H - 520.0, 520.0, 520.0).origin(0.0, 1.0);
    let mut items = path_items("M0 0 C 0 300, 220 520, 520 520 L0 520Z");
    items.push(ShapeItem::fill(col(OR)));
    let mut l = shape_layer("coin orange", b, vec![group(items)]);
    l.in_beats = Some(5.25);
    l.transform.scale = kf(&[
        (5.25, s2(0.0), E::Linear),
        (6.15, s2(75.0), E::OutExpo),
        (7.0, s2(75.0), E::Linear),
        (7.5, s2(0.0), E::InCubic),
    ]);
    let wedge = l;

    sprinkle(
        &mut w,
        fonts,
        seed + 11,
        [250.0, 150.0, 1700.0, 1000.0],
        0.75,
        2.5,
        30,
    );
    sprinkle(
        &mut w,
        fonts,
        seed + 12,
        [800.0, 780.0, 1950.0, 1300.0],
        3.0,
        4.5,
        18,
    );
    sprinkle(
        &mut w,
        fonts,
        seed + 13,
        [700.0, 1250.0, 1950.0, 1800.0],
        4.75,
        6.25,
        16,
    );
    let world_id = format!("{id} · monde");
    let mut wl = precomp_layer("caméra (monde)", &world_id);
    wl.effects = camera_blur(cam2d_sigma(&cam, 0.12), gb0, end);
    sc.root(wl);
    sc.root(wedge);

    vec![
        sc.into_comp(id, "#00000000"),
        w.into_comp(&world_id, "#00000000"),
        drift_comp,
    ]
}

/// Intro blanche (flèche, ellipse qui devient la pupille) et B1.
fn b1(sc: &mut Scene, fonts: &mut Fonts, t: &Txt) {
    let b = Bx::new(280.0, 150.0, 30.0, 190.0);
    sc.add(shape_layer(
        "flèche verticale",
        b,
        vec![trimmed(
            path_items("M15 0 V180 M6 168 L15 182 L24 168"),
            stroke(col(INK), 1.6, LineCap::Butt),
            0.05,
            0.5,
            E::InOutCubic,
        )],
    ));
    // Texte vertical (writing-mode: vertical-rl) : colonne centrée sur left + interligne / 2.
    let mut tt = T::mk("夜のはじまり", 300.0, 160.0, 12.0, GOTH, "#55555c").ls(0.2);
    let col_w = tt.line_height(fonts);
    tt.lh = Some(col_w / 12.0);
    let (mut l, _) = tt.layer(fonts);
    if let kinetik_core::LayerKind::Text(x) = &mut l.kind {
        x.vertical = true;
    }
    l.transform.position = v(300.0 + col_w / 2.0, 160.0).into();
    pop_in(&mut l, 0.15, 0.5, Pop::Fade, (0.0, 0.0, 0.0, 0.0));
    sc.add(l);
    let b = Bx::new(270.0, 140.0, 24.0, 10.0);
    let mut l = shape_layer(
        "points",
        b,
        vec![
            group(vec![
                ellipse_item(5.0, 5.0, 4.0, 4.0),
                ShapeItem::fill(col(OR)),
            ]),
            group(vec![
                ellipse_item(17.0, 5.0, 4.0, 4.0),
                ShapeItem::fill(col(INK)),
            ]),
        ],
    );
    pop_box(&mut l, &b, 0.1, 0.4, Pop::Scale);
    sc.add(l);
    // Ellipse noire : du bas vers la pupille de l'œil (origine 0 0).
    let b = Bx::new(0.0, 0.0, 170.0, 96.0).origin(0.0, 0.0);
    let mut l = div("ellipse", b, col(INK), true);
    let u = |lt: f64| p(lt, 0.25, 0.5, IQ);
    l.transform.position = bake(
        |lt| {
            let u = u(lt);
            v(
                lerp(380.0, 690.0 + 85.0 - 85.0 * lerp(1.0, 0.33, u), u),
                lerp(930.0, 380.0 + 40.0 - 48.0 * lerp(1.0, 0.6, u), u),
            )
        },
        0.0,
        0.75,
        sc.gb0,
        0.05,
    );
    l.transform.scale = bake(
        |lt| {
            v(
                lerp(1.0, 0.33, u(lt)) * 100.0,
                lerp(1.0, 0.6, u(lt)) * 100.0,
            )
        },
        0.0,
        0.75,
        sc.gb0,
        0.02,
    );
    l.out_beats = Some(0.75);
    sc.add(l);

    // Œil : pupille qui oscille.
    let b = Bx::new(690.0, 380.0, 170.0, 80.0);
    let pupil_x = bake1(
        |lt| 85.0 + (lt * 2.4).sin() * 14.0,
        0.75,
        sc.end,
        sc.gb0,
        0.05,
    );
    let pupil_pos = match pupil_x {
        kinetik_core::Property::Static(x) => v(x, 40.0).into(),
        kinetik_core::Property::Animated(ks) => kinetik_core::Property::Animated(
            ks.into_iter()
                .map(|k| kinetik_core::Keyframe {
                    t: k.t,
                    t_beats: k.t_beats,
                    v: v(k.v, 40.0),
                    ease_in: k.ease_in,
                    ease_out: k.ease_out,
                })
                .collect(),
        ),
    };
    let mut l = shape_layer(
        "œil",
        b,
        vec![
            group(vec![
                ellipse_item(85.0, 40.0, 83.0, 38.0),
                stroke(col(INK), 2.2, LineCap::Butt),
            ]),
            group(vec![
                ShapeItem::Ellipse {
                    size: v(57.6, 57.6).into(),
                    position: pupil_pos,
                    reversed: false,
                },
                ShapeItem::fill(col(INK)),
            ]),
        ],
    );
    pop_in(&mut l, 0.75, 0.45, Pop::Scale, (0.0, 0.0, 170.0, 80.0));
    sc.add(l);
    let (mut l, tb) = T::mk(
        "[ still is the time of night? ]",
        700.0,
        470.0,
        10.0,
        INTER,
        "#55555c",
    )
    .layer(fonts);
    pop_text(&mut l, &tb, 1.0, 0.5, Pop::Fade);
    sc.add(l);
    let (mut l, _) = T::new(t.eye, 880.0, 255.0, 220.0, MIN).layer(fonts);
    animate(
        &mut l,
        preset(&format!(
            "Rise(start_beats: 0.75, stagger_beats: 0.12, duration_beats: 0.7, distance: {:?}, blur: 8.0, skew: 0.0, fade: 1e9)",
            120.0 / 220.0
        )),
    );
    sc.add(l);
    for (name, x, y, w, h, d, at) in [
        (
            "arc gauche",
            560.0,
            210.0,
            160.0,
            420.0,
            "M140 30 C 40 70, 20 300, 110 390",
            1.0,
        ),
        (
            "arc droit",
            1380.0,
            230.0,
            180.0,
            420.0,
            "M40 30 C 150 120, 150 300, 20 380",
            1.25,
        ),
    ] {
        sc.add(shape_layer(
            name,
            Bx::new(x, y, w, h),
            vec![trimmed(
                path_items(d),
                stroke(col(OR), 40.0, LineCap::Round),
                at,
                0.6,
                E::OutCubic,
            )],
        ));
    }
    let b = Bx::new(700.0, 520.0, 60.0, 60.0);
    let mut l = shape_layer("fleur", b, gfx::flower(30.0));
    pop_box(&mut l, &b, 1.0, 0.5, Pop::Scale);
    l.transform.rotation = kf(&[(0.0, 0.0, E::Linear), (sc.end, sc.end * 40.0, E::Linear)]);
    sc.add(l);
    // Index « #01. » : dièse orange.
    let hash = T::mk("#", 380.0, 220.0, 62.0, BOD, OR);
    let (_, hb) = hash.layer(fonts);
    let (mut l, tb) = hash.layer(fonts);
    pop_text(&mut l, &tb, 1.25, 0.6, Pop::Up);
    sc.add(l);
    let (mut l, tb) = T::mk(&t.idx[1..], 380.0 + hb.w, 220.0, 62.0, BOD, INK).layer(fonts);
    pop_text(&mut l, &tb, 1.25, 0.6, Pop::Up);
    sc.add(l);
    let b = Bx::new(382.0, 300.0, 210.0, 30.0);
    let mut l = shape_layer("lignes", b, gfx::tiny_gray(210.0, 4));
    pop_box(&mut l, &b, 1.5, 0.6, Pop::WipeX);
    sc.add(l);
    let (mut l, _) = T::new(t.of, 470.0, 560.0, 150.0, MIN)
        .w(600.0)
        .color(col(OR))
        .layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 1.75, stagger_beats: 0.125, duration_beats: 0.8, distance: 0.6)"),
    );
    sc.add(l);
    let b = Bx::new(440.0, 720.0, 260.0, 60.0);
    let mut l = shape_layer("bulles", b, gfx::blob_row(8, 26.0));
    pop_box(&mut l, &b, 1.5, 0.6, Pop::WipeX);
    sc.add(l);
    let (mut l, _) = T::new(t.these, 760.0, 700.0, 150.0, DELA).layer(fonts);
    animate(
        &mut l,
        preset("Glitch(start_beats: 2.25, stagger_beats: 0.125, duration_beats: 0.5)"),
    );
    sc.add(l);
    let b = Bx::new(300.0, 800.0, 200.0, 200.0);
    let mut l = shape_layer(
        "grille orange",
        b,
        gfx::grid(200.0, 200.0, 25.0, col("#F3B27A"), 1.2),
    );
    pop_box(&mut l, &b, 2.0, 0.7, Pop::WipeY);
    sc.add(l);
    let b = Bx::new(870.0, 470.0, 260.0, 200.0);
    let mut l = shape_layer(
        "grille claire",
        b,
        gfx::grid(260.0, 200.0, 26.0, col("#DAD9DF"), 1.0),
    );
    pop_box(&mut l, &b, 1.25, 0.9, Pop::Fade);
    sc.add(l);
    let (mut l, tb) = T::mk("2026 / 12 / 09", 1090.0, 870.0, 22.0, BOD, INK)
        .ls(0.05)
        .layer(fonts);
    pop_text(&mut l, &tb, 2.25, 0.6, Pop::Up);
    sc.add(l);
    let b = Bx::new(1040.0, 840.0, 200.0, 26.0);
    let mut l = shape_layer("réglages", b, gfx::tiny_gray(200.0, 3));
    pop_box(&mut l, &b, 2.25, 0.6, Pop::WipeX);
    sc.add(l);
    let b = Bx::new(1560.0, 520.0, 44.0, 44.0);
    let mut l = div("rond orange", b, col(OR), true);
    pop_box(&mut l, &b, 1.5, 0.5, Pop::Scale);
    sc.add(l);
    let (mut l, tb) = T::mk(
        "if you're brave enough to say goodbye,\nnight will reward you with a new hello",
        1450.0,
        640.0,
        11.0,
        INTER,
        "#55555c",
    )
    .lh(1.4)
    .layer(fonts);
    pop_text(&mut l, &tb, 1.5, 0.5, Pop::Fade);
    sc.add(l);
}

/// B2 : image de nuit + 夜.
fn b2(sc: &mut Scene, fonts: &mut Fonts, t: &Txt, seed: i64) {
    let b = Bx::new(1110.0, 860.0, 480.0, 210.0);
    let mut l = shape_layer("image de nuit", b, gfx::night_image(480.0, 210.0, seed));
    pop_box(&mut l, &b, 3.0, 0.7, Pop::WipeX);
    sc.add(l);
    // 夜 : dégradé + contour ; chute de −80 px et échelle 1,3 → 1 par caractère (origine
    // 50 % 70 %) ; découpe horizontale aléatoire du remplissage (20 tirages par temps).
    let fall = || {
        TextAnimator::Animator(Animator {
            name: "chute".into(),
            position: Some(kf(&[
                (3.25, v(0.0, -80.0), E::Linear),
                (3.85, v(0.0, 0.0), E::OutExpo),
            ])),
            scale: Some(kf(&[
                (3.25, s2(130.0), E::Linear),
                (3.85, s2(100.0), E::OutExpo),
            ])),
            ..Animator::default()
        })
    };
    let (mut l, tb) = T::new(t.night, 1250.0, 820.0, 250.0, DELA)
        .grad(vec![
            (0.0, col("#FF8A00")),
            (0.1, col("#FF8A00")),
            (0.5, col("#FFB347")),
            (1.0, col("#C24B00")),
        ])
        .layer(fonts);
    animate(&mut l, fall());
    l.in_beats = Some(3.25);
    let clip = |top: f64| {
        let y = tb.top + top * tb.h;
        Path::polyline(
            [
                v(-500.0, y),
                v(tb.w + 500.0, y),
                v(tb.w + 500.0, 2000.0),
                v(-500.0, 2000.0),
            ],
            true,
        )
    };
    let mut keys = Vec::new();
    for n in 65..75 {
        let b = f64::from(n) / 20.0;
        let pct = (Rng::once(i64::from(n)) * 50.0).round() / 100.0;
        keys.push((b.max(3.25), clip(pct)));
    }
    keys.push((3.75, clip(-10.0)));
    l.masks.push(Mask::new(steps(&keys)));
    sc.add(l);
    let (mut l, _) = T::new(t.night, 1250.0, 820.0, 250.0, DELA)
        .stroke(col(INK), 2.0)
        .layer(fonts);
    animate(&mut l, fall());
    l.in_beats = Some(3.25);
    sc.add(l);

    let (mut l, tb) = T::mk(t.num, 1630.0, 930.0, 52.0, BOD, OR).layer(fonts);
    pop_text(&mut l, &tb, 3.5, 0.6, Pop::Up);
    sc.add(l);
    let b = Bx::new(1780.0, 940.0, 60.0, 40.0);
    let mut l = shape_layer("mini image", b, gfx::night_image(60.0, 40.0, seed + 3));
    pop_box(&mut l, &b, 3.5, 0.5, Pop::Scale);
    sc.add(l);
    let b = Bx::new(1830.0, 900.0, 22.0, 22.0);
    let mut l = shape_layer("flèche", b, gfx::arrow(22.0, col(INK), 2.0));
    pop_box(&mut l, &b, 3.5, 0.5, Pop::Scale);
    sc.add(l);
    let b = Bx::new(1640.0, 1000.0, 220.0, 20.0);
    let mut l = shape_layer("lignes", b, gfx::tiny_gray(220.0, 3));
    pop_box(&mut l, &b, 3.5, 0.6, Pop::WipeX);
    sc.add(l);
    let (mut l, _) = T::new(t.we, 1150.0, 1090.0, 150.0, MIN).layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 3.75, stagger_beats: 0.125, duration_beats: 0.8, distance: 0.6)"),
    );
    sc.add(l);
    let b = Bx::new(1300.0, 1205.0, 300.0, 26.0).origin(0.0, 0.5);
    let mut l = div("barre", b, col(OR), false);
    pop_box(&mut l, &b, 4.0, 0.7, Pop::Sx);
    sc.add(l);
    let (mut l, _) = T::new(t.been, 880.0, 1205.0, 84.0, MIN).layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 4.25, stagger_beats: 0.12, duration_beats: 0.8, distance: 0.6)"),
    );
    sc.add(l);
    let b = Bx::new(820.0, 900.0, 200.0, 40.0);
    let mut l = shape_layer("méta", b, gfx::tiny_gray(200.0, 5));
    pop_box(&mut l, &b, 3.25, 0.6, Pop::WipeX);
    sc.add(l);
    let (mut l, tb) = T::mk("2026/12/09", 880.0, 950.0, 18.0, BOD, "#000000").layer(fonts);
    pop_text(&mut l, &tb, 3.25, 0.6, Pop::Fade);
    sc.add(l);
}

/// B3 : 踊って & 揺れて + icônes reliées.
fn b3(sc: &mut Scene, fonts: &mut Fonts, t: &Txt) {
    let (gb0, end) = (sc.gb0, sc.end);
    let icon = |sc: &mut Scene, name: &str, x: f64, y: f64, c: &str, at: f64, amp: f64, ph: f64| {
        let b = Bx::new(x, y, 64.0, 64.0);
        let mut l = shape_layer(name, b, gfx::icon(t.icon, col(c)));
        pop_box(&mut l, &b, at, 0.5, Pop::Scale);
        l.transform.rotation = bake1(|lt| (lt * 3.0 + ph).sin() * amp, at, end, gb0, 0.02);
        sc.add(l);
    };
    icon(sc, "icône", 1020.0, 1395.0, INK, 4.75, 8.0, 0.0);
    icon(sc, "icône orange", 1580.0, 1600.0, OR, 5.5, 10.0, 1.0);
    sc.add(shape_layer(
        "courbe",
        Bx::new(1040.0, 1450.0, 560.0, 200.0),
        vec![trimmed(
            path_items("M20 10 C 40 160, 300 60, 360 130 S 520 170, 545 165"),
            stroke(col("#45454c"), 1.6, LineCap::Butt),
            5.0,
            0.9,
            E::InOutCubic,
        )],
    ));
    let (mut l, _) = T::new(t.w1, 1110.0, 1325.0, 175.0, MIN).layer(fonts);
    animate(
        &mut l,
        preset(
            "Rise(start_beats: 4.75, stagger_beats: 0.125, duration_beats: 0.9, distance: 0.55)",
        ),
    );
    sc.add(l);
    let amp = if t.amp.is_empty() { "・" } else { t.amp };
    let (mut l, _) = T::new(amp, 1400.0, 1500.0, 120.0, BOD)
        .italic()
        .color(col(OR))
        .layer(fonts);
    animate(
        &mut l,
        preset("Pop(start_beats: 5.5, stagger_beats: 0.1, duration_beats: 0.55)"),
    );
    sc.add(l);
    // 揺れて : révélé par un bloc noir qui balaie (preset BlockReveal).
    let (mut l, _) = T::new(t.w2, 1170.0, 1610.0, 175.0, MIN).layer(fonts);
    animate(
        &mut l,
        preset("BlockReveal(start_beats: 5.75, duration_beats: 1.25)"),
    );
    sc.add(l);
    let b = Bx::new(1135.0, 1620.0, 18.0, 170.0);
    let mut l = div("taquet", b, col(INK), false);
    pop_box(&mut l, &b, 5.75, 0.4, Pop::Sy);
    sc.add(l);
    for (name, x, y, h) in [
        ("filet gauche", 880.0, 1330.0, 380.0),
        ("filet droit", 1800.0, 1300.0, 330.0),
    ] {
        let b = Bx::new(x, y, 1.6, h).origin(0.5, 0.0);
        let mut l = div(name, b, col(INK), false);
        pop_box(&mut l, &b, 5.0, 0.9, Pop::Sy);
        sc.add(l);
    }
    let b = Bx::new(1830.0, 1650.0, 34.0, 34.0);
    let mut items = path_items("M17 0 L21 13 L34 17 L21 21 L17 34 L13 21 L0 17 L13 13Z");
    items.push(ShapeItem::fill(col(OR)));
    let mut l = shape_layer("étincelle", b, vec![group(items)]);
    pop_box(&mut l, &b, 6.0, 0.5, Pop::Scale);
    l.transform.rotation = kf(&[(0.0, 0.0, E::Linear), (end, end * 60.0, E::Linear)]);
    sc.add(l);
}
