//! Acceptation phase 4 de bout en bout : projet calé sur une piste de clics, export MP4 avec
//! audio, puis `sync-report` → pic dominant en phase 0 ; l'audio exporté reste sur la grille.
#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
}

#[test]
fn export_with_audio_is_on_the_beat() {
    let dir = std::env::temp_dir().join(format!("kinetik-sync-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Tics à 120 BPM, le premier à 0,25 s du fichier.
    let rate = 44_100u32;
    let mut s = vec![0i16; rate as usize * 6];
    for k in 0..11 {
        let i0 = ((0.25 + f64::from(k) * 0.5) * f64::from(rate)) as usize;
        // Salve à 1 kHz amortie (un « tic » que l'AAC conserve).
        for (j, x) in s[i0..i0 + 2205].iter_mut().enumerate() {
            let t = j as f64 / f64::from(rate);
            *x = ((std::f64::consts::TAU * 1000.0 * t).sin() * (-t * 60.0).exp() * 28_000.0) as i16;
        }
    }
    let data: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut wav = Vec::new();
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
        wav.extend_from_slice(c);
    }
    std::fs::write(dir.join("clics.wav"), wav).unwrap();
    let project = dir.join("sync.kinetik");
    std::fs::write(
        &project,
        r##"(
  version: 1,
  assets: { "clics": (path: "clics.wav") },
  comps: {
    "main": (
      name: "Synchro",
      size: (320, 180),
      fps: (30, 1),
      duration: 4.0,
      bg: "#EFEEF1",
      tempo: (bpm: 120.0),
      audio: (asset: "clics", start_in_file: 0.25),
      layers: [
        (name: "hit", kind: Text((text: "HIT", font: "Inter", weight: 900.0, size: 90.0, align: Center, fill: "#111113",
            animators: [Preset(KineticHit(intensity: 0.3))])),
          transform: (position: (160.0, 120.0))),
      ],
    ),
  },
)"##,
    )
    .unwrap();
    let video = dir.join("sync.mp4");
    let st = cli()
        .args(["render", "--no-system-fonts"])
        .arg(&project)
        .arg("-o")
        .arg(&video)
        .status()
        .unwrap();
    assert!(st.success());

    let out = cli()
        .arg("sync-report")
        .arg(&video)
        .arg("--project")
        .arg(&project)
        .output()
        .unwrap();
    let report = String::from_utf8(out.stdout).unwrap();
    assert!(report.contains("pic dominant : phase 0.000"), "{report}");

    // L'audio exporté : tics sur les temps de la vidéo (0, 0,5, 1…), à 5 ms près (PLAN : < 10 ms).
    let out = cli()
        .arg("analyze")
        .arg(&video)
        .arg("--beats")
        .output()
        .unwrap();
    let txt = String::from_utf8(out.stdout).unwrap();
    assert!(
        txt.contains("tempo : 120.0") || txt.contains("tempo : 119.9"),
        "{txt}"
    );
    let first: f64 = txt
        .lines()
        .find_map(|l| l.strip_prefix("premier temps : "))
        .and_then(|l| l.split(' ').next())
        .unwrap()
        .parse()
        .unwrap();
    let phase = (first / 0.5).fract();
    assert!(
        phase < 0.01 || phase > 0.99,
        "premier temps de l'audio exporté à {first} s"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
