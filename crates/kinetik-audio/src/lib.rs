//! Audio : décodage (symphonia), lecture (cpal), forme d'onde, détection BPM/grille, enveloppes.

pub mod bands;
pub mod decode;
pub mod hits;
mod mp4edit;
pub mod player;
pub mod stems;
pub mod sync;
pub mod tempo;
pub mod waveform;

pub use bands::{BandAnalysis, HOP};
pub use decode::{AudioClip, AudioError, decode_file};
pub use player::{AudioPlayer, PlayerError, resample};
pub use sync::{PHASE_BINS, SyncReport, motion_energy};
pub use tempo::{BeatCheck, BeatGrid, DRIFT_WARNING, Section, TrackAnalysis};
pub use waveform::Waveform;
