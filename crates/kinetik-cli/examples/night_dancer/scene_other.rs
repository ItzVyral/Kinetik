//! Scènes C (cadre gris, écriture à la main), D (parties 2D : la 3D est la phase 7) et FIN.

use crate::gfx;
use crate::kit::*;
use kinetik_core::{Composition, Layer, LayerKind, LineCap, Mask, Path, ShapeItem, Transform};

const IQ: E = E::InOutQuart;

fn hud_text(sc: &mut Scene, fonts: &mut Fonts, s: &str, x: f64, y: f64, c: &str) {
    // « ✱ » n'existe dans aucune police livrée (Chrome le prend dans une police système) :
    // astérisque à huit branches dessiné, chasse de 10 px comme Inter.
    if let Some(rest) = s.strip_prefix("✱") {
        let (cx, cy, r) = (x + 5.0, y - 4.6, 4.6);
        let mut items = Vec::new();
        for i in 0..4 {
            let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
            let d = v(a.cos() * r, a.sin() * r);
            items.push(poly_item(&[v(cx, cy) - d, v(cx, cy) + d], false));
        }
        items.push(stroke(col(c), 2.2, LineCap::Round));
        sc.root(shape_layer(
            "✱",
            Bx::new(0.0, 0.0, W, H).origin(0.0, 0.0),
            vec![group(items)],
        ));
        hud_text(sc, fonts, rest.trim_start(), x + 14.0, y, c);
        return;
    }
    let mut l = T::mk(s, 0.0, 0.0, 12.0, INTER, c).layer(fonts).0;
    // `<text x y>` : (x, y) est sur la ligne de base.
    l.transform.position = v(x, y).into();
    sc.root(l);
}

