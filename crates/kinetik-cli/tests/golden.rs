//! Golden tests : `kinetik-cli render --frame` sur des projets de `tests/golden/` (et
//! `examples/`), comparés aux PNG de référence de `tests/golden/expected/`.
//!
//! - Régénérer les références après un changement visuel **voulu** :
//!   `KINETIK_BLESS=1 cargo test -p kinetik-cli --test golden`, puis inspecter les images.
//! - En cas d'échec, l'image obtenue est écrite dans `target/golden-diff/`.

#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use kinetik_export::read_png;
use kinetik_render::{max_abs_diff, ssim};
use std::path::{Path, PathBuf};
use std::process::Command;

/// SSIM minimal : attrape une dérive diffuse (couleurs, fusion, anti-aliasing partout).
const MIN_SSIM: f64 = 0.995;
/// Écart maximal par composante (0–255) : tolère l'arrondi d'un pilote GPU à l'autre, mais un
/// changement de géométrie local (trait décalé d'un pixel : écart ≈ 230, alors que le SSIM d'une
/// grande image reste ≈ 0,999) échoue.
const MAX_DIFF: u8 = 3;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn golden(name: &str, project: &str, t: f64) {
    let root = root();
    let expected = root
        .join("tests/golden/expected")
        .join(format!("{name}.png"));
    let out_dir = root.join("target/golden-diff");
    std::fs::create_dir_all(&out_dir).unwrap();
    let actual = out_dir.join(format!("{name}.png"));

    let status = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
        .arg("render")
        .arg(root.join(project))
        .args([
            "--no-system-fonts",
            "--strict-glyphs",
            "--frame",
            &t.to_string(),
            "-o",
        ])
        .arg(&actual)
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "{name} : kinetik-cli a échoué");

    if std::env::var_os("KINETIK_BLESS").is_some() {
        std::fs::copy(&actual, &expected).unwrap();
        std::fs::remove_file(&actual).unwrap();
        return;
    }
    let want = read_png(&expected)
        .unwrap_or_else(|e| panic!("{name} : référence absente ({e}) ; KINETIK_BLESS=1"));
    let got = read_png(&actual).unwrap();
    let diff = max_abs_diff(&want, &got).unwrap_or_else(|| panic!("{name} : tailles différentes"));
    let s = ssim(&want, &got).unwrap();
    assert!(
        s >= MIN_SSIM && diff <= MAX_DIFF,
        "{name} : SSIM {s:.5} (min {MIN_SSIM}), écart max {diff} (max {MAX_DIFF}) ; image obtenue : {}",
        actual.display()
    );
    std::fs::remove_file(&actual).unwrap();
}

#[test]
fn zigzag_trim_0() {
    golden("zigzag-trim-0", "examples/zigzag.kinetik", 0.5);
}

/// Critère d'acceptation de la phase 2 : l'image à 50 % de l'exemple zigzag.
#[test]
fn zigzag_trim_50() {
    golden("zigzag-trim-50", "examples/zigzag.kinetik", 1.5);
}

#[test]
fn zigzag_trim_100() {
    golden("zigzag-trim-100", "examples/zigzag.kinetik", 2.5);
}

#[test]
fn rects() {
    golden("rects", "tests/golden/rects.kinetik", 0.0);
}

/// Rotation animée avec easing (influence 80 %) : rendue en cours d'animation.
#[test]
fn stars() {
    golden("stars", "tests/golden/stars.kinetik", 0.4);
}

#[test]
fn dashes() {
    golden("dashes", "tests/golden/dashes.kinetik", 0.0);
}

#[test]
fn gradient_linear() {
    golden(
        "gradient-linear",
        "tests/golden/gradient-linear.kinetik",
        0.0,
    );
}

#[test]
fn gradient_radial() {
    golden(
        "gradient-radial",
        "tests/golden/gradient-radial.kinetik",
        0.0,
    );
}

#[test]
fn trims() {
    golden("trims", "tests/golden/trims.kinetik", 0.0);
}

