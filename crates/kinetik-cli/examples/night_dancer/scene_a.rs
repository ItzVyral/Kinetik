//! Scène A — collage d'ouverture et pan (`buildA`), et sa reprise A'.

use crate::common::{drift, sprinkle};
use crate::gfx;
use crate::kit::*;
use kinetik_anim::Rng;
use kinetik_core::{Animator, Composition, LineCap, Mask, Path, Property, ShapeItem, TextAnimator};

const IQ: E = E::InOutQuart;

/// `buildA(root, seed, q, camShift)`. `gb0` : beat global du temps local 0 ; `end` : fin en
/// temps local. Renvoie la comp de la scène et ses précomps.
pub fn build(
    fonts: &mut Fonts,
    id: &str,
    seed: i64,
    q: [f64; 4],
    cam_shift: f64,
    gb0: f64,
    end: f64,
) -> Vec<Composition> {
    let mut sc = Scene::new(gb0, end);
    let qq = cam_shift;
    let cam = Cam {
        center: v(W / 2.0, H / 2.0),
        x: vec![
            (0.0, 820.0, E::Linear),
            (1.0, 1060.0, E::InOutCubic),
            (2.0, 1170.0, E::Linear),
            (2.5, 1500.0, E::Snap),
            (3.0, 1560.0, E::Linear),
            (3.5, 2150.0, E::Snap),
            (4.5, 2250.0, E::Linear),
            (5.0, 2700.0, E::Snap),
            (5.5, 2760.0, E::Linear),
            (6.0, 3080.0, E::Snap),
            (6.5 + qq, 3150.0, E::Linear),
            (7.0 + qq, 4080.0, E::Snap),
            (9.4, 4190.0, E::OutCubic),
        ],
        y: vec![
            (0.0, 520.0, E::Linear),
            (2.0, 525.0, E::Linear),
            (2.5, 510.0, E::Snap),
            (3.0, 515.0, E::Linear),
            (3.5, 540.0, E::Snap),
            (4.5, 545.0, E::Linear),
            (5.0, 560.0, E::Snap),
            (5.5, 560.0, IQ),
            (6.0, 520.0, E::Snap),
            (6.5 + qq, 520.0, IQ),
            (7.0 + qq, 545.0, E::Snap),
            (9.4, 545.0, IQ),
        ],
        s: vec![
            (0.0, 1.0, E::Linear),
            (1.0, 1.04, E::InOutCubic),
            (2.0, 1.06, E::Linear),
            (2.5, 1.14, E::Snap),
            (3.0, 1.16, E::Linear),
            (3.5, 1.04, E::Snap),
            (4.5, 1.06, E::Linear),
            (5.0, 1.1, E::Snap),
            (5.5, 1.11, E::Linear),
            (6.0, 1.02, E::Snap),
            (6.5 + qq, 1.03, E::Linear),
            (7.0 + qq, 1.0, E::Snap),
            (9.4, 1.1, E::OutCubic),
        ],
        r: vec![
            (0.0, 0.0, E::Linear),
            (2.0, -0.4, E::Linear),
            (2.5, -1.4, E::Snap),
            (3.0, -1.5, IQ),
            (3.5, 0.6, E::Snap),
            (4.5, 0.5, IQ),
            (5.0, -0.5, E::Snap),
            (6.0, 0.0, E::Snap),
            (7.0 + qq, 0.0, E::Snap),
            (9.4, -1.0, IQ),
        ],
        pulse: true,
    };
    let xs = cam.x.clone();
    let drift_id = format!("{id} · formes floues");
    let (drift_comp, drift_layer) = drift(&sc, &drift_id, seed + 1, 12, 0.35, move |lt| {
        -kf_eval(&xs, lt) * 0.08
    });
    sc.root(drift_layer);
    // Le contenu sous la caméra est une précomp : le flou de caméra (`applyMB`) s'y applique.
    let mut w = Scene::new(gb0, end);
    w.world = camera(&mut w, &cam, None);

    panel(&mut w, fonts, seed);
    squares(&mut w, fonts);
    a1(&mut w, fonts);
    a2(&mut w, fonts);
    a3(&mut w, fonts, q);

    sprinkle(
        &mut w,
        fonts,
        seed + 5,
        [680.0, 60.0, 2200.0, 1000.0],
        0.3,
        3.5,
        34,
    );
    sprinkle(
        &mut w,
        fonts,
        seed + 6,
        [2100.0, 120.0, 3500.0, 980.0],
        3.4,
        6.0,
        30,
    );
    sprinkle(
        &mut w,
        fonts,
        seed + 7,
        [3500.0, 120.0, 4700.0, 980.0],
        q[0] - 0.25,
        q[3],
        16,
    );

    let world_id = format!("{id} · monde");
    let mut wl = precomp_layer("caméra (monde)", &world_id);
    wl.effects = camera_blur(cam2d_sigma(&cam, 0.12), gb0, end);
    sc.root(wl);
    vec![
        sc.into_comp(id, "#00000000"),
        w.into_comp(&world_id, "#00000000"),
        drift_comp,
    ]
}

