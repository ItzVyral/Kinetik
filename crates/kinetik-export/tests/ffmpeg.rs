//! Encodage réel avec ffmpeg (dépendance système de Kinetik sur Arch), vérifié par ffprobe.

#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use kinetik_core::FrameRate;
use kinetik_export::{FfmpegEncoder, H264Settings};
use kinetik_render::Image;
use std::process::Command;

fn probe(path: &std::path::Path, entries: &str) -> String {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            entries,
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn encodes_a_readable_h264_mp4() {
    let path = std::env::temp_dir().join(format!("kinetik-ffmpeg-{}.mp4", std::process::id()));
    // Dimensions impaires : ffmpeg doit compléter à des dimensions paires.
    let (w, h) = (65, 47);
    let mut enc = FfmpegEncoder::spawn(&path, H264Settings::new(w, h, FrameRate::FPS_30)).unwrap();
    for i in 0..15u8 {
        let mut img = Image::new(w, h);
        for p in img.pixels.chunks_exact_mut(4) {
            p.copy_from_slice(&[i * 16, 115, 0, 255]);
        }
        enc.write_frame(&img).unwrap();
    }
    assert_eq!(enc.finish().unwrap(), 15);
    assert_eq!(
        probe(
            &path,
            "stream=codec_name,pix_fmt,width,height,nb_read_frames,color_space,color_transfer,color_primaries,color_range"
        ),
        "h264,66,48,yuv420p,tv,bt709,bt709,bt709,15"
    );
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn ffmpeg_errors_are_reported() {
    let enc = FfmpegEncoder::spawn(
        "/nonexistent/dir/out.mp4",
        H264Settings::new(4, 4, FrameRate::FPS_30),
    )
    .unwrap();
    let err = enc.finish().unwrap_err();
    assert!(err.to_string().contains("ffmpeg a échoué"), "{err}");
}