/// `buildC`.
pub fn build_c(fonts: &mut Fonts, gb0: f64, end: f64) -> Vec<Composition> {
    // Contenu du cadre (overflow: hidden) : précomp, masquée par la largeur animée du cadre.
    let mut fr = Scene::new(gb0, end);
    let g = P2 { at: 1.0, dur: 0.5 };
    let mut bgl = shape_layer(
        "fond du cadre",
        Bx::new(0.0, 0.0, W, H).origin(0.0, 0.0),
        vec![group(vec![
            rect_item(0.0, 0.0, W, H),
            lin_grad(
                v(0.0, 0.0),
                v(0.0, H),
                &[(0.0, col("#BDBDC1")), (1.0, col("#A6A6AB"))],
            ),
        ])],
    );
    bgl.transform.position = v(0.0, 0.0).into();
    fr.root(bgl);
    let b = Bx::new(300.0, -400.0, 900.0, 2200.0);
    let mut band = shape_layer(
        "reflet",
        b,
        vec![group(vec![
            rect_item(0.0, 0.0, 900.0, 2200.0),
            lin_grad(
                v(0.0, 0.0),
                v(900.0, 0.0),
                &[
                    (0.0, rgba(255, 255, 255, 0.0)),
                    (0.5, rgba(255, 255, 255, 0.22)),
                    (1.0, rgba(255, 255, 255, 0.0)),
                ],
            ),
        ])],
    );
    let pos = b.pos();
    band.transform.position = kf(&[
        (0.0, pos, E::Linear),
        (end, pos + v(end * 40.0, 0.0), E::Linear),
    ]);
    band.transform.rotation = 38.0.into();
    fr.root(band);
    let cam = Cam {
        center: v(820.0, 540.0),
        x: vec![(0.0, 820.0, E::Linear), (1.5, 860.0, E::Linear)],
        y: vec![
            (0.0, 520.0, E::Linear),
            (1.0, 540.0, E::Linear),
            (1.5, 280.0, E::InExpo),
        ],
        s: vec![
            (0.0, 1.0, E::Linear),
            (1.0, 1.1, E::OutCubic),
            (1.5, 1.35, E::InExpo),
        ],
        r: vec![(0.0, -1.0, E::Linear), (1.5, 1.5, IQ)],
        pulse: false,
    };
    fr.world = camera(&mut fr, &cam, None);

    let b = Bx::new(420.0, 200.0, 760.0, 400.0);
    let mut l = shape_layer(
        "billet fantôme",
        b,
        gfx::ticket(
            760.0,
            400.0,
            rgba(90, 90, 96, 0.18),
            Some(rgba(60, 60, 66, 0.22)),
        ),
    );
    pop_box(&mut l, &b, 0.0, 0.6, Pop::Fade);
    l.transform.rotation = kf(&[(0.0, -16.0, E::Linear), (end, -16.0 + end * 1.5, E::Linear)]);
    fr.add(l);
    let tt = T::mk("夜の街", 470.0, 250.0, 120.0, MIN, "#000000").color(rgba(60, 60, 66, 0.22));
    let (mut l, tb) = tt.layer(fonts);
    tb.pivot(&mut l, 0.5, 0.5);
    pop_text(&mut l, &tb, 0.05, 0.6, Pop::Fade);
    l.transform.rotation = kf(&[(0.0, -16.0, E::Linear), (end, -16.0 + end * 1.5, E::Linear)]);
    fr.add(l);
    // Écriture à la main : premier tracé, jambage, point.
    let ink = col(INK);
    fr.add(shape_layer(
        "écriture",
        Bx::new(560.0, 260.0, 640.0, 330.0),
        vec![
            trimmed(
                path_items("M0 320 C 80 200, 150 90, 200 40 C 230 10, 240 60, 230 160 C 228 200, 226 230, 232 236 C 250 120, 290 20, 320 30 C 345 40, 330 170, 335 232 C 350 120, 390 20, 420 32 C 445 44, 430 170, 436 232 C 452 120, 492 24, 520 34 C 544 44, 528 160, 532 228"),
                stroke(ink, 7.0, LineCap::Round),
                0.0,
                1.0,
                E::InOutCubic,
            ),
            trimmed(
                path_items("M600 40 C 604 90, 600 150, 596 190"),
                stroke(ink, 7.0, LineCap::Round),
                1.0,
                0.25,
                E::OutCubic,
            ),
            {
                let mut gr = group(vec![ellipse_item(594.0, 228.0, 6.0, 6.0), ShapeItem::fill(ink)]);
                gr.transform = Transform {
                    opacity: steps(&[(0.0, 0.0), (1.25 + 1e-6, 100.0)]),
                    ..Transform::default()
                };
                gr
            },
        ],
    ));
    let (mut l, _) = T::new("そして", 300.0, 640.0, 110.0, MIN).layer(fonts);
    animate(
        &mut l,
        preset("Rise(start_beats: 0.0, stagger_beats: 0.125, duration_beats: 0.8, distance: 0.6)"),
    );
    fr.add(l);
    let (mut l, tb) = T::mk("朝が来るまで、ずっと", 330.0, 768.0, 20.0, GOTH, "#2d2d32")
        .ls(0.1)
        .layer(fonts);
    pop_text(&mut l, &tb, 0.25, 0.5, Pop::Fade);
    fr.add(l);
    let b = Bx::new(300.0, 800.0, 400.0, 1.4).origin(0.0, 0.5);
    let mut l = div("souligné", b, ink, false);
    pop_box(&mut l, &b, 0.25, 0.6, Pop::Sx);
    fr.add(l);
    fr.add(shape_layer(
        "flèche",
        Bx::new(1260.0, 700.0, 200.0, 200.0),
        vec![trimmed(
            path_items("M180 180 L 20 20 M20 130 V20 H130"),
            stroke(ink, 18.0, LineCap::Square),
            0.25,
            0.6,
            E::OutCubic,
        )],
    ));
    let (mut l, tb) = T::mk("#01", 1450.0, 520.0, 60.0, BOD, "#000000")
        .color(rgba(40, 40, 44, 0.5))
        .layer(fonts);
    pop_text(&mut l, &tb, 0.5, 0.5, Pop::Fade);
    fr.add(l);
    let b = Bx::new(180.0, 870.0, 260.0, 40.0);
    let mut l = shape_layer("lignes", b, gfx::tiny_lines(260.0, 5, col("#2d2d32")));
    pop_box(&mut l, &b, 0.25, 0.5, Pop::WipeX);
    fr.add(l);
    let b = Bx::new(470.0, 880.0, 13.0, 18.0);
    let mut l = shape_layer("barres", b, gfx::bars(ink));
    pop_box(&mut l, &b, 0.5, 0.4, Pop::Scale);
    fr.add(l);
    let b = Bx::new(1380.0, 380.0, 120.0, 1.5);
    let mut l = div("trait", b, ink, false);
    pop_box(&mut l, &b, 0.5, 0.5, Pop::Sx);
    fr.add(l);
    let frame_comp = fr.into_comp("C · cadre", "#00000000");

    // Racine : fond, cadre (s'élargit en 1 → 1,5 beat), HUD, voile blanc.
    let mut sc = Scene::new(gb0, end);
    sc.root(solid("fond", "#46454B"));
    let mut fl = Layer::new("cadre", LayerKind::Comp("C · cadre".into()));
    fl.transform.position = kf(&[
        (g.at, v(150.0, 0.0), E::Linear),
        (g.at + g.dur, v(0.0, 0.0), E::InCubic),
    ]);
    let frame_rect = |w: f64| Path::polyline([v(0.0, 0.0), v(w, 0.0), v(w, H), v(0.0, H)], true);
    fl.masks.push(Mask::new(kf(&[
        (g.at, frame_rect(1640.0), E::Linear),
        (g.at + g.dur, frame_rect(W), E::InCubic),
    ])));
    // `applyMB(frame, mb, 0, Δy·s·0,15)` : flou vertical de la plongée finale.
    let vertical = cam2d_sigma(&cam, 0.15);
    fl.effects = camera_blur(move |lt| (0.0, vertical(lt).1), gb0, end);
    sc.root(fl);
    let hud = rgba(0, 0, 0, 0.35);
    sc.root(shape_layer(
        "HUD",
        Bx::new(0.0, 0.0, W, H).origin(0.0, 0.0),
        vec![
            group(vec![
                rect_item(240.0, 40.0, 1.5, 1000.0),
                ShapeItem::fill(hud),
            ]),
            group(vec![
                rect_item(1680.0, 40.0, 1.5, 1000.0),
                ShapeItem::fill(hud),
            ]),
            group(vec![
                rect_item(1700.0, 1036.0, 40.0, 14.0),
                ShapeItem::fill(ink),
            ]),
            group(vec![
                rect_item(900.0, 16.0, 16.0, 2.0),
                ShapeItem::fill(col("#333333")),
            ]),
        ],
    ));
    hud_text(&mut sc, fonts, "* : !", 1730.0, 30.0, "#1b1b1e");
    hud_text(&mut sc, fonts, "↖", 1750.0, 1048.0, INK);
    hud_text(&mut sc, fonts, "✱ ∷", 172.0, 1048.0, INK);
    let mut white = solid("voile blanc", "#F1F1F3");
    white.transform.opacity = kf(&[(g.at, 0.0, E::Linear), (g.at + g.dur, 95.0, E::InCubic)]);
    sc.root(white);
    vec![sc.into_comp("C", "#46454B"), frame_comp]
}

