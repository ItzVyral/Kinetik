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

/// Lottie : structure lisible (calques, précomps, texte en formes) et clés simplifiées.
#[test]
fn lottie_export() {
    let dir = std::env::temp_dir().join(format!("kinetik-lottie-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("anim.json");
    let project = dir.join("texte.kinetik");
    std::fs::write(
        &project,
        r##"(version: 1, comps: { "main": (
            name: "texte", size: (480, 200), fps: (30, 1), duration: 2.0, bg: "#EFEEF1",
            layers: [(
                name: "titre",
                kind: Text((
                    text: "KINETIK", font: "Inter", size: 80.0, fill: "#121214",
                    animators: [Animator((
                        position: Animated([
                            (t: 0.0, v: (0.0, 60.0), ease_out: Named(OutExpo)),
                            (t: 1.0, v: (0.0, 0.0)),
                        ]),
                        opacity: Animated([(t: 0.0, v: 0.0), (t: 0.5, v: 100.0)]),
                    ))],
                )),
                transform: (position: (40.0, 130.0)),
            )],
        )})"##,
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
        .arg("render")
        .arg(&project)
        .arg("--no-system-fonts")
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(doc["v"], "5.12.1");
    assert_eq!(doc["fr"], 30.0);
    let layers = doc["layers"].as_array().unwrap();
    // Texte → calque de forme : un groupe par caractère, chacun avec des contours et un transform.
    let text = layers.iter().find(|l| l["ty"] == 4).unwrap();
    let chars = text["shapes"][0]["it"].as_array().unwrap();
    assert!(chars.len() >= 3, "{}", chars.len());
    let first = chars[0]["it"].as_array().unwrap();
    assert!(first.iter().any(|i| i["ty"] == "sh"));
    assert_eq!(first.last().unwrap()["ty"], "tr");
    // Les clés échantillonnées sont simplifiées : bien moins qu'une par image.
    let mut keys = 0;
    let mut animated = 0;
    for c in chars {
        if let Some(tr) = c["it"].as_array().and_then(|it| it.last()) {
            for p in ["p", "s", "r", "o"] {
                if tr[p]["a"] == 1 {
                    animated += 1;
                    keys += tr[p]["k"].as_array().unwrap().len();
                }
            }
        }
    }
    assert!(animated > 0);
    let frames = doc["op"].as_f64().unwrap() as usize;
    assert!(
        keys < animated * frames / 2,
        "{keys} clés pour {animated} propriétés"
    );
    // Fond de la comp ajouté en solide sous tout le reste.
    assert_eq!(layers.last().unwrap()["ty"], 1);
    std::fs::remove_dir_all(&dir).unwrap();
}
