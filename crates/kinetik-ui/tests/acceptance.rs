//! Acceptation phase 5 : le parcours « texte Rise calé sur la musique + zigzag Trim Paths +
//! export » mené avec les opérations de l'interface (création de calques, preset au temps
//! courant, import de musique, tempo, enregistrement, réouverture, export vidéo).
#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use kinetik_core::{LayerKind, Tempo, TextAnimator};
use kinetik_ui::app::export::export_video;
use kinetik_ui::doc::Document;
use kinetik_ui::edit;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Piste de clics à 120 BPM, premier temps à 0,25 s.
fn clicks_wav(path: &std::path::Path, secs: f64) {
    let rate = 44_100u32;
    let mut s = vec![0i16; (secs * f64::from(rate)) as usize];
    let mut t0 = 0.25;
    while t0 + 0.06 < secs {
        let i0 = (t0 * f64::from(rate)) as usize;
        for (j, x) in s[i0..i0 + 2205].iter_mut().enumerate() {
            let t = j as f64 / f64::from(rate);
            *x = ((std::f64::consts::TAU * 1000.0 * t).sin() * (-t * 60.0).exp() * 28_000.0) as i16;
        }
        t0 += 0.5;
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
    std::fs::write(path, wav).unwrap();
}

/// Pixels sombres (texte) et orange (zigzag) d'une image RGBA.
fn count(img: &kinetik_render::Image) -> (usize, usize) {
    let mut dark = 0;
    let mut orange = 0;
    for p in img.pixels.chunks_exact(4) {
        let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
        if r < 80 && g < 80 && b < 80 {
            dark += 1;
        }
        if r > 220 && (80..160).contains(&g) && b < 60 {
            orange += 1;
        }
    }
    (dark, orange)
}

#[test]
fn rise_text_and_zigzag_on_the_beat_then_export() {
    let dir = std::env::temp_dir().join(format!("kinetik-ui-accept-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let music = dir.join("clics.wav");
    clicks_wav(&music, 4.0);

    // Nouveau projet (Ctrl+Alt+N), comp réduite pour la vitesse du test.
    let mut doc = Document::default();
    doc.edit("Paramètres de composition", |c| {
        c.size = (640, 360);
        c.duration = 3.0;
    })
    .unwrap();
    // Import de la musique (Ctrl+I) puis tempo détecté (120 BPM, premier temps à 0,25 s).
    let comp_id = doc.comp_id.clone();
    doc.edit_project("Importer une musique", |p| {
        edit::attach_music(p, &comp_id, &music);
    });
    let tempo = Tempo::new(120.0, 0.25, 4);
    doc.edit("Tempo", |c| c.tempo = Some(tempo.clone()))
        .unwrap();

    // Texte (Ctrl+Alt+Maj+T) + preset Rise posé au temps courant = 2ᵉ temps (0,75 s).
    let beat2 = tempo.beats_to_secs(1.0);
    doc.edit("Nouveau texte", |c| {
        let mut l = edit::text_layer(c, "NIGHT");
        assert!(edit::apply_preset(
            &mut l,
            edit::preset("Rise", beat2, c.tempo.as_ref()).unwrap()
        ));
        edit::insert_layer(c, l);
    })
    .unwrap();
    // Zigzag au 3ᵉ temps (1,25 s) : Trim Paths 0 → 100 % en 2 temps.
    let beat3 = tempo.beats_to_secs(2.0);
    doc.edit("Zigzag", |c| {
        let l = edit::zigzag_layer(c, beat3);
        edit::insert_layer(c, l);
    })
    .unwrap();

    // Le preset est stocké en beats (source de vérité quand un tempo existe), comptés depuis le
    // début du calque : 0,75 s = 1,5 temps à 120 BPM.
    let comp = doc.comp().unwrap();
    let LayerKind::Text(t) = &comp.layers[1].kind else {
        panic!("calque texte attendu")
    };
    let TextAnimator::Preset(p) = &t.animators[0] else {
        panic!("preset attendu")
    };
    assert_eq!(p.timing().start_beats, Some(1.5));

    // Enregistrer (Ctrl+S) et rouvrir : projet identique.
    let path = dir.join("acceptation.kinetik");
    doc.save(Some(&path)).unwrap();
    assert!(!doc.is_dirty());
    let reopened = Document::open(&path).unwrap();
    assert_eq!(reopened.project, doc.project);

    // Rendu : rien avant les temps, texte puis zigzag complet après.
    let mut r = kinetik_render::Renderer::new().unwrap();
    let (dark0, orange0) = count(&r.render(&doc.project, &comp_id, 0.0).unwrap());
    assert_eq!(
        (dark0, orange0),
        (0, 0),
        "rien n'apparaît avant le 2ᵉ temps"
    );
    let (dark1, orange1) = count(&r.render(&doc.project, &comp_id, 1.0).unwrap());
    assert!(
        dark1 > 0 && orange1 < 2000,
        "le texte monte, le zigzag commence à peine"
    );
    let (dark2, orange2) = count(&r.render(&doc.project, &comp_id, 2.5).unwrap());
    assert!(dark2 > 2000, "texte en place ({dark2} px)");
    assert!(
        orange2 > 10 * orange1.max(100),
        "zigzag dessiné ({orange2} px)"
    );

    // Export (Ctrl+M) : H.264 + AAC, toutes les images écrites.
    let out = dir.join("acceptation.mp4");
    let progress = AtomicU64::new(0);
    export_video(&doc.project, &comp_id, &dir, &out, &progress).unwrap();
    assert_eq!(progress.load(Ordering::Relaxed), 90);
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(&out)
        .output()
        .unwrap();
    let codecs = String::from_utf8_lossy(&probe.stdout);
    assert!(
        codecs.contains("h264") && codecs.contains("aac"),
        "{codecs}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