struct P2 {
    at: f64,
    dur: f64,
}

/// `buildD` : la perspective 3D (précomp, voir `scene_d3`) puis l'étoile, les étiquettes et le
/// HUD à l'écran.
pub fn build_d(fonts: &mut Fonts, gb0: f64, end: f64) -> Vec<Composition> {
    let mut sc = Scene::new(gb0, end);
    sc.root(solid("fond", "#C8C8CC"));
    let keys = crate::scene_d3::keys();
    let inner = crate::scene_d3::build(fonts, gb0, end);
    let mut pl = precomp_layer("perspective (3D)", "D · 3D");
    pl.transform.position = v(0.0, -crate::scene_d3::OY).into();
    pl.effects = camera_blur(crate::scene_d3::sigma(&keys), gb0, end);
    sc.root(pl);
    let b = Bx::new(880.0, 14.0, 140.0, 140.0);
    let mut l = shape_layer("étoile", b, gfx::starburst(70.0, 18, col(OR)));
    l.in_beats = Some(2.5);
    l.transform.scale = bake(
        |lt| {
            let bu = clamp01((lt - 2.5) / 0.5);
            let s = kinetik_anim::ease(E::OutBackStrong, bu) * (1.0 + (lt * 9.0).sin() * 0.04);
            s2(s * 100.0)
        },
        2.5,
        end,
        gb0,
        0.05,
    );
    l.transform.rotation = kf(&[(0.0, 0.0, E::Linear), (end, end * 30.0, E::Linear)]);
    sc.root(l);
    for (i, (s, x, y)) in [
        ("この", 230.0, 64.0),
        ("夜の", 850.0, 54.0),
        ("すべて", 1430.0, 74.0),
    ]
    .into_iter()
    .enumerate()
    {
        let (mut l, _) = T::new(s, x, y, 64.0, MIN)
            .color(col("#1d1d21"))
            .layer(fonts);
        animate(
            &mut l,
            preset(&format!(
                "Glitch(start_beats: {:?}, stagger_beats: 0.125, duration_beats: 0.5)",
                0.25 + i as f64 * 0.25
            )),
        );
        sc.root(l);
    }
    let (mut l, _) = T::new("言って ・ 好き ・ って", 150.0, 170.0, 26.0, GOTH)
        .w(700.0)
        .color(col("#1d1d21"))
        .layer(fonts);
    animate(
        &mut l,
        preset("Typewriter(start_beats: 2.5, stagger_beats: 0.0625, cursor: false)"),
    );
    sc.root(l);
    let ink = col(INK);
    let hud = rgba(0, 0, 0, 0.4);
    sc.root(shape_layer(
        "HUD",
        Bx::new(0.0, 0.0, W, H).origin(0.0, 0.0),
        vec![
            group(vec![
                rect_item(36.0, 40.0, 1.2, 1000.0),
                ShapeItem::fill(hud),
            ]),
            group(vec![
                rect_item(1884.0, 40.0, 1.2, 1000.0),
                ShapeItem::fill(hud),
            ]),
            group(vec![
                rect_item(1820.0, 1038.0, 34.0, 12.0),
                ShapeItem::fill(ink),
            ]),
            group(vec![
                rect_item(940.0, 1046.0, 22.0, 2.0),
                ShapeItem::fill(col("#333333")),
            ]),
        ],
    ));
    hud_text(&mut sc, fonts, "!", 1872.0, 34.0, INK);
    hud_text(&mut sc, fonts, "✱ ∷", 22.0, 1050.0, INK);
    hud_text(&mut sc, fonts, "↖", 1862.0, 1049.0, INK);
    let mut out = vec![sc.into_comp("D", "#C8C8CC")];
    out.extend(inner);
    out
}