#[test]
fn groups() {
    golden("groups", "tests/golden/groups.kinetik", 0.0);
}

/// Masques (`01-concepts-fondamentaux.md` §5) : Add animé à mi-course, Subtract, Intersect,
/// opacité et inversion.
#[test]
fn masks() {
    golden("masks", "tests/golden/masks.kinetik", 0.25);
}

/// Flou gaussien de calque (σ = 0,3 × blurriness) : deux axes, horizontal, après un masque, texte.
#[test]
fn blur() {
    golden("blur", "tests/golden/blur.kinetik", 0.0);
}

/// Grain (`feTurbulence` de la spécification Filter Effects) : tuile raccordée décalée en
/// produit à 5 %, motif opaque basse fréquence.
#[test]
fn grain() {
    golden("grain", "tests/golden/grain.kinetik", 0.0);
}

/// Calques 3D : caméra à deux nœuds, sol en perspective (grille, dégradé radial exact par
/// pixel), cartes debout triées en profondeur, titre 2D par-dessus.
#[test]
fn three_d() {
    golden("3d", "tests/golden/3d.kinetik", 0.0);
}

/// Motion blur AE (180°, −90°, 16 échantillons, accumulation linéaire) : translation, rotation,
/// contenu d'une précomp ; un calque sans switch reste net.
#[test]
fn motion_blur() {
    golden("motion-blur", "tests/golden/motion-blur.kinetik", 0.2);
}

/// Modificateurs de formes (`04-shape-layers.md` §4) : Repeater (linéaire, rotatif), Offset
/// Paths, Round Corners, Zig Zag (anguleux, lisse), Pucker & Bloat, Twist, Wiggle Paths, Merge.
#[test]
fn modifiers() {
    golden("modifiers", "tests/golden/modifiers.kinetik", 0.5);
}

/// Masques avancés : contour progressif, inversion adoucie, expansion et contraction, modes
/// Lighten, Darken et Difference.
#[test]
fn masks_advanced() {
    golden("masks-advanced", "tests/golden/masks-advanced.kinetik", 0.0);
}

/// Caches de piste : alpha (texte), alpha inversé, luma et luma inversé (cache désigné), et
/// modes Stencil Alpha / Silhouette Alpha dans une précomp.
#[test]
fn mattes() {
    golden("mattes", "tests/golden/mattes.kinetik", 0.0);
}

/// Modes de fusion qui lisent l'arrière-plan (calculés sur le GPU) : Linear Burn, Linear
/// Dodge, Vivid Light, Linear Light, Pin Light, Hard Mix, Subtract, Divide, Darker / Lighter
/// Color, Dissolve.
#[test]
fn blend_modes() {
    golden("blend-modes", "tests/golden/blend-modes.kinetik", 0.0);
}

/// Effets (`01-concepts-fondamentaux.md` §6) : Directional Blur, Drop Shadow, Fill, Tint,
/// Gradient Ramp, Turbulent Displace, Linear et Radial Wipe, Echo, Glow (Gaussian Blur et Fractal
/// Noise : goldens `blur` et `grain`).
#[test]
fn effects() {
    golden("effects", "tests/golden/effects.kinetik", 0.5);
}

/// Import SVG (`kinetik-cli import-svg`) : arcs, dégradés linéaire et radial (unités de la
/// boîte), tirets, groupe transformé et translucide, quadratiques, règle pair-impair.
#[test]
fn svg_import() {
    let root = root();
    let out = root.join("target/golden-diff");
    std::fs::create_dir_all(&out).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
        .args(["import-svg"])
        .arg(root.join("tests/golden/svg/badge.svg"))
        .arg("-o")
        .arg(out.join("svg-import.kinetik"))
        .args(["--bg", "#EFEEF1"])
        .status()
        .unwrap();
    assert!(status.success());
    golden("svg-import", "target/golden-diff/svg-import.kinetik", 0.0);
}

