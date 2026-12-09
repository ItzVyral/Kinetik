//! Propriétés animables et keyframes (`docs/after-effects/01-concepts-fondamentaux.md` §3).
//!
//! Les temps de keyframes sont en **temps local du calque** (comme AE). Une keyframe peut porter
//! `t_beats` (source de vérité quand la comp a un tempo) : ses secondes sont alors recalculées à
//! chaque évaluation, donc un changement de BPM déplace automatiquement les keyframes.

use crate::{Ease, Tempo, resolve_time};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

fn is_linear(e: &Ease) -> bool {
    *e == Ease::Linear
}

/// Image clé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keyframe<T> {
    /// Temps local (s). Ignoré si `t_beats` est présent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
    /// Temps local en beats (prioritaire).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_beats: Option<f64>,
    /// Valeur.
    pub v: T,
    /// Poignée / courbe d'entrée (segment qui arrive sur cette clé).
    #[serde(default, skip_serializing_if = "is_linear")]
    pub ease_in: Ease,
    /// Poignée / courbe de sortie (segment qui part de cette clé).
    #[serde(default, skip_serializing_if = "is_linear")]
    pub ease_out: Ease,
}

impl<T> Keyframe<T> {
    /// Keyframe linéaire à `t` secondes (temps local).
    pub fn at(t: f64, v: T) -> Self {
        Self {
            t: Some(t),
            t_beats: None,
            v,
            ease_in: Ease::Linear,
            ease_out: Ease::Linear,
        }
    }

    /// Keyframe linéaire à `beats` (temps local).
    pub fn at_beats(beats: f64, v: T) -> Self {
        Self {
            t: None,
            t_beats: Some(beats),
            v,
            ease_in: Ease::Linear,
            ease_out: Ease::Linear,
        }
    }

    pub fn ease_in(mut self, e: Ease) -> Self {
        self.ease_in = e;
        self
    }

    pub fn ease_out(mut self, e: Ease) -> Self {
        self.ease_out = e;
        self
    }

    /// Même courbe des deux côtés (ex. Easy Ease F9).
    pub fn ease(self, e: Ease) -> Self {
        self.ease_in(e).ease_out(e)
    }

    /// Temps local en secondes (les beats font foi ; 0 si aucun temps n'est donné).
    pub fn time(&self, tempo: Option<&Tempo>) -> f64 {
        resolve_time(self.t, self.t_beats, tempo, false).unwrap_or(0.0)
    }
}

/// Propriété statique ou animée.
///
/// Dans un fichier, une valeur statique s'écrit **nue** (`width: 44.0`) ; `Static(44.0)` reste
/// accepté en lecture. Une propriété animée s'écrit `Animated([ (t: …, v: …), … ])`.
#[derive(Debug, Clone, PartialEq)]
pub enum Property<T> {
    Static(T),
    /// Keyframes, triées par temps (cf. [`Property::sort_keys`]).
    Animated(Vec<Keyframe<T>>),
}

/// Forme explicite, acceptée en lecture.
#[derive(Deserialize)]
#[serde(rename = "Property")]
enum Tagged<T> {
    Static(T),
    Animated(Vec<Keyframe<T>>),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Repr<T> {
    Tagged(Tagged<T>),
    Bare(T),
}

impl<T: Serialize> Serialize for Property<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Property::Static(v) => v.serialize(s),
            Property::Animated(keys) => {
                s.serialize_newtype_variant("Property", 1, "Animated", keys)
            }
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Property<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Repr::deserialize(d)? {
            Repr::Tagged(Tagged::Static(v)) | Repr::Bare(v) => Property::Static(v),
            Repr::Tagged(Tagged::Animated(k)) => Property::Animated(k),
        })
    }
}

impl<T: Default> Default for Property<T> {
    fn default() -> Self {
        Property::Static(T::default())
    }
}

impl<T> From<T> for Property<T> {
    fn from(v: T) -> Self {
        Property::Static(v)
    }
}

impl<T> Property<T> {
    pub fn is_animated(&self) -> bool {
        matches!(self, Property::Animated(k) if !k.is_empty())
    }

    /// Keyframes (vide si statique).
    pub fn keys(&self) -> &[Keyframe<T>] {
        match self {
            Property::Static(_) => &[],
            Property::Animated(k) => k,
        }
    }

    /// Trie les keyframes par temps (tri stable : deux clés au même instant gardent leur ordre).
    pub fn sort_keys(&mut self, tempo: Option<&Tempo>) {
        if let Property::Animated(keys) = self {
            keys.sort_by(|a, b| a.time(tempo).total_cmp(&b.time(tempo)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EasingFn;

    #[test]
    fn keyframe_times() {
        let t = Tempo::new(120.0, 3.0, 4);
        assert_eq!(Keyframe::at(1.5, 0.0).time(Some(&t)), 1.5);
        // Temps local : l'offset du tempo ne s'applique pas.
        assert_eq!(Keyframe::at_beats(3.0, 0.0).time(Some(&t)), 1.5);
        let both = Keyframe {
            t: Some(9.0),
            ..Keyframe::at_beats(1.0, 0.0)
        };
        assert_eq!(both.time(Some(&t)), 0.5);
        assert_eq!(
            Keyframe {
                t: None,
                ..Keyframe::at(0.0, 0.0)
            }
            .time(None),
            0.0
        );
    }

    #[test]
    fn keyframe_builders() {
        let k = Keyframe::at(0.0, 1.0)
            .ease(Ease::easy_ease())
            .ease_out(Ease::Named(EasingFn::OutExpo));
        assert_eq!(k.ease_in, Ease::easy_ease());
        assert_eq!(k.ease_out, Ease::Named(EasingFn::OutExpo));
    }

    #[test]
    fn property_helpers_and_sorting() {
        let p: Property<f64> = 3.0.into();
        assert!(!p.is_animated());
        assert!(p.keys().is_empty());
        assert!(!Property::<f64>::Animated(vec![]).is_animated());

        let tempo = Tempo::new(60.0, 0.0, 4);
        let mut p = Property::Animated(vec![
            Keyframe::at(2.0, 2.0),
            Keyframe::at_beats(0.5, 0.5),
            Keyframe::at(1.0, 1.0),
        ]);
        p.sort_keys(Some(&tempo));
        let vals: Vec<f64> = p.keys().iter().map(|k| k.v).collect();
        assert_eq!(vals, [0.5, 1.0, 2.0]);
    }
}
