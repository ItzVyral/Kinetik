//! Encodage vidéo par **ffmpeg en sous-processus** : images RGBA brutes sur stdin
//! (`docs/after-effects/06-motion-blur-rendu.md` §4, `docs/engine/architecture.md`).
//!
//! H.264 : CRF 16, `yuv420p`, `-tune animation`, matrice BT.709 en plage TV avec les métadonnées
//! de couleur correspondantes (sinon les lecteurs supposent BT.601 et les couleurs dérivent).
//! Les métadonnées sont posées par le filtre `setparams` : ffmpeg ≥ 7 ignore `-color_trc` &c. en
//! sortie quand les images du graphe de filtres portent déjà leurs propriétés. Enfin,
//! dimensions paires imposées par 4:2:0 (une ligne/colonne est ajoutée si besoin).

use kinetik_core::FrameRate;
use kinetik_render::Image;
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

/// Réglages d'encodage H.264.
#[derive(Debug, Clone, PartialEq)]
pub struct H264Settings {
    pub width: u32,
    pub height: u32,
    pub fps: FrameRate,
    /// Qualité constante (0 = sans perte, 16 = défaut Kinetik).
    pub crf: u8,
    pub preset: String,
}

impl H264Settings {
    pub fn new(width: u32, height: u32, fps: FrameRate) -> Self {
        Self {
            width,
            height,
            fps,
            crf: 16,
            preset: "medium".into(),
        }
    }

    /// Arguments ffmpeg complets pour écrire `output`.
    pub fn args(&self, output: &Path) -> Vec<String> {
        let s = |x: &str| x.to_owned();
        vec![
            s("-hide_banner"),
            s("-loglevel"),
            s("error"),
            s("-y"),
            s("-f"),
            s("rawvideo"),
            s("-pix_fmt"),
            s("rgba"),
            s("-s"),
            format!("{}x{}", self.width, self.height),
            s("-framerate"),
            format!("{}/{}", self.fps.0, self.fps.1),
            s("-i"),
            s("-"),
            s("-an"),
            s("-vf"),
            s(
                "pad=ceil(iw/2)*2:ceil(ih/2)*2,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,\
               setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
            ),
            s("-c:v"),
            s("libx264"),
            s("-preset"),
            self.preset.clone(),
            s("-crf"),
            self.crf.to_string(),
            s("-tune"),
            s("animation"),
            s("-movflags"),
            s("+faststart"),
            output.to_string_lossy().into_owned(),
        ]
    }
}

/// Erreur d'encodage.
#[derive(Debug)]
pub enum FfmpegError {
    /// ffmpeg introuvable ou non exécutable.
    Spawn(std::io::Error),
    /// Image de taille différente des réglages.
    FrameSize {
        expected: (u32, u32),
        got: (u32, u32),
    },
    /// Écriture dans le tube impossible (ffmpeg s'est arrêté ?).
    Pipe(std::io::Error),
    /// ffmpeg a échoué ; contient sa sortie d'erreur.
    Failed {
        output: PathBuf,
        status: String,
        stderr: String,
    },
}

impl fmt::Display for FfmpegError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FfmpegError::Spawn(e) => write!(
                f,
                "impossible de lancer ffmpeg ({e}) ; sur Arch : pacman -S ffmpeg"
            ),
            FfmpegError::FrameSize { expected, got } => {
                write!(
                    f,
                    "image {}×{} alors que la vidéo est en {}×{}",
                    got.0, got.1, expected.0, expected.1
                )
            }
            FfmpegError::Pipe(e) => write!(f, "envoi des images à ffmpeg impossible : {e}"),
            FfmpegError::Failed {
                output,
                status,
                stderr,
            } => {
                write!(
                    f,
                    "ffmpeg a échoué ({status}) pour {} : {}",
                    output.display(),
                    stderr.trim()
                )
            }
        }
    }
}

impl std::error::Error for FfmpegError {}