/// Panneau illustration (lune, ville en ligne claire).
fn panel(sc: &mut Scene, fonts: &mut Fonts, seed: i64) {
    let line = col("#8d88b4");
    let dark = col("#55526e");
    let pg = [(0.0, col("#E3E1F0")), (1.0, col("#ECEBF2"))];
    let mut g = vec![
        group(vec![
            rect_item(0.0, 0.0, 580.0, 1160.0),
            lin_grad(v(0.0, 0.0), v(0.0, 1160.0), &pg),
        ]),
        group(vec![
            ellipse_item(330.0, 360.0, 190.0, 190.0),
            stroke(line, 2.0, LineCap::Butt),
        ]),
        group(vec![
            ellipse_item(410.0, 320.0, 170.0, 170.0),
            lin_grad(v(0.0, 150.0), v(0.0, 490.0), &pg),
        ]),
        group(vec![
            ellipse_item(330.0, 360.0, 232.0, 232.0),
            dashed(col("#b9b5d6"), 1.0, 3.0, 7.0),
        ]),
    ];
    let mut p = |d: &str, c, w| {
        let mut items = path_items(d);
        items.push(stroke(c, w, LineCap::Butt));
        g.push(group(items));
    };
    p("M120 700 C 220 640, 300 760, 520 620", line, 1.6);
    p("M60 760 L 300 690", dark, 1.2);
    p("M90 520 L 160 590 M150 520 L 90 600", dark, 1.4);
    // Ville (rng(seed + 9)), décalée de 80 px vers le bas.
    let mut rr = Rng::new(seed + 9);
    let mut cx = 0.0;
    while cx < 560.0 {
        let bw = 30.0 + rr.next_f64() * 50.0;
        let bh = 80.0 + rr.next_f64() * 260.0;
        g.push(group(vec![
            rect_item(cx, 1080.0 - bh + 80.0, bw, bh),
            stroke(line, 1.4, LineCap::Butt),
        ]));
        let mut wy = 1080.0 - bh + 14.0;
        while wy < 1070.0 {
            let mut wx = cx + 7.0;
            while wx < cx + bw - 6.0 {
                if rr.next_f64() < 0.35 {
                    g.push(group(vec![
                        rect_item(wx, wy + 80.0, 5.0, 8.0),
                        ShapeItem::fill(col("#b8b3d8")),
                    ]));
                }
                wx += 12.0;
            }
            wy += 22.0;
        }
        cx += bw + 4.0;
    }
    let b = Bx::new(40.0, -40.0, 580.0, 1160.0);
    let mut l = shape_layer("panneau", b, g);
    let pos = b.pos();
    l.transform.position = kf(&[
        (0.0, pos + v(40.0, 0.0), E::Linear),
        (3.0, pos + v(-30.0, 0.0), E::OutCubic),
    ]);
    l.transform.opacity = 78.0.into();
    let i = sc.add(l);
    let mut cap = T::mk(
        "→ 夜の街 / all night long",
        0.0,
        0.0,
        14.0,
        INTER,
        "#55526e",
    )
    .layer(fonts)
    .0;
    cap.transform.position = v(40.0, 1110.0).into();
    cap.transform.opacity = 78.0.into();
    cap.parent = sc.id(i);
    sc.add(cap);
}

