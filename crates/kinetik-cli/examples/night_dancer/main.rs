//! Générateur de `examples/night-dancer.kinetik` : traduction de
//! `reference/night-dancer-motion.js` (mêmes positions, temps en beats, easings, textes).
//!
//! ```text
//! cargo run -p kinetik-cli --example night_dancer [-- sortie.kinetik]
//! ```
//!
//! Les mouvements procéduraux de la référence (pulsation sur les temps, oscillations, dérive
//! repliée des formes floues) sont des keyframes : courbes nommées quand la référence en a,
//! sinon échantillonnées aux images (30 i/s) puis simplifiées. La scène D (3D) n'a ici que ses
//! éléments à l'écran : le reste vient avec la phase 7.

mod common;
mod gfx;
mod kit;
mod scene_a;
mod scene_b;
mod scene_d3;
mod scene_other;

use kinetik_core::{
    Asset, CompAudio, Composition, DVec2, Effect, FrameRate, Layer, LayerKind, Project,
};
use kit::*;

/// Scènes : (id, début, fin, décalage du temps local) en beats.
const SCENES: [(&str, f64, f64, f64); 7] = [
    ("A", 0.0, 9.25, 0.0),
    ("B", 9.25, 16.5, 0.0),
    ("C", 16.5, 18.0, 0.0),
    ("D", 18.0, 21.75, 0.0),
    ("B'", 21.75, 29.0, 0.0),
    ("A'", 29.0, 36.0, -1.0),
    ("FIN", 36.0, 40.0, 0.0),
];
const TOTAL_BEATS: f64 = 40.0;
const CUTS: [f64; 5] = [9.25, 16.5, 18.0, 21.75, 29.0];

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "examples/night-dancer.kinetik".into());
    let mut fonts = Fonts::new();
    let mut project = Project::new();
    let mut comps: Vec<Composition> = Vec::new();
    let mut stage: Vec<Layer> = Vec::new();
    for (id, from, to, lt_off) in SCENES {
        let gb0 = from + lt_off;
        let end = to - gb0;
        comps.extend(match id {
            "A" => scene_a::build(&mut fonts, id, 101, [6.75, 7.25, 7.75, 8.25], 0.0, gb0, end),
            "A'" => scene_a::build(&mut fonts, id, 501, [6.25, 6.75, 7.25, 7.5], -0.5, gb0, end),
            "B" => scene_b::build(&mut fonts, id, 0, 201, gb0, end),
            "B'" => scene_b::build(&mut fonts, id, 1, 401, gb0, end),
            "C" => scene_other::build_c(&mut fonts, gb0, end),
            "D" => scene_other::build_d(&mut fonts, gb0, end),
            _ => scene_other::build_end(&mut fonts, gb0, end),
        });
        let mut l = Layer::new(format!("scène {id}"), LayerKind::Comp(id.to_owned()));
        l.start_beats = Some(gb0);
        l.in_beats = Some(from);
        l.out_beats = Some(to);
        match id {
            // Sortie floue de A' : flou inCubic jusqu'à 40 px et zoom de 8 % (beat 35,55 → 36).
            "A'" => {
                let (a, b) = (35.55 - gb0, 36.0 - gb0);
                l.effects
                    .push(blur(kf(&[(a, 0.0, E::Linear), (b, 40.0, E::InCubic)])));
                l.transform.anchor = v(W / 2.0, H / 2.0).into();
                l.transform.position = v(W / 2.0, H / 2.0).into();
                l.transform.scale = kf(&[(a, s2(100.0), E::Linear), (b, s2(108.0), E::InCubic)]);
            }
            "FIN" => {
                l.transform.opacity = kf(&[(3.2, 100.0, E::Linear), (4.0, 0.0, E::InCubic)]);
            }
            _ => {}
        }
        stage.push(l);
    }

    // Éclairs blancs aux coupes franches : (1 − d / 0,35) × 55 %.
    let mut flash = solid("éclair", "#FFFFFF");
    let mut keys = vec![(0.0, 0.0, E::Linear)];
    for c in CUTS {
        keys.push((c - 1e-4, 0.0, E::Linear));
        keys.push((c, 55.0, E::Linear));
        keys.push((c + 0.35, 0.0, E::Linear));
    }
    flash.transform.opacity = kf(&keys);
    stage.push(flash);

    // Grain : feTurbulence fractalNoise 0,9 × 2 octaves, tuile 240 px, produit à 5 %, décalé
    // tous les 1/15 de temps.
    let mut grain = solid("grain", "#000000");
    let offsets: Vec<(f64, DVec2)> = (0..(TOTAL_BEATS * 15.0) as i64)
        .map(|n| {
            (
                n as f64 / 15.0,
                v(((n * 73) % 240) as f64, ((n * 37) % 240) as f64),
            )
        })
        .collect();
    grain.effects.push(Effect::Turbulence {
        base_frequency: 0.9,
        octaves: 2,
        seed: 0,
        fractal: true,
        tile: Some((240, 240)),
        offset: steps(&offsets),
    });
    grain.transform.opacity = 5.0.into();
    grain.blend = kinetik_core::BlendMode::Multiply;
    stage.push(grain);

    let mut main = Composition::new(
        "NIGHT DANCER",
        (W as u32, H as u32),
        FrameRate(30, 1),
        TOTAL_BEATS * 60.0 / BPM,
    );
    main.bg = col(BG);
    main.tempo = Some(tempo());
    // Motion blur de la référence : 4 sous-images sur 270°, centrées, sur tous les calques.
    main.motion_blur = kinetik_core::MotionBlur {
        enabled: true,
        shutter_angle: SHUTTER_ANGLE,
        shutter_phase: -SHUTTER_ANGLE / 2.0,
        samples: SHUTTER_SAMPLES,
        adaptive: false,
    };
    main.audio = Some(CompAudio {
        asset: "musique".into(),
        start_in_file: 0.0,
        fade_in: 0.02,
        fade_out: 1.6,
    });
    main.layers = stage.into_iter().rev().collect();
    project.assets.insert(
        "musique".into(),
        Asset {
            // Extrait audio de la référence (non versionné) : à placer à côté du projet.
            path: "night-dancer.m4a".into(),
            sha256: None,
            size: None,
            ..Default::default()
        },
    );
    project.comps.insert("main".into(), main);
    for c in comps {
        project.comps.insert(c.name.clone(), c);
    }
    for c in project.comps.values_mut() {
        for l in &mut c.layers {
            l.switches.motion_blur = true;
        }
    }
    let n: usize = project.comps.values().map(|c| c.layers.len()).sum();
    match kinetik_io::save_project(&out, &project) {
        Ok(()) => println!("{out} : {} comps, {n} calques", project.comps.len()),
        Err(e) => {
            eprintln!("{out} : {e}");
            std::process::exit(1);
        }
    }
}
