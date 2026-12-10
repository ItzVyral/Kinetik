//! Phase 10 : formats d'export de `kinetik-cli render` (séquence PNG 16 bits, fond transparent,
//! ProRes 4444, WebM VP9, GIF).
#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn render(out: &Path, extra: &[&str]) {
    let o = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
        .arg("render")
        .arg(root().join("tests/golden/dashes.kinetik"))
        .arg("--no-system-fonts")
        .args(extra)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn probe(path: &Path) -> String {
    let o = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-count_frames"])
        .args(["-show_entries", "stream=codec_name,pix_fmt,nb_read_frames"])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8(o.stdout).unwrap().trim().to_owned()
}

#[test]
fn png16_sequence_with_alpha() {
    let dir = std::env::temp_dir().join(format!("kinetik-seq-{}", std::process::id()));
    render(&dir.join("img_###.png"), &["--depth", "16", "--alpha"]);
    let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(files.len(), 60);
    let decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(dir.join("img_059.png")).unwrap(),
    ));
    let reader = decoder.read_info().unwrap();
    let info = reader.info();
    assert_eq!(info.bit_depth, png::BitDepth::Sixteen);
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!((info.width, info.height), (240, 160));
    // Fond transparent : le coin est vide.
    let mut reader = reader;
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut buf).unwrap();
    assert_eq!(&buf[6..8], &[0, 0]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn video_formats_by_extension() {
    let dir = std::env::temp_dir().join(format!("kinetik-fmt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (ext, alpha, want) in [
        ("mov", true, "prores,yuva444p12le,60"),
        ("webm", true, "vp9,yuv420p,60"),
        ("gif", false, "gif,bgra,60"),
    ] {
        let out = dir.join(format!("x.{ext}"));
        render(&out, if alpha { &["--alpha"] } else { &[] });
        assert_eq!(probe(&out), want, "{ext}");
    }
    // H.264 n'a pas d'alpha : refus explicite plutôt qu'un fond noir silencieux.
    let o = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
        .arg("render")
        .arg(root().join("tests/golden/dashes.kinetik"))
        .args(["--alpha", "-o"])
        .arg(dir.join("x.mp4"))
        .output()
        .unwrap();
    assert!(!o.status.success());
    std::fs::remove_dir_all(&dir).unwrap();
}
