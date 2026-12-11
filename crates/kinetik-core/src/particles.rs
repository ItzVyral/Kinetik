//! Calque de particules (phase 19 ; Particular / CC Particle World d'AE) : données pures.
//! La simulation et le dessin sont dans `kinetik-render` (`particles.rs`), décrits dans
//! `docs/engine/particules.md`.

use crate::{Color, HitKind, LayerId, Property};
use glam::DVec2;
use serde::{Deserialize, Serialize};

/// Forme d'une particule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ParticleShape {
    /// Étincelle : trait le long de la vitesse.
    #[default]
    Spark,
    /// Pétale : ellipse qui tourne et se retourne en voletant.
    Petal,
    /// Cœur.
    Heart,
    /// Éclat : triangle irrégulier qui tourne.
    Shard,
    /// Disque.
    Dot,
    /// Étoile à cinq branches.
    Star,
}

/// D'où naissent les particules (repère du calque de particules = celui de la comp si son
/// transform est neutre).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Emitter {
    Point(DVec2),
    /// Rectangle centré en `center`.
    Rect {
        center: DVec2,
        size: DVec2,
    },
    /// Contours d'un autre calque (texte, forme, solide…), à l'instant de chaque naissance.
    Layer(LayerId),
}

impl Default for Emitter {
    fn default() -> Self {
        Emitter::Point(DVec2::ZERO)
    }
}

/// Rafales calées sur la musique.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum Bursts {
    #[default]
    None,
    /// `count` particules tous les `every` temps (à partir du temps 0).
    Beats { every: f64, count: u32 },
    /// `count` particules à chaque frappe de type `kind` détectée (`Composition.hits`).
    Hits { kind: HitKind, count: u32 },
}

fn f0() -> Property<f64> {
    Property::Static(0.0)
}

fn is_f0(p: &Property<f64>) -> bool {
    *p == f0()
}

fn default_lifetime() -> f64 {
    1.5
}

fn default_speed() -> f64 {
    300.0
}

fn default_spread() -> f64 {
    360.0
}

fn default_size() -> f64 {
    12.0
}

fn default_var() -> f64 {
    0.5
}

fn default_drag() -> f64 {
    1.0
}

fn default_colors() -> Vec<Color> {
    vec![Color::WHITE]
}

fn default_true() -> bool {
    true
}

fn default_scale() -> f64 {
    200.0
}

/// Système de particules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticleLayer {
    #[serde(default)]
    pub shape: ParticleShape,
    /// Couleurs, une par particule tirée au hasard (graine).
    #[serde(default = "default_colors")]
    pub colors: Vec<Color>,
    #[serde(default)]
    pub emitter: Emitter,
    /// Particules par seconde (émission continue, animable).
    #[serde(default = "f0", skip_serializing_if = "is_f0")]
    pub rate: Property<f64>,
    #[serde(default)]
    pub bursts: Bursts,
    /// Durée de vie (s) et sa variation (0–1).
    #[serde(default = "default_lifetime")]
    pub lifetime: f64,
    #[serde(default = "default_var")]
    pub lifetime_var: f64,
    /// Vitesse initiale (px/s) et sa variation (0–1).
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default = "default_var")]
    pub speed_var: f64,
    /// Direction (degrés, 0 = vers le haut, sens horaire comme AE) et ouverture (degrés).
    #[serde(default)]
    pub direction: f64,
    #[serde(default = "default_spread")]
    pub spread: f64,
    /// Taille (px) et sa variation (0–1).
    #[serde(default = "default_size")]
    pub size: f64,
    #[serde(default = "default_var")]
    pub size_var: f64,
    /// Gravité et vent (px/s²).
    #[serde(default)]
    pub gravity: DVec2,
    /// Résistance de l'air (1/s) : la vitesse perd `e^(−drag·t)`.
    #[serde(default = "default_drag")]
    pub drag: f64,
    /// Turbulence (px/s²) et taille de ses tourbillons (px).
    #[serde(default)]
    pub turbulence: f64,
    #[serde(default = "default_scale")]
    pub turbulence_scale: f64,
    /// Attracteur (point, force en px/s² ; négative : répulsion).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attractor: Option<(DVec2, f64)>,
    /// Rotation propre (degrés/s, maximum ; chaque particule a la sienne).
    #[serde(default)]
    pub spin: f64,
    /// Rétrécit en fin de vie.
    #[serde(default = "default_true")]
    pub shrink: bool,
    #[serde(default)]
    pub seed: u32,
}

impl Default for ParticleLayer {
    fn default() -> Self {
        Self {
            shape: ParticleShape::default(),
            colors: default_colors(),
            emitter: Emitter::default(),
            rate: Property::Static(40.0),
            bursts: Bursts::None,
            lifetime: default_lifetime(),
            lifetime_var: default_var(),
            speed: default_speed(),
            speed_var: default_var(),
            direction: 0.0,
            spread: default_spread(),
            size: default_size(),
            size_var: default_var(),
            gravity: DVec2::ZERO,
            drag: default_drag(),
            turbulence: 0.0,
            turbulence_scale: default_scale(),
            attractor: None,
            spin: 0.0,
            shrink: true,
            seed: 0,
        }
    }
}
