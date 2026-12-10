//! Encodage vidéo par **ffmpeg en sous-processus** : images RGBA brutes sur stdin
//! (`docs/after-effects/06-motion-blur-rendu.md` §4, `docs/engine/architecture.md`).
//!
//! Formats ([`Codec`]) : H.264 (MP4), ProRes 4444 avec alpha 10 bits (MOV, audio PCM), VP9 avec
//! alpha (WebM, audio Opus), GIF (palette calculée sur la vidéo, tramage Sierra).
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

/// Piste audio d'un export : extrait d'un fichier, fondus, AAC.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrack {
    pub path: PathBuf,
    /// Position dans le fichier (s) du temps 0 de la vidéo ; négative = silence avant.
    pub start_in_file: f64,
    /// Durée de la vidéo (s) : l'audio est coupé exactement à cette longueur.
    pub duration: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    /// Débit AAC (kb/s).
    pub bitrate_kbps: u32,
}

impl AudioTrack {
    pub fn new(path: impl Into<PathBuf>, start_in_file: f64, duration: f64) -> Self {
        Self {
            path: path.into(),
            start_in_file,
            duration,
            fade_in: 0.0,
            fade_out: 0.0,
            bitrate_kbps: 320,
        }
    }

    /// Chaîne de filtres audio : silence initial, fondus, longueur exacte.
    pub fn filter(&self) -> String {
        let mut f = Vec::new();
        if self.start_in_file < 0.0 {
            let ms = (-self.start_in_file * 1000.0).round() as i64;
            f.push(format!("adelay={ms}:all=1"));
        }
        // Complète par du silence si le fichier est plus court, puis coupe à la durée.
        f.push(format!("apad,atrim=end={:.6}", self.duration));
        if self.fade_in > 0.0 {
            f.push(format!("afade=t=in:st=0:d={:.6}", self.fade_in));
        }
        if self.fade_out > 0.0 {
            let st = (self.duration - self.fade_out).max(0.0);
            f.push(format!("afade=t=out:st={st:.6}:d={:.6}", self.fade_out));
        }
        f.join(",")
    }
}

/// Format d'export vidéo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Codec {
    /// H.264, MP4 (réseaux sociaux).
    #[default]
    H264,
    /// ProRes 4444 avec alpha, MOV (montage, compositing).
    ProRes4444,
    /// VP9 avec alpha, WebM (web, OBS, incrustations).
    Vp9Alpha,
    /// GIF animé (partage rapide), sans audio.
    Gif,
}

impl Codec {
    /// Format d'après l'extension du fichier de sortie.
    pub fn from_extension(ext: &str) -> Option<Self> {
        Some(match ext.to_ascii_lowercase().as_str() {
            "mp4" | "m4v" => Codec::H264,
            "mov" => Codec::ProRes4444,
            "webm" => Codec::Vp9Alpha,
            "gif" => Codec::Gif,
            _ => return None,
        })
    }

    /// Vrai si le format conserve la transparence.
    pub fn has_alpha(self) -> bool {
        matches!(self, Codec::ProRes4444 | Codec::Vp9Alpha | Codec::Gif)
    }
}

/// Réglages d'encodage.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoSettings {
    pub width: u32,
    pub height: u32,
    pub fps: FrameRate,
    pub codec: Codec,
    /// Taille de sortie si elle diffère des images : mise à l'échelle (Lanczos) pour tenir dans
    /// le cadre, centrée, bordée de `pad_color`.
    pub output_size: Option<(u32, u32)>,
    /// Couleur de bordure ffmpeg (`0xRRGGBB`, ou `black@0` : transparent).
    pub pad_color: String,
    /// Qualité constante (0 = sans perte, 16 = défaut Kinetik).
    pub crf: u8,
    pub preset: String,
    /// Piste audio (`None` : vidéo muette).
    pub audio: Option<AudioTrack>,
}

/// Ancien nom de [`VideoSettings`].
pub type H264Settings = VideoSettings;

impl VideoSettings {
    pub fn new(width: u32, height: u32, fps: FrameRate) -> Self {
        Self {
            width,
            height,
            fps,
            codec: Codec::H264,
            output_size: None,
            pad_color: "black".into(),
            crf: 16,
            preset: "medium".into(),
            audio: None,
        }
    }