/// Carrés jaune / noir / bleu, grille, billet fantôme, ねえ、, 今夜, losange.
fn squares(sc: &mut Scene, fonts: &mut Fonts) {
    let sq = |sc: &mut Scene, name: &str, b: Bx, c: &str, at: f64, r0: f64| {
        let mut l = div(name, b, col(c), false);
        pop_box(&mut l, &b, at, 0.55, Pop::Scale);
        l.transform.rotation = kf(&[(at, r0, E::Linear), (at + 0.8, 0.0, E::OutExpo)]);
        sc.add(l)
    };
    sq(
        sc,
        "carré jaune",
        Bx::new(690.0, 150.0, 230.0, 230.0),
        YEL,
        0.0,
        -25.0,
    );
    sq(
        sc,
        "carré noir",
        Bx::new(780.0, 240.0, 230.0, 230.0),
        INK,
        0.25,
        20.0,
    );
    let ib = sq(
        sc,
        "carré bleu",
        Bx::new(870.0, 330.0, 240.0, 240.0),
        BLUE,
        0.5,
        -15.0,
    );
    // 夜 dans le carré bleu (overflow: hidden) : enfant du carré, masqué par sa boîte.
    let (mut l, tb) = T::new("夜", 0.0, 0.0, 190.0, DELA)
        .color(col(YEL))
        .layer(fonts);
    l.transform.position = v(18.0, 8.0 - tb.top).into();
    l.parent = sc.id(ib);
    l.masks.push(Mask::new(
        Path::polyline(
            [
                v(-18.0, -8.0 + tb.top),
                v(222.0, -8.0 + tb.top),
                v(222.0, 232.0 + tb.top),
                v(-18.0, 232.0 + tb.top),
            ],
            true,
        )
        .into(),
    ));
    animate(
        &mut l,
        preset("Rise(start_beats: 0.75, stagger_beats: 0.1, duration_beats: 0.7, distance: 0.9)"),
    );
    sc.add(l);

    let b = Bx::new(1230.0, 300.0, 560.0, 400.0);
    let mut l = shape_layer(
        "grille",
        b,
        gfx::grid(560.0, 400.0, 40.0, col("#CFCDD5"), 1.2),
    );
    pop_box(&mut l, &b, 1.0, 0.9, Pop::WipeX);
    sc.add(l);
    let b = Bx::new(1180.0, 280.0, 640.0, 330.0);
    let mut l = shape_layer(
        "billet fantôme",
        b,
        gfx::ticket(640.0, 330.0, col("#E4E3E8"), Some(col("#D3D2D9"))),
    );
    pop_box(&mut l, &b, 0.5, 0.9, Pop::Fade);
    l.transform.rotation = (-6.0).into();
    sc.add(l);
    let (mut l, _) = T::new("MIDNIGHT", 1230.0, 330.0, 92.0, BOD)
        .italic()
        .color(col("#D8D7DD"))
        .layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 0.75, stagger_beats: 0.05, duration_beats: 0.8, distance: 0.4)"),
    );
    sc.add(l);

    // ねえ、 + barre orange.
    let b = Bx::new(1090.0, 262.0, 600.0, 64.0).origin(0.0, 0.5);
    let mut l = div("barre orange", b, col(OR), false);
    pop_box(&mut l, &b, 1.0, 0.7, Pop::Sx);
    sc.add(l);
    let mut g = vec![group(vec![
        poly_item(&[v(0.0, 7.0), v(200.0, 7.0)], false),
        stroke(col(INK), 2.0, LineCap::Butt),
    ])];
    for i in 0..14u32 {
        let hh = 2.0 + f64::from(i * 53 % 7);
        g.push(group(vec![
            rect_item(30.0 + f64::from(i) * 6.0, 7.0 - hh, 2.4, 2.0 * hh),
            ShapeItem::fill(col(INK)),
        ]));
    }
    let b = Bx::new(1690.0, 290.0, 200.0, 14.0);
    let mut l = shape_layer("trait de la barre", b, g);
    pop_box(&mut l, &b, 1.25, 0.7, Pop::WipeX);
    sc.add(l);
    let (mut l, _) = T::new("ねえ、", 1100.0, 120.0, 190.0, DELA).layer(fonts);
    animate(
        &mut l,
        preset(&format!(
            "Pop(start_beats: 0.5, stagger_beats: 0.25, duration_beats: 0.55, rotation: -14.0, alternate: true, drop: {:?})",
            -40.0 / 190.0
        )),
    );
    sc.add(l);

    // 今夜 : contour, flash orange / bleu.
    let (mut l, _) = T::new("今夜", 1300.0, 380.0, 230.0, GOTH)
        .w(900.0)
        .stroke(col(INK), 3.0)
        .layer(fonts);
    animate(
        &mut l,
        preset("ColorFlicker(start_beats: 2.0, stagger_beats: 0.25, duration_beats: 0.5)"),
    );
    sc.add(l);

    // Losange orange (double contour en box-shadow) + 踊, 君, triangle.
    let b = Bx::new(1830.0, 330.0, 300.0, 300.0);
    let mut l = shape_layer(
        "losange",
        b,
        vec![
            group(vec![
                rect_item(-10.0, -10.0, 320.0, 320.0),
                ShapeItem::fill(col(OR)),
            ]),
            group(vec![
                rect_item(-7.0, -7.0, 314.0, 314.0),
                ShapeItem::fill(col(BG)),
            ]),
            group(vec![
                rect_item(0.0, 0.0, 300.0, 300.0),
                ShapeItem::fill(col(OR)),
            ]),
        ],
    );
    pop_box(&mut l, &b, 2.5, 0.7, Pop::Scale);
    l.transform.rotation = kf(&[(2.5, -135.0, E::Linear), (3.2, 45.0, E::OutExpo)]);
    sc.add(l);
    let (mut l, _) = T::new("踊", 1880.0, 380.0, 200.0, DELA)
        .color(col("#ffffff"))
        .layer(fonts);
    animate(
        &mut l,
        preset("Pop(start_beats: 2.75, stagger_beats: 0.1, duration_beats: 0.55)"),
    );
    sc.add(l);
    let (mut l, _) = T::new("君", 1905.0, 655.0, 150.0, MIN)
        .w(600.0)
        .layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 3.0, stagger_beats: 0.1, duration_beats: 0.8, distance: 0.8)"),
    );
    sc.add(l);
    let b = Bx::new(1958.0, 820.0, 44.0, 30.0);
    let mut l = shape_layer(
        "triangle",
        b,
        vec![group(vec![
            poly_item(&[v(22.0, 2.0), v(42.0, 28.0), v(2.0, 28.0)], true),
            stroke(col(INK), 1.4, LineCap::Butt),
            ShapeItem::fill(col(YEL)),
        ])],
    );
    pop_box(&mut l, &b, 3.25, 0.5, Pop::Scale);
    sc.add(l);
    let (mut l, tb) = T::mk("a.", 1952.0, 856.0, 12.0, INTER, "#55555c").layer(fonts);
    pop_text(&mut l, &tb, 3.5, 0.5, Pop::Fade);
    sc.add(l);
}

