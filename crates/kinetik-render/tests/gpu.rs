//! Tests sur le vrai GPU (Vulkan). Ils échouent si aucun GPU n'est disponible : Kinetik cible
//! une machine Arch avec un pilote Vulkan (cf. CLAUDE.md).

#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use kinetik_render::{Frame, GpuRenderer};
use vello::Scene;
use vello::kurbo::{Affine, Rect};
use vello::peniko::{Color, Fill};

#[test]
fn renders_and_reads_back_pixels() {
    let mut gpu = GpuRenderer::new().expect("GPU");
    let mut scene = Scene::new();
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(255, 115, 0, 255),
        None,
        &Rect::new(0.0, 0.0, 10.0, 8.0),
    );
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(18, 54, 255, 128),
        None,
        &Rect::new(10.0, 0.0, 20.0, 8.0),
    );
    let frame = Frame::from(scene);
    let img = gpu.render(&frame, 20, 8).expect("rendu");
    assert_eq!((img.width, img.height), (20, 8));
    assert_eq!(img.pixel(3, 3), Some([255, 115, 0, 255]));
    // Alpha droit après relecture : la couleur d'origine est retrouvée (±1).
    let p = img.pixel(15, 3).unwrap();
    assert_eq!(p[3], 128);
    for (got, want) in p[..3].iter().zip([18u8, 54, 255]) {
        assert!(got.abs_diff(want) <= 1, "{p:?}");
    }
    // Tailles successives différentes : la cible est recréée.
    let small = gpu.render(&frame, 4, 4).expect("rendu");
    assert_eq!(small.pixel(0, 0), Some([255, 115, 0, 255]));
}

#[test]
fn rendering_is_deterministic() {
    let mut gpu = GpuRenderer::new().expect("GPU");
    let mut scene = Scene::new();
    scene.fill(
        Fill::NonZero,
        Affine::rotate(0.3),
        Color::from_rgba8(17, 17, 19, 255),
        None,
        &Rect::new(5.3, 2.1, 40.7, 30.9),
    );
    let frame = Frame::from(scene);
    let a = gpu.render(&frame, 48, 40).unwrap();
    let b = gpu.render(&frame, 48, 40).unwrap();
    assert_eq!(a, b);
}
