//! Musique de la composition : décodage et analyse en tâche de fond, lecture (horloge
//! maîtresse), scrubbing, forme d'onde.

use kinetik_audio::{AudioClip, AudioPlayer, TrackAnalysis, Waveform};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Résultat du chargement en tâche de fond.
struct Loaded {
    clip: AudioClip,
    waveform: Waveform,
}

/// Musique chargée (ou en cours de chargement).
pub struct Music {
    pub path: PathBuf,
    pub waveform: Option<Waveform>,
    pub duration: f64,
    player: Option<AudioPlayer>,
    mono: Option<(Vec<f32>, u32)>,
    loading: Option<Receiver<Result<Loaded, String>>>,
    analysis: Option<Receiver<TrackAnalysis>>,
    pub error: Option<String>,
    /// Fin d'un extrait de scrubbing en cours.
    scrub_until: Option<Instant>,
}

impl std::fmt::Debug for Music {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Music")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Music {
    /// Lance le décodage de `path` en tâche de fond.
    pub fn load(path: &Path) -> Self {
        let (tx, rx) = channel();
        let p = path.to_owned();
        std::thread::spawn(move || {
            let r = kinetik_audio::decode_file(&p)
                .map(|clip| {
                    let waveform = Waveform::new(&clip.mono(), clip.sample_rate);
                    Loaded { clip, waveform }
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(r);
        });
        Self {
            path: path.to_owned(),
            waveform: None,
            duration: 0.0,
            player: None,
            mono: None,
            loading: Some(rx),
            analysis: None,
            error: None,
            scrub_until: None,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    /// À appeler à chaque image : récupère le décodage terminé, coupe le scrubbing.
    pub fn poll(&mut self) {
        if let Some(rx) = &self.loading
            && let Ok(r) = rx.try_recv()
        {
            self.loading = None;
            match r {
                Ok(l) => {
                    self.duration = l.clip.duration();
                    self.waveform = Some(l.waveform);
                    match AudioPlayer::new(&l.clip) {
                        Ok(p) => self.player = Some(p),
                        Err(e) => self.error = Some(format!("lecture audio : {e}")),
                    }
                    self.mono = Some((l.clip.mono(), l.clip.sample_rate));
                }
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(until) = self.scrub_until
            && Instant::now() >= until
        {
            self.scrub_until = None;
            if let Some(p) = &self.player {
                p.pause();
            }
        }
    }

    /// Lance l'analyse du tempo (tâche de fond) ; résultat via [`Music::analysis`].
    pub fn analyze(&mut self) -> bool {
        let Some((mono, rate)) = self.mono.clone() else {
            return false;
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(TrackAnalysis::new(&mono, rate));
        });
        self.analysis = Some(rx);
        true
    }

    pub fn is_analyzing(&self) -> bool {
        self.analysis.is_some()
    }

    /// Analyse terminée (une seule fois).
    pub fn analysis(&mut self) -> Option<TrackAnalysis> {
        let r = self.analysis.as_ref()?.try_recv().ok()?;
        self.analysis = None;
        Some(r)
    }

    /// Lecture à partir du temps `file_t` du fichier.
    pub fn play(&mut self, file_t: f64) {
        if let Some(p) = &self.player {
            self.scrub_until = None;
            p.seek(file_t.max(0.0));
            p.play();
        }
    }

    pub fn pause(&mut self) {
        if let Some(p) = &self.player {
            p.pause();
        }
    }

    /// Temps de lecture (horloge audio) si la musique joue et que `file_t ≥ 0`.
    pub fn time(&self) -> Option<f64> {
        let p = self.player.as_ref()?;
        (p.is_playing() && self.scrub_until.is_none()).then(|| p.time())
    }

    /// Scrubbing : joue un court extrait (une image et demie) à `file_t`.
    pub fn scrub(&mut self, file_t: f64, frame: f64) {
        if let Some(p) = &self.player
            && file_t >= 0.0
            && file_t < self.duration
        {
            p.seek(file_t);
            p.play();
            self.scrub_until =
                Some(Instant::now() + Duration::from_secs_f64((frame * 1.5).max(0.04)));
        }
    }

    pub fn ready(&self) -> bool {
        self.player.is_some()
    }
}