/// Légendes, signature, barres.
fn a1(sc: &mut Scene, fonts: &mut Fonts) {
    let (mut l, tb) = T::mk(
        "後悔なんて、ひとつもない",
        1300.0,
        690.0,
        16.0,
        GOTH,
        "#4b4b52",
    )
    .ls(0.08)
    .layer(fonts);
    pop_text(&mut l, &tb, 1.5, 0.6, Pop::Fade);
    sc.add(l);
    let b = Bx::new(1330.0, 730.0, 160.0, 50.0);
    let mut line2 = path_items("M10 46 L 150 30");
    line2.push(stroke(col(INK), 1.0, LineCap::Butt));
    let l = shape_layer(
        "signature",
        b,
        vec![
            trimmed(
                path_items("M4 40 C 30 10, 60 50, 90 22 S 140 30, 156 6"),
                stroke(col(INK), 1.6, LineCap::Butt),
                1.75,
                0.9,
                E::InOutCubic,
            ),
            group(line2),
        ],
    );
    sc.add(l);
    let b = Bx::new(1830.0, 760.0, 13.0, 18.0);
    let mut l = shape_layer("barres", b, gfx::bars(col(INK)));
    pop_box(&mut l, &b, 3.5, 0.4, Pop::Scale);
    sc.add(l);
}

