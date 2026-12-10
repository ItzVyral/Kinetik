//! Acceptation phase 9 : à partir d'une musique et de 4 lignes de paroles, l'assistant produit
//! un montage de 20 s dans le style Editorial Night, calé sur la grille, en bien moins de
//! 2 minutes ; chaque scène se rend et ses mots entrent sur les temps.
#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use kinetik_export::read_png;
use std::process::Command;
use std::time::{Duration, Instant};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_kinetik-cli"))
}

#[test]
fn lyrics_to_editorial_night_montage() {
    let dir = std::env::temp_dir().join(format!("kinetik-assistant-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // 40 s à 120 BPM : grosse caisse sur les temps 1 et 3, caisse claire sur 2 et 4.
    let rate = 44_100u32;
    let mut s = vec![0i16; rate as usize * 40];
    for k in 0..80 {
        let i0 = (f64::from(k) * 0.5 * f64::from(rate)) as usize;
        let snare = k % 2 == 1;
        for j in 0..6_000usize {
            let t = j as f64 / f64::from(rate);
            let x = if snare {
                (std::f64::consts::TAU * 2_200.0 * t).sin() * (-t * 45.0).exp() * 14_000.0
            } else {
                (std::f64::consts::TAU * 55.0 * t).sin() * (-t * 14.0).exp() * 26_000.0
            };
            if let Some(v) = s.get_mut(i0 + j) {
                *v = v.saturating_add(x as i16);
            }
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
    std::fs::write(dir.join("musique.wav"), wav).unwrap();
    std::fs::write(
        dir.join("paroles.txt"),
        "We dance all night\nunder the neon moon\nねえ、今夜\nnever let me go\n",
    )
    .unwrap();
    let project = dir.join("montage.kinetik");
    let clock = Instant::now();
    let o = cli()
        .arg("assistant")
        .arg("--lyrics")
        .arg(dir.join("paroles.txt"))
        .arg("--music")
        .arg(dir.join("musique.wav"))
        .args(["--template", "editorial-night", "--start", "4.0", "-o"])
        .arg(&project)
        .output()
        .unwrap();
    let elapsed = clock.elapsed();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(elapsed < Duration::from_secs(120), "{elapsed:?}");
    assert!(out.contains("120.00 BPM"), "{out}");
    let p = kinetik_io::load_project(&project).unwrap();
    let main = p.comps.get("main").unwrap();
    assert!((main.duration - 20.0).abs() < 1e-9);
    let tempo = main.tempo.unwrap();
    assert_eq!(tempo.bpm, 120.0);
    let audio = main.audio.as_ref().unwrap();
    // Départ calé sur la mesure la plus proche de 4 s (un temps de la grille, à une demi-mesure
    // près : le temps fort d'un motif grosse caisse sur 1 et 3 est ambigu).
    let st = audio.start_in_file;
    assert!(
        (st * 2.0 - (st * 2.0).round()).abs() < 0.02 && (st - 4.0).abs() <= 1.02,
        "{st}"
    );
    // Chaque scène (une par ligne, sur des mesures) se rend, sans glyphe manquant.
    for (k, t) in [1.5, 5.5, 9.5, 13.5, 18.5].iter().enumerate() {
        let png = dir.join(format!("scene{k}.png"));
        let o = cli()
            .arg("render")
            .arg(&project)
            .args([
                "--no-system-fonts",
                "--strict-glyphs",
                "--frame",
                &t.to_string(),
                "-o",
            ])
            .arg(&png)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let img = read_png(&png).unwrap();
        // Du contenu : des pixels sombres (texte, carrés) sur le fond clair, ou la carte sombre.
        let dark = img
            .pixels
            .chunks(4)
            .filter(|p| p[0] < 80 && p[1] < 80)
            .count();
        assert!(dark > 5_000, "scène {k} : {dark}");
    }
}