/// La référence complète (`examples/night-dancer.kinetik`), scène A à 1 s : précomps, caméra à
/// nulls, motion blur à 4 sous-images, flous, grain. Garde-fou de bout en bout (une scène trop
/// lourde pour Vello sort vide sans erreur).
#[test]
fn night_dancer() {
    golden("night-dancer", "examples/night-dancer.kinetik", 1.0);
}

/// Expressions (`07-expressions.md`) : tableau + tableau, liaison à un nul, `onBeat`,
/// `wiggle`, `linear`, `loopOut("pingpong")`, contrôle Slider.
#[test]
fn expressions() {
    golden("expressions", "tests/golden/expressions.kinetik", 0.8);
}

#[test]
fn layers() {
    golden("layers", "tests/golden/layers.kinetik", 0.0);
}

/// Métrage : image exacte au temps du calque (mire ffmpeg, compteur d'images incrusté),
/// décalage `start`, transform et opacité.
#[test]
fn footage() {
    golden("footage", "tests/golden/footage.kinetik", 0.5);
}

#[test]
fn text_suki_shippori_mincho() {
    golden("text-suki", "tests/golden/text-suki.kinetik", 0.0);
}

#[test]
fn text_nee_dela_gothic() {
    golden("text-nee", "tests/golden/text-nee.kinetik", 0.0);
}

#[test]
fn text_zutto_outline_gradient() {
    golden("text-zutto", "tests/golden/text-zutto.kinetik", 0.0);
}

#[test]
fn text_vertical() {
    golden("text-vertical", "tests/golden/text-vertical.kinetik", 0.0);
}

// Presets de texte (examples/presets) à un instant en cours d'animation.

#[test]
fn preset_rise() {
    golden("preset-rise", "examples/presets/rise.kinetik", 0.55);
}

#[test]
fn preset_pop() {
    golden("preset-pop", "examples/presets/pop.kinetik", 0.55);
}

#[test]
fn preset_slide() {
    golden("preset-slide", "examples/presets/slide.kinetik", 0.55);
}

#[test]
fn preset_glitch() {
    golden("preset-glitch", "examples/presets/glitch.kinetik", 0.55);
}

#[test]
fn preset_typewriter() {
    golden(
        "preset-typewriter",
        "examples/presets/typewriter.kinetik",
        0.9,
    );
}

#[test]
fn preset_decode() {
    golden("preset-decode", "examples/presets/decode.kinetik", 0.55);
}

#[test]
fn preset_color_flicker() {
    golden(
        "preset-color-flicker",
        "examples/presets/color-flicker.kinetik",
        0.55,
    );
}

#[test]
fn preset_fill_wipe() {
    golden(
        "preset-fill-wipe",
        "examples/presets/fill-wipe.kinetik",
        0.55,
    );
}

#[test]
fn preset_block_reveal() {
    golden(
        "preset-block-reveal",
        "examples/presets/block-reveal.kinetik",
        0.77,
    );
}

#[test]
fn preset_wave() {
    golden("preset-wave", "examples/presets/wave.kinetik", 3.5);
}

#[test]
fn preset_kinetic_hit() {
    golden(
        "preset-kinetic-hit",
        "examples/presets/kinetic-hit.kinetik",
        0.82,
    );
}

/// Assistant en 9:16 (vidéo promo, Reels) : héros sur toute la largeur, soutiens empilés,
/// décors en bas. Le projet est généré à chaque fois (l'assistant fait partie du rendu testé).
#[test]
fn assistant_portrait() {
    let root = root();
    let dir = root.join("target/golden-portrait");
    std::fs::create_dir_all(&dir).unwrap();
    let lyrics = dir.join("paroles.txt");
    std::fs::write(&lyrics, "KINETIK\nTYPE ON THE BEAT\n音に合わせて\n").unwrap();
    let project = dir.join("portrait.kinetik");
    let status = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
        .arg("assistant")
        .arg("--lyrics")
        .arg(&lyrics)
        .args([
            "--template",
            "editorial-night",
            "--seconds",
            "8",
            "--bpm",
            "120",
        ])
        .args(["--size", "1080x1920", "--title", "KINETIK", "-o"])
        .arg(&project)
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    golden("assistant-portrait", project.to_str().unwrap(), 3.4);
}

