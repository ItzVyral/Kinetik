//! Export : pipeline ffmpeg (images RGBA sur stdin), PNG, Lottie.

pub mod ffmpeg;
pub mod job;
pub mod lottie;
pub mod png_io;

pub use ffmpeg::{AudioTrack, Codec, FfmpegEncoder, FfmpegError, H264Settings, VideoSettings};
pub use job::{
    OutputOptions, OutputSize, PRESETS, Preset, RenderSummary, STOPPED, audio_track, find_preset,
    render_comp,
};
pub use lottie::{LottieExport, export_lottie};
pub use png_io::{PngError, read_png, widen16, write_png, write_png16};

/// Chemin de l'image `n` d'une séquence : la plus longue suite de `#` du nom est remplacée par
/// le numéro, complété de zéros (`rendu/img_####.png` → `rendu/img_0042.png`, comme AE).
/// `None` si le nom ne contient pas de `#`.
pub fn sequence_path(pattern: &std::path::Path, n: u64) -> Option<std::path::PathBuf> {
    let name = pattern.file_name()?.to_string_lossy().into_owned();
    let (mut best, mut at, mut run) = (0usize, 0usize, 0usize);
    for (i, ch) in name.char_indices() {
        if ch == '#' {
            run += 1;
            if run > best {
                best = run;
                at = i + 1 - run;
            }
        } else {
            run = 0;
        }
    }
    if best == 0 {
        return None;
    }
    let file = format!("{}{n:0best$}{}", &name[..at], &name[at + best..]);
    Some(pattern.with_file_name(file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn sequence_names() {
        let p =
            |s: &str, n| sequence_path(Path::new(s), n).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(
            p("rendu/img_####.png", 42).as_deref(),
            Some("rendu/img_0042.png")
        );
        assert_eq!(p("a#_###.png", 7).as_deref(), Some("a#_007.png"));
        assert_eq!(p("x_##.png", 1234).as_deref(), Some("x_1234.png"));
        assert_eq!(p("seul.png", 1), None);
    }

    #[test]
    fn widen_is_exact_at_ends() {
        assert_eq!(widen16(&[0, 255, 128]), [0, 0, 255, 255, 128, 128]);
    }
}