/// Encodeur en cours : envoyer les images avec [`FfmpegEncoder::write_frame`], puis
/// [`FfmpegEncoder::finish`].
#[derive(Debug)]
pub struct FfmpegEncoder {
    child: Child,
    stdin: Option<ChildStdin>,
    settings: H264Settings,
    output: PathBuf,
    frames: u64,
}

impl FfmpegEncoder {
    /// Lance ffmpeg (exécutable `ffmpeg` du `PATH`, ou `KINETIK_FFMPEG`).
    pub fn spawn(output: impl AsRef<Path>, settings: H264Settings) -> Result<Self, FfmpegError> {
        let output = output.as_ref().to_owned();
        let exe = std::env::var_os("KINETIK_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let mut child = Command::new(exe)
            .args(settings.args(&output))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(FfmpegError::Spawn)?;
        let stdin = child.stdin.take();
        Ok(Self {
            child,
            stdin,
            settings,
            output,
            frames: 0,
        })
    }

    /// Envoie une image (taille identique aux réglages).
    pub fn write_frame(&mut self, img: &Image) -> Result<(), FfmpegError> {
        let expected = (self.settings.width, self.settings.height);
        if (img.width, img.height) != expected {
            return Err(FfmpegError::FrameSize {
                expected,
                got: (img.width, img.height),
            });
        }
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(FfmpegError::Pipe(std::io::Error::other("tube fermé")));
        };
        match stdin.write_all(&img.pixels) {
            Ok(()) => {
                self.frames += 1;
                Ok(())
            }
            // ffmpeg est mort : son message d'erreur est plus utile que « broken pipe ».
            Err(e) => match self.wait_failure() {
                Some(err) => Err(err),
                None => Err(FfmpegError::Pipe(e)),
            },
        }
    }

    /// Nombre d'images envoyées.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    fn wait_failure(&mut self) -> Option<FfmpegError> {
        self.stdin = None;
        let status = self.child.wait().ok()?;
        if status.success() {
            return None;
        }
        let mut stderr = String::new();
        if let Some(mut e) = self.child.stderr.take() {
            let _ = e.read_to_string(&mut stderr);
        }
        Some(FfmpegError::Failed {
            output: self.output.clone(),
            status: status.to_string(),
            stderr,
        })
    }

    /// Ferme le flux et attend la fin de l'encodage.
    pub fn finish(mut self) -> Result<u64, FfmpegError> {
        self.stdin = None; // ferme stdin : fin de flux pour ffmpeg
        let mut stderr = String::new();
        if let Some(mut e) = self.child.stderr.take() {
            let _ = e.read_to_string(&mut stderr);
        }
        let status = self.child.wait().map_err(FfmpegError::Spawn)?;
        if status.success() {
            Ok(self.frames)
        } else {
            Err(FfmpegError::Failed {
                output: self.output,
                status: status.to_string(),
                stderr,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h264_arguments() {
        let s = H264Settings::new(1920, 1080, FrameRate::NTSC_30);
        let args = s.args(Path::new("out.mp4"));
        let joined = args.join(" ");
        assert!(joined.contains("-s 1920x1080 -framerate 30000/1001 -i -"));
        assert!(joined.contains("-c:v libx264 -preset medium -crf 16"));
        assert!(joined.contains("format=yuv420p"));
        assert!(
            joined.contains(
                "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"
            )
        );
        assert_eq!(args.last().map(String::as_str), Some("out.mp4"));
    }

    #[test]
    fn frame_size_is_checked() {
        let mut enc = FfmpegEncoder {
            // Encodeur factice : `true` accepte tout et sort en succès.
            child: Command::new("true")
                .stdin(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
            stdin: None,
            settings: H264Settings::new(4, 4, FrameRate::FPS_30),
            output: PathBuf::from("x.mp4"),
            frames: 0,
        };
        enc.stdin = enc.child.stdin.take();
        let err = enc.write_frame(&Image::new(2, 2)).unwrap_err();
        assert!(matches!(
            err,
            FfmpegError::FrameSize {
                expected: (4, 4),
                got: (2, 2)
            }
        ));
        assert_eq!(enc.finish().unwrap(), 0);
    }
}
