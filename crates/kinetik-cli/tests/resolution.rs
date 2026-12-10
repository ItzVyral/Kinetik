//! Résolution réduite (Demie, Tiers, Quart d'AE) et rendu parallèle.
//!
//! - Un rendu en résolution réduite est la scène vectorielle mise à l'échelle : il doit ressembler
//!   au rendu plein réduit par moyenne de blocs (pas de décalage, flous et effets à l'échelle).
//! - Le rendu sur plusieurs fils est une fonction pure du temps : octet pour octet identique au
//!   rendu sur un seul fil.

#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use kinetik_export::read_png;
use kinetik_render::ssim;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn render(project: &str, t: f64, resolution: &str, out: &Path) {
    let status = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
        .arg("render")
        .arg(root().join(project))
        .args(["--no-system-fonts", "--frame", &t.to_string()])
        .args(["--resolution", resolution, "-o"])
        .arg(out)
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "{project} ({resolution})");
}

#[test]
fn reduced_resolution_matches_downsampled_full() {
    let dir = root().join("target/resolution");
    std::fs::create_dir_all(&dir).unwrap();
    for (project, t, min) in [
        ("tests/golden/rects.kinetik", 0.5, 0.99),
        ("tests/golden/blur.kinetik", 0.5, 0.99),
        ("tests/golden/effects.kinetik", 0.5, 0.99),
        ("tests/golden/text-nee.kinetik", 1.0, 0.99),
        ("examples/night-dancer.kinetik", 5.0, 0.99),
    ] {
        let name = Path::new(project).file_stem().unwrap().to_string_lossy();
        let full = dir.join(format!("{name}-full.png"));
        render(project, t, "full", &full);
        let full = read_png(&full).unwrap();
        for (res, k) in [("half", 2), ("third", 3), ("quarter", 4)] {
            let path = dir.join(format!("{name}-{res}.png"));
            render(project, t, res, &path);
            let got = read_png(&path).unwrap();
            assert_eq!(
                (got.width, got.height),
                (full.width.div_ceil(k), full.height.div_ceil(k)),
                "{name} {res}"
            );
            let want = full.box_downsample(k);
            let s = ssim(&want, &got).unwrap();
            eprintln!("{name} {res} : SSIM {s:.4}");
            assert!(s >= min, "{name} {res} : SSIM {s:.4} < {min}");
        }
    }
}

#[test]
fn parallel_render_is_identical_to_serial() {
    let dir = root().join("target/parallel");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut outputs = Vec::new();
    for threads in ["1", "3"] {
        let sub = dir.join(threads);
        std::fs::create_dir_all(&sub).unwrap();
        let status = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
            .env("KINETIK_RENDER_THREADS", threads)
            .arg("render")
            .arg(root().join("tests/golden/expressions.kinetik"))
            .args(["--no-system-fonts", "-o"])
            .arg(sub.join("img_###.png"))
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "{threads} fils");
        let mut files: Vec<_> = std::fs::read_dir(&sub)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        outputs.push(files);
    }
    assert!(outputs[0].len() > 10);
    assert_eq!(outputs[0].len(), outputs[1].len());
    for (a, b) in outputs[0].iter().zip(&outputs[1]) {
        assert_eq!(
            std::fs::read(a).unwrap(),
            std::fs::read(b).unwrap(),
            "{} diffère",
            a.display()
        );
    }
}
