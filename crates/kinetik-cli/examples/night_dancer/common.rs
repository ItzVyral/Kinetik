//! `sprinkle` (décorations quantifiées) et `driftLayer` (billets flous qui dérivent).

use crate::gfx;
use crate::kit::*;
use kinetik_anim::Rng;
use kinetik_core::{Composition, Layer, LayerKind, ShapeItem};

const CAPS: [&str; 8] = [
    "no.07",
    "night / 夜",
    "2026/12",
    "acoustic",
    "— 117 bpm",
    "side A",
    "tokyo",
    "dance floor",
];

/// `sprinkle(world, anims, seed, area, t0, t1, n)` : points, tirets, flèches, mini-légendes qui
/// « pop » sur des quarts de temps, avec une oscillation de rotation.
#[allow(clippy::too_many_arguments)]
pub fn sprinkle(
    sc: &mut Scene,
    fonts: &mut Fonts,
    seed: i64,
    area: [f64; 4],
    t0: f64,
    t1: f64,
    n: usize,
) {
    let mut r = Rng::new(seed);
    for i in 0..n {
        let x = area[0] + r.next_f64() * (area[2] - area[0]);
        let y = area[1] + r.next_f64() * (area[3] - area[1]);
        let k = (r.next_f64() * 7.0).floor() as u32;
        let at = ((t0 + r.next_f64() * (t1 - t0)) * 4.0).round() / 4.0;
        let name = format!("sprinkle {seed}.{i}");
        let mut l: Layer = match k {
            0 => {
                let b = Bx::new(x, y, 26.0, 8.0);
                let mut l = shape_layer(
                    &name,
                    b,
                    vec![
                        group(vec![
                            ellipse_item(4.0, 4.0, 3.4, 3.4),
                            ShapeItem::fill(col(INK)),
                        ]),
                        group(vec![
                            ellipse_item(16.0, 4.0, 3.4, 3.4),
                            ShapeItem::fill(col(OR)),
                        ]),
                    ],
                );
                pop_box(&mut l, &b, at, 0.45, Pop::Scale);
                l
            }
            1 => {
                let b = Bx::new(x, y, 18.0 + r.next_f64() * 22.0, 4.0);
                let mut l = div(&name, b, col(OR), false);
                pop_box(&mut l, &b, at, 0.45, Pop::Scale);
                l
            }
            2 => {
                // La rotation CSS de départ est écrasée par `tf` dans la référence.
                let _ = r.next_f64();
                let b = Bx::new(x, y, 20.0, 20.0);
                let mut l = shape_layer(&name, b, gfx::arrow(20.0, col(INK), 2.0));
                pop_box(&mut l, &b, at, 0.45, Pop::Scale);
                l
            }
            3 => {
                let cap = CAPS[(r.next_f64() * CAPS.len() as f64).floor() as usize % CAPS.len()];
                let t = T::mk(cap, x, y, 11.0, INTER, "#56565d").ls(0.04);
                let (mut l, tb) = t.layer(fonts);
                tb.pivot(&mut l, 0.5, 0.5);
                pop_text(&mut l, &tb, at, 0.45, Pop::Scale);
                l
            }
            4 => {
                let b = Bx::new(x, y, 6.0, 6.0);
                let mut l = div(&name, b, col(INK), true);
                pop_box(&mut l, &b, at, 0.45, Pop::Scale);
                l
            }
            5 => {
                let b = Bx::new(x, y, 13.0, 18.0);
                let mut l = shape_layer(&name, b, gfx::bars(col(INK)));
                pop_box(&mut l, &b, at, 0.45, Pop::Scale);
                l
            }
            _ => {
                let c = if r.next_f64() < 0.5 { OR } else { INK };
                let b = Bx::new(x, y, 9.0, 9.0);
                let mut l = div(&name, b, col(c), false);
                pop_box(&mut l, &b, at, 0.45, Pop::Scale);
                l
            }
        };
        // 6,28 et non 2π : valeur littérale de la référence (même phase).
        #[allow(clippy::approx_constant, reason = "littéral de la référence")]
        let wob = r.next_f64() * 6.28;
        l.transform.rotation = bake1(|lt| (lt * 0.8 + wob).sin() * 4.0, at, sc.end, sc.gb0, 0.02);
        sc.add(l);
    }
}

/// `driftLayer(parent, seed, n, op)` : précomp de billets flous qui dérivent vers la gauche
/// (repliés modulo la largeur), décalés par la caméra (`shift`). Renvoie la précomp et son
/// calque (opacité du conteneur).
pub fn drift(
    sc: &Scene,
    id: &str,
    seed: i64,
    n: usize,
    op: f64,
    shift: impl Fn(f64) -> f64,
) -> (Composition, Layer) {
    let mut r = Rng::new(seed);
    let mut inner = Scene::new(sc.gb0, sc.end);
    for i in 0..n {
        let w = 90.0 + r.next_f64() * 90.0;
        let h = w * 0.5;
        let x0 = r.next_f64() * W * 1.2 - 100.0;
        let y0 = r.next_f64() * H * 1.1 - 60.0;
        let sigma = 3.0 + r.next_f64() * 4.0;
        let rot = r.next_f64() * 360.0;
        let vr = (r.next_f64() - 0.5) * 10.0;
        let vx = -(8.0 + r.next_f64() * 18.0);
        let vy = (r.next_f64() - 0.5) * 8.0;
        let b = Bx::new(x0, y0, w, h);
        let mut l = shape_layer(
            &format!("billet flou {i}"),
            b,
            gfx::ticket(w, h, col("#C9C9CF"), None),
        );
        let span = W + 400.0;
        l.transform.position = bake(
            |lt| {
                let x = x0 + vx * lt + shift(lt);
                let x = ((x + 300.0) % span + span) % span - 300.0;
                v(x + w / 2.0, y0 + vy * lt + h / 2.0)
            },
            0.0,
            sc.end,
            sc.gb0,
            0.05,
        );
        l.transform.rotation = kf(&[
            (0.0, rot, E::Linear),
            (sc.end, rot + vr * sc.end, E::Linear),
        ]);
        l.effects.push(blur(sigma.into()));
        inner.root(l);
    }
    let comp = inner.into_comp(id, "#00000000");
    let mut l = Layer::new("formes floues", LayerKind::Comp(id.to_owned()));
    l.transform.opacity = (op * 100.0).into();
    (comp, l)
}
