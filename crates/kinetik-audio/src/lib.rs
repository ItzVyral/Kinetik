//! Audio : décodage (symphonia), lecture (cpal), forme d'onde, détection BPM/grille, enveloppes.

pub mod decode;
pub mod waveform;

pub use decode::{AudioClip, AudioError, decode_file};
pub use waveform::Waveform;
