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

/// Écrit un WAV PCM 16 bits mono.
fn write_wav(path: &std::path::Path, rate: u32, samples: &[f32]) {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut f = Vec::new();
    for chunk in [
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
        f.extend_from_slice(chunk);
    }
    std::fs::write(path, f).unwrap();
}

/// Audio décodé (mono f32 48 kHz) d'un fichier, par ffmpeg (qui applique la liste d'éditions).
fn decoded_audio(path: &std::path::Path) -> Vec<f32> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-map", "0:a:0", "-ac", "1", "-ar", "48000", "-f", "f32le", "-",
        ])
        .output()
        .unwrap();
    out.stdout
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

#[test]
fn audio_is_cut_faded_and_in_sync() {
    let dir = std::env::temp_dir().join(format!("kinetik-audio-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("clics.wav");
    let rate = 44_100;
    // Clic bref à 1,0 s et 2,0 s du fichier, silence ailleurs.
    let mut s = vec![0.0f32; rate as usize * 4];
    for at in [1.0, 2.0] {
        let i0 = (at * f64::from(rate)) as usize;
        for (k, x) in s[i0..i0 + 44].iter_mut().enumerate() {
            *x = if k % 2 == 0 { 0.9 } else { -0.9 };
        }
    }
    write_wav(&wav, rate, &s);

    let mp4 = dir.join("sync.mp4");
    let (w, h) = (64, 36);
    let mut settings = H264Settings::new(w, h, FrameRate::FPS_30);
    // Le temps 0 de la vidéo = 0,75 s du fichier : clics attendus à 0,25 s et 1,25 s.
    let mut audio = kinetik_export::AudioTrack::new(&wav, 0.75, 2.0);
    audio.fade_out = 0.5;
    settings.audio = Some(audio);
    let mut enc = FfmpegEncoder::spawn(&mp4, settings).unwrap();
    for _ in 0..60 {
        enc.write_frame(&Image::new(w, h)).unwrap();
    }
    enc.finish().unwrap();

    let a = decoded_audio(&mp4);
    // Longueur exacte : 2 s (à une trame AAC près).
    assert!(
        (a.len() as f64 / 48_000.0 - 2.0).abs() < 1024.0 / 48_000.0,
        "durée {}",
        a.len()
    );
    let first = a.iter().position(|x| x.abs() > 0.2).unwrap();
    let t = first as f64 / 48_000.0;
    assert!((t - 0.25).abs() < 0.001, "clic à {t} s");
    let second = a
        .iter()
        .skip(first + 4800)
        .position(|x| x.abs() > 0.2)
        .unwrap()
        + first
        + 4800;
    let t2 = second as f64 / 48_000.0;
    assert!((t2 - 1.25).abs() < 0.001, "clic à {t2} s");
    // Fondu de sortie sur 0,5 s : le second clic (à 0,75 s de la fin) est intact, rien après.
    assert!(
        a[(1.6 * 48_000.0) as usize..]
            .iter()
            .all(|x| x.abs() < 0.05)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Décode la première image d'une vidéo en RGBA (décodeur libvpx pour l'alpha du VP9).
fn first_frame_rgba(path: &std::path::Path, w: u32, h: u32, vp9: bool) -> Vec<u8> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error"]);
    if vp9 {
        cmd.args(["-c:v", "libvpx-vp9"]);
    }
    let out = cmd
        .arg("-i")
        .arg(path)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout.len(), (w * h * 4) as usize);
    out.stdout
}

/// ProRes 4444, VP9 et GIF gardent la transparence : moitié gauche vide, moitié droite orange.
#[test]
fn alpha_codecs_keep_transparency() {
    use kinetik_export::{Codec, VideoSettings};
    let (w, h) = (64, 32);
    for (codec, ext, pix, tolerance) in [
        (Codec::ProRes4444, "mov", "prores,yuva444p12le", 3),
        (Codec::Vp9Alpha, "webm", "vp9,yuv420p", 12),
        (Codec::Gif, "gif", "gif,bgra", 24),
    ] {
        let path = std::env::temp_dir().join(format!("kinetik-alpha-{}.{ext}", std::process::id()));
        let mut s = VideoSettings::new(w, h, FrameRate::FPS_30);
        s.codec = codec;
        let mut enc = FfmpegEncoder::spawn(&path, s).unwrap();
        for _ in 0..6 {
            let mut img = Image::new(w, h);
            for (i, p) in img.pixels.chunks_exact_mut(4).enumerate() {
                if i as u32 % w >= w / 2 {
                    p.copy_from_slice(&[255, 128, 0, 255]);
                }
            }
            enc.write_frame(&img).unwrap();
        }
        assert_eq!(enc.finish().unwrap(), 6, "{ext}");
        assert_eq!(probe(&path, "stream=codec_name,pix_fmt"), pix, "{ext}");
        let rgba = first_frame_rgba(&path, w, h, codec == Codec::Vp9Alpha);
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        assert!(at(8, 16)[3] < 8, "{ext} : vide {:?}", at(8, 16));
        let o = at(48, 16);
        for (got, want) in o.iter().zip([255u8, 128, 0, 255]) {
            assert!(got.abs_diff(want) <= tolerance, "{ext} : orange {o:?}");
        }
        std::fs::remove_file(&path).unwrap();
    }
}