/// A2 : gribouillis, 聞かせて, vignettes, ずっと, その / 声で / zigzag / 言って.
fn a2(sc: &mut Scene, fonts: &mut Fonts) {
    let b = Bx::new(2120.0, 330.0, 150.0, 260.0);
    let mut l = shape_layer(
        "gribouillis",
        b,
        vec![trimmed(
            path_items(
                "M120 20 C 20 30, 140 70, 50 90 C -20 110, 120 130, 40 160 C -10 180, 110 190, 60 230 C 40 248, 70 255, 90 250",
            ),
            stroke(col(INK), 7.0, LineCap::Round),
            3.25,
            0.8,
            E::InOutCubic,
        )],
    );
    let pos = b.pos();
    l.transform.position = bake(
        |lt| pos + v((lt * 3.0).sin() * 3.0, 0.0),
        3.25,
        sc.end,
        sc.gb0,
        0.05,
    );
    sc.add(l);

    let (mut l, _) = T::new("聞かせて", 2250.0, 410.0, 128.0, DELA).layer(fonts);
    animate(
        &mut l,
        TextAnimator::Animator(Animator {
            name: "skewX(-10deg)".into(),
            skew: Some(Property::Static(-10.0)),
            ..Animator::default()
        }),
    );
    animate(
        &mut l,
        preset(
            "Slide(start_beats: 3.5, stagger_beats: 0.07, duration_beats: 0.8, direction: -1.2)",
        ),
    );
    sc.add(l);

    let b = Bx::new(2200.0, 175.0, 150.0, 70.0);
    let mut l = shape_layer(
        "vignette",
        b,
        gfx::ticket(150.0, 70.0, col("#1a1a1e"), Some(col("#3a3a40"))),
    );
    pop_box(&mut l, &b, 3.5, 0.6, Pop::WipeX);
    sc.add(l);
    let (mut l, tb) = T::mk("Nights", 2214.0, 190.0, 24.0, BOD, "#dddddd")
        .italic()
        .layer(fonts);
    pop_text(&mut l, &tb, 3.5, 0.6, Pop::Fade);
    sc.add(l);
    // Carré qui clignote orange / violet tous les quarts de temps.
    let mut toggles = Vec::new();
    let mut k = 0.0;
    while k <= sc.end {
        let c = if ((k * 4.0).round() as i64) % 2 == 1 {
            OR
        } else {
            "#3d2a63"
        };
        toggles.push((k, col(c)));
        k += 0.25;
    }
    let b = Bx::new(2420.0, 182.0, 52.0, 52.0);
    let mut l = shape_layer(
        "carré clignotant",
        b,
        vec![group(vec![
            rect_item(0.0, 0.0, 52.0, 52.0),
            ShapeItem::Fill {
                color: steps(&toggles),
                opacity: 100.0.into(),
                rule: Default::default(),
            },
        ])],
    );
    pop_box(&mut l, &b, 3.75, 0.5, Pop::Scale);
    sc.add(l);
    let (mut l, tb) = T::mk("acoustic wave", 2400.0, 248.0, 12.0, INTER, "#55555c").layer(fonts);
    pop_text(&mut l, &tb, 3.75, 0.5, Pop::Fade);
    sc.add(l);
    let b = Bx::new(2560.0, 470.0, 220.0, 1.5).origin(0.0, 0.5);
    let mut l = div("trait", b, col(INK), false);
    pop_box(&mut l, &b, 4.0, 0.8, Pop::Sx);
    sc.add(l);

    // ずっと : contour, puis remplissage dégradé or qui balaie.
    let (mut l, _) = T::new("ずっと", 2230.0, 600.0, 230.0, GOTH)
        .w(900.0)
        .ls(-0.02)
        .stroke(col(INK), 2.5)
        .grad(vec![
            (0.0, col(GOLD)),
            (0.45, col("#FFD58A")),
            (1.0, col(OR2)),
        ])
        .layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 3.75, stagger_beats: 0.125, duration_beats: 0.9, distance: 0.5)"),
    );
    animate(
        &mut l,
        preset("FillWipe(start_beats: 4.25, duration_beats: 1.25)"),
    );
    sc.add(l);
    let (mut l, tb) =
        T::mk("competition results", 2250.0, 845.0, 13.0, INTER, "#55555c").layer(fonts);
    pop_text(&mut l, &tb, 4.25, 0.5, Pop::Fade);
    sc.add(l);
    let b = Bx::new(2210.0, 836.0, 30.0, 1.4);
    let mut l = div("tiret", b, col(INK), false);
    pop_box(&mut l, &b, 4.25, 0.5, Pop::Sx);
    sc.add(l);

    let (mut l, _) = T::new("その", 2790.0, 470.0, 76.0, GOTH)
        .w(900.0)
        .layer(fonts);
    animate(
        &mut l,
        preset("Pop(start_beats: 4.5, stagger_beats: 0.12, duration_beats: 0.5)"),
    );
    sc.add(l);
    let (mut l, _) = T::new("声で", 2920.0, 345.0, 120.0, MIN).layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 4.75, stagger_beats: 0.125, duration_beats: 0.9, distance: 0.6)"),
    );
    sc.add(l);
    let b = Bx::new(3010.0, 360.0, 360.0, 230.0);
    let l = shape_layer(
        "zigzag orange",
        b,
        vec![trimmed(
            path_items(
                "M20 40 C 140 10, 300 0, 330 30 C 350 60, 60 100, 40 130 C 20 160, 320 120, 340 150 C 355 175, 120 200, 60 215",
            ),
            stroke(col(OR), 44.0, LineCap::Round),
            5.0,
            0.7,
            E::InOutCubic,
        )],
    );
    sc.add(l);
    let (mut l, _) = T::new("言って", 3220.0, 395.0, 128.0, MIN).layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 5.5, stagger_beats: 0.125, duration_beats: 0.9, distance: 0.7)"),
    );
    sc.add(l);
    let b = Bx::new(2840.0, 455.0, 34.0, 22.0);
    let mut l = shape_layer("mini image", b, gfx::night_image(34.0, 22.0, 11));
    pop_box(&mut l, &b, 4.5, 0.4, Pop::Scale);
    sc.add(l);
    let b = Bx::new(3560.0, 330.0, 2.5, 440.0).origin(0.5, 0.0);
    let mut l = div("séparateur", b, col(INK), false);
    pop_box(&mut l, &b, 6.0, 0.8, Pop::Sy);
    sc.add(l);
}