/// Calque d'effets (Adjustment Layer d'AE) : flou et teinte sur tout ce qui est dessous, à
/// travers son masque et à son opacité ; le calque au-dessus reste net.
#[test]
fn adjustment_layer() {
    golden("adjustment", "tests/golden/adjustment.kinetik", 0.0);
}

/// Sans effet, un calque d'effets ne change aucun pixel.
#[test]
fn adjustment_layer_without_effects_is_neutral() {
    let root = root();
    let dir = root.join("target/golden-adjustment");
    std::fs::create_dir_all(&dir).unwrap();
    let src = std::fs::read_to_string(root.join("tests/golden/adjustment.kinetik")).unwrap();
    let start = src.find("          effects: [").unwrap();
    let end = start + src[start..].find("          ],\n").unwrap() + "          ],\n".len();
    let neutral = format!("{}{}", &src[..start], &src[end..]);
    let without = src.replace(
        &src[src
            .find("        (\n          name: \"calque d'effets\"")
            .unwrap()..src.find("        (\n          name: \"texte\"").unwrap()],
        "",
    );
    let mut images = Vec::new();
    for (name, text) in [("neutre", neutral), ("sans", without)] {
        let project = dir.join(format!("{name}.kinetik"));
        std::fs::write(&project, text).unwrap();
        let out = dir.join(format!("{name}.png"));
        let status = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
            .arg("render")
            .arg(&project)
            .args(["--no-system-fonts", "--frame", "0", "-o"])
            .arg(&out)
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "{name}");
        images.push(read_png(&out).unwrap());
    }
    assert_eq!(max_abs_diff(&images[0], &images[1]), Some(0));
}

/// Remappage temporel d'un métrage (mire à 12 i/s) : à 0,6 s de calque, le ralenti ×0,25 est à
/// 0,15 s du média (image 1, 0,083 s) et l'arrêt sur image à 0,3 s (image 3, 0,250 s).
#[test]
fn time_remap() {
    golden("time-remap", "tests/golden/time-remap.kinetik", 0.6);
}

/// Fusion d'images (06 §5) d'un panoramique animé « en 2 » (un dessin pour deux images à
/// 12 i/s) ralenti ×0,25 : à 1 s, le média est à 0,25 s, au milieu de deux dessins. En haut
/// sans fusion (dessin tenu), au milieu le mélange (deux images en fondu), en bas le mouvement
/// des pixels (image intermédiaire nette).
#[test]
fn frame_blend() {
    golden("frame-blend", "tests/golden/frame-blend.kinetik", 1.0);
}

/// Correction colorimétrique (`09-couleur.md`) sur une mire (dégradé de gris, pastilles) :
/// original, niveaux, courbes, exposition, teinte/saturation, luminosité/contraste.
#[test]
fn color_correction() {
    golden(
        "color-correction",
        "tests/golden/color-correction.kinetik",
        0.0,
    );
}

/// Glow d'AE face au Deep Glow (six rayons doublés, teinté ; 06 §6), aberration chromatique
/// directionnelle et radiale (06 §7).
#[test]
fn glow_and_rgb_split() {
    golden("glow-rgb", "tests/golden/glow-rgb.kinetik", 0.0);
}

/// Secousse caméra calée sur le temps (nul parent, expressions `onBeat` et `noise`) : 0,03 s
/// après le temps 2, le titre est décalé, tourné et zoomé par rapport à son contour au repos.
#[test]
fn beat_shake() {
    golden("shake", "tests/golden/shake.kinetik", 1.03);
}

/// Particules (`docs/engine/particules.md`) : pétales en rafale sur chaque grosse caisse
/// (0,5 et 1 s), étincelles nées des contours d'un texte, gravité, turbulence ; à 1,15 s.
#[test]
fn particles() {
    golden("particles", "tests/golden/particles.kinetik", 1.15);
}