/// `buildEnd` : carte titre. L'opacité de sortie est sur le calque de la scène.
pub fn build_end(fonts: &mut Fonts, gb0: f64, end: f64) -> Vec<Composition> {
    let mut sc = Scene::new(gb0, end);
    sc.root(solid("fond", "#1C1B1F"));
    let (mut l, _) = T::new("NIGHT DANCER", W / 2.0, 470.0, 74.0, MIN)
        .color(col("#ECECEE"))
        .ls(0.32)
        .center()
        .layer(fonts);
    animate(
        &mut l,
        preset(&format!(
            "Rise(start_beats: 0.15, stagger_beats: 0.045, duration_beats: 1.2, distance: {:?}, blur: 10.0, skew: 0.0, fade: 2.5)",
            10.0 / 74.0
        )),
    );
    sc.root(l);
    let (mut l, tb) = T::mk(
        "imase — motion edit",
        W / 2.0,
        600.0,
        18.0,
        INTER,
        "#8a8a92",
    )
    .ls(0.3)
    .center()
    .layer(fonts);
    pop_text(&mut l, &tb, 0.9, 1.0, Pop::Fade);
    sc.root(l);
    let b = Bx::new(880.0, 578.0, 160.0, 1.0);
    let mut l = div("filet", b, col("#555555"), false);
    pop_box(&mut l, &b, 0.7, 1.2, Pop::Sx);
    sc.root(l);
    vec![sc.into_comp("FIN", "#1C1B1F")]
}