/// A3 : grande citation.
fn a3(sc: &mut Scene, fonts: &mut Fonts, q: [f64; 4]) {
    for (i, (s, x, y)) in [
        ("「好き", 3690.0, 240.0),
        ("って", 4010.0, 455.0),
        ("言って」", 3830.0, 670.0),
    ]
    .into_iter()
    .enumerate()
    {
        let (mut l, _) = T::new(s, x, y, 210.0, MIN).layer(fonts);
        animate(
            &mut l,
            preset(&format!(
                "Rise(start_beats: {:?}, stagger_beats: 0.125, duration_beats: 1.0, distance: 0.5)",
                q[i]
            )),
        );
        sc.add(l);
    }
    let mut pts = vec![v(0.0, 15.0)];
    for i in 0..12 {
        pts.push(v(
            f64::from(i + 1) * 27.0,
            if i % 2 == 1 { 15.0 } else { 3.0 },
        ));
    }
    let b = Bx::new(3900.0, 880.0, 330.0, 30.0);
    let l = shape_layer(
        "vague rouge",
        b,
        vec![trimmed(
            vec![poly_item(&pts, false)],
            stroke(col(RED), 2.4, LineCap::Butt),
            q[3],
            0.7,
            E::InOutCubic,
        )],
    );
    sc.add(l);
    let (mut l, tb) = T::mk("“ 01 —", 3640.0, 210.0, 18.0, BOD, "#55555c").layer(fonts);
    pop_text(&mut l, &tb, q[0], 0.5, Pop::Fade);
    sc.add(l);
}