    /// Arguments ffmpeg complets pour écrire `output`.
    ///
    /// Audio : `-ss` avant `-i` est exact à l'échantillon près pour l'audio (ffmpeg décode et
    /// jette jusqu'au point demandé). Le retard d'amorçage de l'encodeur AAC (1024 échantillons)
    /// est compensé par la liste d'éditions MP4 que ffmpeg écrit : les lecteurs l'appliquent, et
    /// le test d'intégration vérifie qu'un clic reste à sa place à la milliseconde.
    pub fn args(&self, output: &Path) -> Vec<String> {
        let s = |x: &str| x.to_owned();
        let mut a = vec![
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
        ];
        match self.audio.as_ref().filter(|_| self.codec != Codec::Gif) {
            Some(audio) => {
                a.extend([
                    s("-ss"),
                    format!("{:.6}", audio.start_in_file.max(0.0)),
                    s("-i"),
                    audio.path.to_string_lossy().into_owned(),
                    s("-map"),
                    s("0:v:0"),
                    s("-map"),
                    s("1:a:0"),
                    s("-af"),
                    audio.filter(),
                    s("-ar"),
                    s("48000"),
                ]);
                a.extend(match self.codec {
                    Codec::ProRes4444 => vec![s("-c:a"), s("pcm_s16le")],
                    Codec::Vp9Alpha => vec![s("-c:a"), s("libopus"), s("-b:a"), s("192k")],
                    _ => vec![
                        s("-c:a"),
                        s("aac"),
                        s("-b:a"),
                        format!("{}k", audio.bitrate_kbps),
                    ],
                });
            }
            None => a.push(s("-an")),
        }
        let bt709 = "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709";
        // Mise au format du cadre de sortie (avant la conversion de couleurs).
        let fit = self.output_size.map_or_else(String::new, |(w, h)| {
            format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos,\
                 pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={},",
                self.pad_color
            )
        });
        match self.codec {
            Codec::H264 => a.extend([
                s("-vf"),
                format!(
                    "{fit}pad=ceil(iw/2)*2:ceil(ih/2)*2,scale=out_color_matrix=bt709:out_range=tv,\
                     format=yuv420p,{bt709}:range=tv"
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
            ]),
            Codec::ProRes4444 => a.extend([
                s("-vf"),
                format!("{fit}scale=out_color_matrix=bt709,format=yuva444p10le,{bt709}"),
                s("-c:v"),
                s("prores_ks"),
                s("-profile:v"),
                s("4"),
                s("-vendor"),
                s("apl0"),
                s("-alpha_bits"),
                s("16"),
            ]),
            Codec::Vp9Alpha => a.extend([
                s("-vf"),
                format!("{fit}scale=out_color_matrix=bt709,format=yuva420p,{bt709}"),
                s("-c:v"),
                s("libvpx-vp9"),
                s("-b:v"),
                s("0"),
                s("-crf"),
                (u32::from(self.crf) + 14).min(63).to_string(),
                s("-row-mt"),
                s("1"),
                s("-auto-alt-ref"),
                s("0"),
            ]),
            Codec::Gif => a.extend([
                s("-filter_complex"),
                format!(
                    "[0:v]{fit}split[a][b];[a]palettegen=reserve_transparent=1:stats_mode=diff[p];\
                     [b][p]paletteuse=dither=sierra2_4a:alpha_threshold=128"
                ),
                s("-loop"),
                s("0"),
            ]),
        }
        a.push(output.to_string_lossy().into_owned());
        a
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
    settings: VideoSettings,
    output: PathBuf,
    frames: u64,
}

impl FfmpegEncoder {
    /// Lance ffmpeg (exécutable `ffmpeg` du `PATH`, ou `KINETIK_FFMPEG`).
    pub fn spawn(output: impl AsRef<Path>, settings: VideoSettings) -> Result<Self, FfmpegError> {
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
    fn audio_arguments() {
        let mut s = H264Settings::new(1280, 720, FrameRate::FPS_30);
        let mut audio = AudioTrack::new("/m/a b.mp3", 74.04, 10.0);
        audio.fade_out = 1.6;
        s.audio = Some(audio.clone());
        let args = s.args(Path::new("o.mp4"));
        assert!(!args.contains(&"-an".to_owned()));
        let i = args.iter().position(|a| a == "-ss").unwrap();
        assert_eq!(args[i + 1], "74.040000");
        assert_eq!(args[i + 3], "/m/a b.mp3");
        assert_eq!(
            audio.filter(),
            "apad,atrim=end=10.000000,afade=t=out:st=8.400000:d=1.600000"
        );
        audio.start_in_file = -0.5;
        audio.fade_in = 0.25;
        audio.fade_out = 0.0;
        assert_eq!(
            audio.filter(),
            "adelay=500:all=1,apad,atrim=end=10.000000,afade=t=in:st=0:d=0.250000"
        );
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
