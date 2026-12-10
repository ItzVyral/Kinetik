//! Enveloppes audio liées aux propriétés (phase 9) : une expression `audio.amp("low")` fait
//! grossir un cercle sur les coups de grosse caisse d'une musique, rendue par le vrai binaire.
#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use kinetik_export::read_png;
use std::path::Path;
use std::process::Command;

fn wav(path: &Path, rate: u32, samples: &[i16]) {
    let data: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut out = Vec::new();
    for c in [
        &b"RIFF"[..],
        &(36 + data.len() as u32).to_le_bytes(),
        b"WAVEfmt ",
        &16u32.to_le_bytes(),
        &1u16.to_le_bytes(),
        &1u16.to_le_bytes(),
        &rate.to_le_bytes(),
        &(rate * 2).to_le_bytes(),
        &2u16.to_le_bytes(),
        &16u16.to_le_bytes(),
        b"data",
        &(data.len() as u32).to_le_bytes(),
        &data,
    ] {
        out.extend_from_slice(c);
    }
    std::fs::write(path, out).unwrap();
}

/// Pixels clairs d'une image rendue.
fn bright(path: &Path) -> usize {
    let img = read_png(path).unwrap();
    img.pixels.chunks(4).filter(|p| p[0] > 128).count()
}

#[test]
fn bass_envelope_drives_scale() {
    let dir = std::env::temp_dir().join(format!("kinetik-audio-link-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Grosse caisse : salve à 55 Hz amortie à 0,5 s et 1,5 s ; silence ailleurs.
    let rate = 44_100u32;
    let mut s = vec![0i16; rate as usize * 3];
    for start in [0.5, 1.5] {
        let i0 = (start * f64::from(rate)) as usize;
        for (j, x) in s[i0..i0 + 13_230].iter_mut().enumerate() {
            let t = j as f64 / f64::from(rate);
            *x = ((std::f64::consts::TAU * 55.0 * t).sin() * (-t * 12.0).exp() * 30_000.0) as i16;
        }
    }
    wav(&dir.join("kick.wav"), rate, &s);
    let project = dir.join("lien.kinetik");
    std::fs::write(
        &project,
        r##"(
  version: 1,
  assets: { "kick": (path: "kick.wav") },
  comps: {
    "main": (
      name: "Lien audio",
      size: (200, 200),
      fps: (30, 1),
      duration: 3.0,
      bg: "#000000",
      audio: (asset: "kick", start_in_file: 0.0),
      layers: [
        (
          name: "cercle",
          kind: Shape((groups: [(items: [Ellipse(size: (100.0, 100.0)), Fill(color: "#FFFFFF")])])),
          transform: (position: (100.0, 100.0)),
          expressions: {"transform.scale": "s = 40 + 140*audio.amp(\"low\"); [s, s]"},
        ),
      ],
    ),
  },
)"##,
    )
    .unwrap();
    let render = |t: f64, name: &str| {
        let out = dir.join(name);
        let o = Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
            .arg("render")
            .arg(&project)
            .args(["--no-system-fonts", "--frame", &t.to_string(), "-o"])
            .arg(&out)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(
            !String::from_utf8_lossy(&o.stderr).contains("expression"),
            "{}",
            String::from_utf8_lossy(&o.stderr)
        );
        bright(&out)
    };
    let kick = render(0.52, "coup.png");
    let silence = render(1.1, "silence.png");
    let second = render(1.52, "coup2.png");
    // Cercle de 40 % (≈ 1 250 px) au silence, bien plus grand sur les coups.
    assert!(silence < 1_600, "silence : {silence}");
    assert!(kick > 4 * silence, "coup {kick} / silence {silence}");
    assert!(second > 4 * silence, "second coup {second}");
}
