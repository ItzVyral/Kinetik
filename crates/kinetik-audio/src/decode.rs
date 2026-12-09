//! Décodage d'un fichier audio en échantillons flottants (symphonia), retard de l'encodeur et
//! remplissage retirés (lecture sans blanc, comme ffmpeg).

use std::fmt;
use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Erreur de décodage.
#[derive(Debug)]
pub enum AudioError {
    Io(std::io::Error),
    /// Format ou codec non pris en charge, flux illisible.
    Decode(String),
    /// Aucune piste audio.
    NoTrack,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::Io(e) => write!(f, "lecture du fichier audio : {e}"),
            AudioError::Decode(e) => write!(f, "décodage audio : {e}"),
            AudioError::NoTrack => write!(f, "aucune piste audio dans le fichier"),
        }
    }
}

impl std::error::Error for AudioError {}

/// Audio décodé, en plans (un `Vec` par canal), échantillons dans [−1, 1].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AudioClip {
    pub sample_rate: u32,
    pub channels: Vec<Vec<f32>>,
}

impl AudioClip {
    /// Nombre d'échantillons par canal.
    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    /// Durée en secondes.
    pub fn duration(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frames() as f64 / f64::from(self.sample_rate)
        }
    }

    /// Mixage mono (moyenne des canaux).
    pub fn mono(&self) -> Vec<f32> {
        let n = self.channels.len().max(1) as f32;
        (0..self.frames())
            .map(|i| self.channels.iter().map(|c| c[i]).sum::<f32>() / n)
            .collect()
    }
}

fn decode_err(e: SymError) -> AudioError {
    match e {
        SymError::IoError(e) => AudioError::Io(e),
        e => AudioError::Decode(e.to_string()),
    }
}

/// Décode tout le fichier `path`.
pub fn decode_file(path: &Path) -> Result<AudioClip, AudioError> {
    let file = File::open(path).map_err(AudioError::Io)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(decode_err)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(AudioError::NoTrack)?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(AudioError::NoTrack)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(decode_err)?;
    let track_id = track.id;

    let mut clip = AudioClip::default();
    let mut interleaved: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            // Fin de flux tronquée : on garde ce qui a été décodé.
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(decode_err(e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            // Trame corrompue : ignorée, comme les lecteurs.
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(decode_err(e)),
        };
        let spec = buf.spec();
        let n = spec.channels().count().max(1);
        if clip.channels.is_empty() {
            clip.sample_rate = spec.rate();
            clip.channels = vec![Vec::new(); n];
        }
        interleaved.resize(buf.samples_interleaved(), 0.0);
        buf.copy_to_slice_interleaved(&mut interleaved);
        for frame in interleaved.chunks_exact(n) {
            for (ch, s) in clip.channels.iter_mut().zip(frame) {
                ch.push(*s);
            }
        }
    }
    if clip.sample_rate == 0 {
        return Err(AudioError::NoTrack);
    }
    // MP4 / M4A : liste d'éditions (amorçage AAC) que symphonia n'applique pas.
    if let Ok(bytes) = std::fs::read(path)
        && let Some(fix) = crate::mp4edit::audio_edit(&bytes)
    {
        let rate = f64::from(clip.sample_rate);
        let skip = ((fix.skip * rate).round() as usize).min(clip.frames());
        let pad = (fix.leading_silence * rate).round() as usize;
        for ch in &mut clip.channels {
            ch.drain(..skip);
            ch.splice(0..0, std::iter::repeat_n(0.0, pad));
        }
    }
    Ok(clip)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Écrit un WAV PCM 16 bits stéréo minimal.
    fn write_wav(path: &Path, rate: u32, left: &[f32], right: &[f32]) {
        let mut data = Vec::new();
        for (l, r) in left.iter().zip(right) {
            for s in [l, r] {
                data.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
            }
        }
        let mut f = Vec::new();
        f.extend_from_slice(b"RIFF");
        f.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        f.extend_from_slice(b"WAVEfmt ");
        f.extend_from_slice(&16u32.to_le_bytes());
        f.extend_from_slice(&1u16.to_le_bytes());
        f.extend_from_slice(&2u16.to_le_bytes());
        f.extend_from_slice(&rate.to_le_bytes());
        f.extend_from_slice(&(rate * 4).to_le_bytes());
        f.extend_from_slice(&4u16.to_le_bytes());
        f.extend_from_slice(&16u16.to_le_bytes());
        f.extend_from_slice(b"data");
        f.extend_from_slice(&(data.len() as u32).to_le_bytes());
        f.extend_from_slice(&data);
        std::fs::write(path, f).unwrap();
    }

    /// Un clic à 0,5 s encodé en AAC par ffmpeg reste à 0,5 s une fois relu (amorçage
    /// compensé). Ignoré sans ffmpeg.
    #[test]
    fn aac_priming_is_compensated() {
        let dir = std::env::temp_dir().join(format!("kinetik-aac-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (wav, m4a) = (dir.join("clic.wav"), dir.join("clic.m4a"));
        let mut s = vec![0.0f32; 48_000];
        for (k, x) in s[24_000..24_048].iter_mut().enumerate() {
            *x = if k % 2 == 0 { 0.9 } else { -0.9 };
        }
        write_wav(&wav, 48_000, &s, &s);
        let ok = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(&wav)
            .args(["-c:a", "aac", "-b:a", "256k"])
            .arg(&m4a)
            .status()
            .is_ok_and(|st| st.success());
        if !ok {
            eprintln!("ffmpeg absent : test ignoré");
            return;
        }
        let clip = decode_file(&m4a).unwrap();
        let first = clip.channels[0].iter().position(|x| x.abs() > 0.2).unwrap();
        let t = first as f64 / f64::from(clip.sample_rate);
        assert!((t - 0.5).abs() < 0.001, "clic relu à {t} s");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn decodes_wav_exactly() {
        let dir = std::env::temp_dir().join(format!("kinetik-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.wav");
        let left: Vec<f32> = (0..4410).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        let right: Vec<f32> = left.iter().map(|s| -s).collect();
        write_wav(&path, 44_100, &left, &right);
        let clip = decode_file(&path).unwrap();
        assert_eq!(clip.sample_rate, 44_100);
        assert_eq!(clip.channels.len(), 2);
        assert_eq!(clip.frames(), 4410);
        assert!((clip.duration() - 0.1).abs() < 1e-9);
        for (a, b) in clip.channels[0].iter().zip(&left) {
            assert!((a - b).abs() < 1.0 / 16384.0);
        }
        assert!(clip.mono().iter().all(|s| s.abs() < 1e-4));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(
            decode_file(&dir.join("absent.wav")),
            Err(AudioError::Io(_))
        ));
    }
}
