//! Presets de texte de Kinetik (`02-texte-et-animators.md` §6) : formules exactes de la vidéo
//! de référence (`reference/night-dancer-motion.js`), paramétrables en temps musicaux.
//!
//! Tous les calculs se font en temps musicaux (comme la référence, où `lt` est en beats) : les
//! valeurs données en secondes sont converties avec le tempo de la comp (120 BPM sans tempo).

use crate::easing::{ease, out_back};
use crate::selector::Rng;
use crate::text::{Block, CharInfo, Cursor, Reveal, TextFrame};
use kinetik_core::{
    Color, EasingFn, StaggerCurve, StaggerOrder, Tempo, TextLayer, TextPreset, WipeDirection,
};

/// Durée d'un beat sans tempo (120 BPM).
const DEFAULT_BEAT: f64 = 0.5;
/// Glyphes du Glitch de la référence (`GLYPHS`).
pub const GLITCH_GLYPHS: &str = "▚▞◢◣■◆▲●▒░夜光星影/#";
/// Jeu de caractères par défaut du Decode.
pub const DECODE_CHARSET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789#%&*/<>";
/// Couleurs de la référence (sRGB).
const ORANGE: (u8, u8, u8) = (0xFF, 0x73, 0x00);
const BLUE: (u8, u8, u8) = (0x12, 0x36, 0xFF);
const INK: (u8, u8, u8) = (0x11, 0x11, 0x13);

fn srgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_srgb8(r, g, b, 255)
}

fn clamp01(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) }
}

fn out_expo(u: f64) -> f64 {
    ease(EasingFn::OutExpo, u)
}

/// `outBack` de la référence pour un dépassement `c1` (`outBackS` : c1 = 2,4), u borné.
fn out_back_c(u: f64, c1: f64) -> f64 {
    let u = clamp01(u);
    if u >= 1.0 { 1.0 } else { out_back(u, c1) }
}

/// Valeur en beats : `beats` prioritaire, sinon secondes converties, sinon défaut.
fn beats(secs: Option<f64>, in_beats: Option<f64>, default: f64, beat: f64) -> f64 {
    in_beats.or(secs.map(|s| s / beat)).unwrap_or(default)
}

/// Retard (en beats) du départ de chaque caractère : rang selon l'ordre, réparti selon la
/// courbe, `stagger` beats entre deux rangs successifs en linéaire.
pub fn stagger_delays(
    n: usize,
    order: StaggerOrder,
    curve: StaggerCurve,
    seed: u32,
    stagger: f64,
) -> Vec<f64> {
    if n == 0 {
        return Vec::new();
    }
    let mid = (n as f64 - 1.0) / 2.0;
    let ranks: Vec<f64> = match order {
        StaggerOrder::LeftToRight => (0..n).map(|i| i as f64).collect(),
        StaggerOrder::RightToLeft => (0..n).map(|i| (n - 1 - i) as f64).collect(),
        StaggerOrder::CenterOut => (0..n).map(|i| (i as f64 - mid).abs()).collect(),
        StaggerOrder::EdgesIn => (0..n).map(|i| mid - (i as f64 - mid).abs()).collect(),
        StaggerOrder::Random => {
            let perm = Rng::new(i64::from(seed)).permutation(n);
            let mut r = vec![0.0; n];
            for (rank, &i) in perm.iter().enumerate() {
                r[i] = rank as f64;
            }
            r
        }
    };
    let max = ranks.iter().copied().fold(0.0, f64::max);
    ranks
        .iter()
        .map(|&r| {
            if max <= 0.0 {
                return 0.0;
            }
            let p = r / max;
            let p = match curve {
                StaggerCurve::Linear => p,
                StaggerCurve::EaseIn => p * p,
                StaggerCurve::EaseOut => 1.0 - (1.0 - p) * (1.0 - p),
            };
            p * max * stagger
        })
        .collect()
}

/// Paramètres de temps résolus (beats).
struct Timing {
    start: f64,
    duration: f64,
    delays: Vec<f64>,
}

impl Timing {
    /// Départ du caractère `i`.
    fn at(&self, i: usize) -> f64 {
        self.start + self.delays.get(i).copied().unwrap_or(0.0)
    }

    /// Progression linéaire (non bornée) du caractère `i`.
    fn raw(&self, lt: f64, i: usize) -> f64 {
        (lt - self.at(i)) / self.duration.max(1e-9)
    }
}

/// Graine de la référence pour un tirage par caractère et par pas (`rng(tick*31 + i*7)`),
/// décalée par la graine du preset.
fn glyph_seed(tick: f64, i: usize, seed: u32) -> i64 {
    tick as i64 * 31 + i as i64 * 7 + i64::from(seed) * 1013
}

/// Applique un preset au temps local `t` (s) du calque.
pub fn apply_preset(
    frame: &mut TextFrame,
    preset: &TextPreset,
    layer: &TextLayer,
    chars: &[CharInfo],
    t: f64,
    tempo: Option<&Tempo>,
) {
    let beat = tempo.map_or(DEFAULT_BEAT, Tempo::beat_duration);
    let lt = t / beat;
    let size = crate::value_at(&layer.size, t, tempo);
    let originals: Vec<char> = layer.text.chars().collect();
    let tm = preset.timing();
    let (def_stagger, def_duration) = default_timing(preset);
    let timing = Timing {
        start: beats(tm.start, tm.start_beats, 0.0, beat),
        duration: beats(tm.duration, tm.duration_beats, def_duration, beat),
        delays: stagger_delays(
            chars.len(),
            tm.order,
            tm.curve,
            tm.seed,
            beats(tm.stagger, tm.stagger_beats, def_stagger, beat),
        ),
    };
    let seed = tm.seed;
    let states = frame.chars.iter_mut().enumerate();

    match preset {
        TextPreset::Rise {
            distance,
            blur,
            skew,
            fade,
            ..
        } => {
            let (dist, b, k, f) = (
                distance.unwrap_or(0.55),
                blur.unwrap_or(10.0),
                skew.unwrap_or(-8.0),
                fade.unwrap_or(4.0),
            );
            for (i, st) in states {
                let u = clamp01(timing.raw(lt, i));
                let v = out_expo(u);
                st.offset.y += (1.0 - v) * dist * size;
                st.opacity *= if u <= 0.0 { 0.0 } else { clamp01(u * f) };
                st.blur += (1.0 - v) * b;
                st.skew += (1.0 - v) * k;
            }
        }
        TextPreset::Pop {
            overshoot,
            rotation,
            alternate,
            drop,
            ..
        } => {
            let (c1, rot, alt, drop) = (
                overshoot.unwrap_or(2.4),
                rotation.unwrap_or(-18.0),
                alternate.unwrap_or(false),
                drop.unwrap_or(0.0),
            );
            for (i, st) in states {
                let u = clamp01(timing.raw(lt, i));
                let e = 1.0 - out_expo(u);
                let s = if u <= 0.0 { 0.0 } else { out_back_c(u, c1) };
                st.scale *= s;
                st.rotation += e * if alt && i % 2 == 1 { -rot } else { rot };
                st.offset.y += e * drop * size;
                if u <= 0.0 {
                    st.opacity = 0.0;
                }
            }
        }
        TextPreset::Slide {
            direction,
            distance,
            blur,
            ..
        } => {
            let (dx, dist, b) = (
                direction.unwrap_or(-1.0),
                distance.unwrap_or(0.9),
                blur.unwrap_or(14.0),
            );
            for (i, st) in states {
                let u = clamp01(timing.raw(lt, i));
                let v = out_expo(u);
                st.offset.x += (1.0 - v) * dx * size * dist;
                st.opacity *= if u <= 0.0 { 0.0 } else { clamp01(u * 3.0) };
                st.blur += (1.0 - v) * b;
            }
        }
        TextPreset::Glitch {
            glyphs,
            color,
            rate,
            ..
        } => {
            let set: Vec<char> = glyphs.as_deref().unwrap_or(GLITCH_GLYPHS).chars().collect();
            let flash = color.unwrap_or(srgb(ORANGE));
            let tick = (lt * rate.unwrap_or(14.0)).floor();
            for (i, st) in states {
                let u = timing.raw(lt, i);
                if u < 0.0 {
                    st.opacity = 0.0;
                    continue;
                }
                if u >= 1.0 {
                    continue;
                }
                let r = Rng::once(glyph_seed(tick, i, seed));
                if r < 0.55 && !set.is_empty() {
                    let g = set[(r * 37.0).floor() as usize % set.len()];
                    st.replace = Some(g.to_string());
                }
                st.offset.y += (r - 0.5) * size * 0.18 * (1.0 - u);
                st.skew += (r - 0.5) * 30.0 * (1.0 - u);
                if r < 0.2 {
                    st.fill = Some(flash);
                }
            }
        }
        TextPreset::Typewriter {
            cursor,
            cursor_color,
            ..
        } => {
            let mut last = None;
            let mut done = true;
            for (i, st) in states {
                if lt >= timing.at(i) {
                    last = Some(last.map_or(i, |l: usize| l.max(i)));
                } else {
                    st.opacity = 0.0;
                    done = false;
                }
            }
            if cursor.unwrap_or(true) && lt >= timing.start {
                // Fixe pendant la frappe, puis clignote (un beat par cycle).
                let end = timing.delays.iter().copied().fold(0.0, f64::max) + timing.start;
                let on = !done || (lt - end).rem_euclid(1.0) < 0.5;
                if on {
                    frame.effects.cursor = Some(Cursor {
                        after: last,
                        color: cursor_color.unwrap_or(srgb(INK)),
                    });
                }
            }
        }
        TextPreset::Decode { charset, rate, .. } => {
            let set: Vec<char> = charset
                .as_deref()
                .unwrap_or(DECODE_CHARSET)
                .chars()
                .collect();
            let tick = (lt * rate.unwrap_or(12.0)).floor();
            for (i, st) in states {
                let u = timing.raw(lt, i);
                // Les caractères apparaissent au départ commun puis se figent un à un.
                if lt < timing.start {
                    st.opacity = 0.0;
                } else if u < 1.0 && !chars.get(i).is_some_and(|c| c.is_space) && !set.is_empty() {
                    let r = Rng::once(glyph_seed(tick, i, seed));
                    let g = set[(r * set.len() as f64) as usize % set.len()];
                    if originals.get(i) != Some(&g) {
                        st.replace = Some(g.to_string());
                    }
                }
            }
        }
        TextPreset::ColorFlicker {
            colors,
            steps_beats,
            rise,
            from_scale,
            ..
        } => {
            let colors = colors
                .clone()
                .unwrap_or_else(|| vec![srgb(ORANGE), srgb(BLUE), srgb(ORANGE)]);
            let steps = steps_beats
                .clone()
                .unwrap_or_else(|| vec![0.12, 0.18, 0.12]);
            let (rise, from) = (rise.unwrap_or(50.0 / 230.0), from_scale.unwrap_or(0.6));
            for (i, st) in states {
                let a = timing.at(i);
                let u = clamp01((lt - a) / timing.duration.max(1e-9));
                if u <= 0.0 {
                    st.opacity = 0.0;
                    continue;
                }
                st.scale *= from + (1.0 - from) * out_back_c(u, 2.4);
                st.offset.y += (1.0 - out_expo(u)) * rise * size;
                let ph = lt - a;
                let mut edge = 0.0;
                for (k, c) in colors.iter().enumerate() {
                    edge += steps.get(k).copied().unwrap_or(0.12);
                    if ph < edge {
                        st.fill = Some(*c);
                        break;
                    }
                }
            }
        }
        TextPreset::FillWipe { direction, .. } => {
            let u = clamp01((lt - timing.start) / timing.duration.max(1e-9));
            frame.effects.fill_reveal = Some(Reveal {
                direction: direction.unwrap_or(WipeDirection::LeftToRight),
                amount: ease(EasingFn::InOutCubic, u),
            });
        }
        TextPreset::BlockReveal {
            color,
            direction,
            margin,
            ..
        } => {
            // Référence 揺れて : le bloc s'étend en 1/5 de la durée (outExpo), tient 2/5, puis se
            // retire dans le sens du balayage en 2/5 (inOutQuart) en découvrant le texte.
            let d = timing.duration.max(1e-9);
            let p = lt - timing.start;
            let grow = out_expo(clamp01(p / (0.2 * d)));
            let shrink = ease(EasingFn::InOutQuart, clamp01((p - 0.6 * d) / (0.4 * d)));
            let direction = direction.unwrap_or(WipeDirection::LeftToRight);
            frame.effects.reveal = Some(Reveal {
                direction,
                amount: if p >= 0.6 * d { 1.0 } else { 0.0 },
            });
            if p >= 0.0 && shrink < grow {
                frame.effects.block = Some(Block {
                    color: color.unwrap_or(srgb(INK)),
                    direction,
                    from: shrink,
                    to: grow,
                    margin: margin.unwrap_or(0.1),
                });
            }
        }
        TextPreset::Wave {
            amplitude, phase, ..
        } => {
            let (amp, ph) = (amplitude.unwrap_or(0.08), phase.unwrap_or(0.1));
            let period = timing.duration.max(1e-9);
            for (i, st) in states {
                let p = lt - timing.at(i);
                if p <= 0.0 {
                    continue;
                }
                // L'amplitude s'installe sur la première période (pas de saut au départ).
                let env = ease(EasingFn::OutCubic, p / period);
                let a = std::f64::consts::TAU * (p / period - i as f64 * ph);
                st.offset.y -= a.sin() * amp * size * env;
            }
        }
        TextPreset::KineticHit {
            intensity,
            every,
            every_beats,
            ..
        } => {
            let every = beats(*every, *every_beats, 1.0, beat).max(1e-9);
            let p = lt - timing.start;
            if p >= 0.0 {
                let u = p.rem_euclid(every) / timing.duration.max(1e-9);
                if u < 1.0 {
                    frame.effects.scale *= 1.0 + intensity.unwrap_or(0.15) * (1.0 - out_expo(u));
                }
            }
        }
    }
}

/// Décalage et durée par défaut (beats) de chaque preset, tirés de la référence.
fn default_timing(p: &TextPreset) -> (f64, f64) {
    match p {
        TextPreset::Rise { .. } => (0.125, 0.9),
        TextPreset::Pop { .. } => (0.08, 0.6),
        TextPreset::Slide { .. } => (0.06, 0.7),
        TextPreset::Glitch { .. } => (0.1, 0.55),
        TextPreset::Typewriter { .. } => (0.05, 0.0),
        TextPreset::Decode { .. } => (0.08, 0.6),
        TextPreset::ColorFlicker { .. } => (0.25, 0.5),
        TextPreset::FillWipe { .. } => (0.0, 1.25),
        TextPreset::BlockReveal { .. } => (0.0, 1.25),
        TextPreset::Wave { .. } => (0.0, 2.0),
        TextPreset::KineticHit { .. } => (0.0, 0.5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{CharState, evaluate_text};
    use kinetik_core::{TextAnimator, TextLayer};

    /// Preset écrit en RON, comme dans un projet.
    fn preset(ron_src: &str) -> TextPreset {
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(ron_src)
            .unwrap()
    }

    /// État des caractères à `lt` beats (tempo 60 BPM : 1 beat = 1 s).
    fn eval(text: &str, size: f64, presets: &[&str], lt: f64) -> TextFrame {
        let mut layer = TextLayer::new(text, "Inter", size);
        layer.animators = presets
            .iter()
            .map(|p| TextAnimator::Preset(preset(p)))
            .collect();
        let infos: Vec<CharInfo> = text
            .chars()
            .map(|c| CharInfo {
                is_space: c == ' ',
                ..Default::default()
            })
            .collect();
        let tempo = Tempo::new(60.0, 0.0, 4);
        evaluate_text(&layer, &infos, lt, Some(&tempo), None, None)
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} ≠ {b}");
    }

    /// Valeurs calculées avec node sur les fonctions de `reference/night-dancer-motion.js`.
    #[test]
    fn rise_matches_reference() {
        let f = eval("NIGHT", 100.0, &["Rise()"], 0.5);
        let c = &f.chars[1];
        near(c.offset.y, 3.0624643436074193);
        near(c.opacity, 1.0);
        near(c.blur, 0.5568116988377125);
        near(c.skew, -0.44544935907017);
        // Apparition réglable : référence u × 4, immédiate (この), lente (titre de fin).
        near(
            eval("NIGHT", 100.0, &["Rise()"], 0.05).chars[0].opacity,
            0.05 / 0.9 * 4.0,
        );
        near(
            eval("NIGHT", 100.0, &["Rise(fade: 1e9)"], 0.05).chars[0].opacity,
            1.0,
        );
        near(
            eval("NIGHT", 100.0, &["Rise(fade: 2.0)"], 0.05).chars[0].opacity,
            0.05 / 0.9 * 2.0,
        );
        // Pas encore parti : invisible.
        assert!(eval("NIGHT", 100.0, &["Rise(start_beats: 1.0)"], 0.5).chars[0].is_hidden());
        // Fini : au repos.
        assert_eq!(
            eval("NIGHT", 100.0, &["Rise()"], 10.0).chars[4],
            CharState::default()
        );
    }

    #[test]
    fn pop_nee_matches_reference() {
        let p = "Pop(start_beats: 0.5, stagger_beats: 0.25, duration_beats: 0.55, rotation: -14.0, alternate: true, drop: -0.21052631578947367)";
        let c = &eval("ねえ、", 190.0, &[p], 1.0).chars[1];
        near(c.scale.x, 1.162283996994741);
        near(c.rotation, 0.5995285558150536);
        near(c.offset.y, -1.7129387309001531);
        near(c.opacity, 1.0);
        assert!(eval("ねえ、", 190.0, &[p], 0.5).chars[0].is_hidden());
    }

    #[test]
    fn color_flicker_matches_reference() {
        let p = "ColorFlicker(start_beats: 2.0)";
        let c = &eval("今夜", 230.0, &[p], 2.4).chars[0];
        near(c.scale.x, 1.02752);
        near(c.offset.y, 0.1953125);
        assert_eq!(c.fill, Some(srgb(ORANGE)));
        assert_eq!(
            eval("今夜", 230.0, &[p], 2.2).chars[0].fill,
            Some(srgb(BLUE))
        );
        assert_eq!(eval("今夜", 230.0, &[p], 2.5).chars[0].fill, None);
        assert!(eval("今夜", 230.0, &[p], 2.1).chars[1].is_hidden());
    }

    #[test]
    fn slide_matches_reference() {
        let c = &eval("DANCER", 100.0, &["Slide()"], 0.3).chars[2];
        near(c.offset.x, -15.141377167114003);
        near(c.opacity, 0.7714285714285716);
        near(c.blur, 2.3553253371066223);
    }

    #[test]
    fn glitch_matches_reference() {
        let c = &eval("NIGHT", 100.0, &["Glitch()"], 0.33).chars[1];
        assert_eq!(c.replace.as_deref(), Some("●"));
        near(c.offset.y, -3.216300168904391);
        near(c.skew, -5.360500281507319);
        assert_eq!(c.fill, Some(srgb(ORANGE)));
        assert!(eval("NIGHT", 100.0, &["Glitch()"], 0.05).chars[1].is_hidden());
        assert_eq!(
            eval("NIGHT", 100.0, &["Glitch()"], 2.0).chars[1],
            CharState::default()
        );
    }

    #[test]
    fn typewriter_and_decode() {
        let f = eval("abc", 100.0, &["Typewriter(stagger_beats: 1.0)"], 1.5);
        assert!(!f.chars[1].is_hidden() && f.chars[2].is_hidden());
        assert_eq!(f.effects.cursor.map(|c| c.after), Some(Some(1)));
        let f = eval(
            "abc",
            100.0,
            &["Decode(stagger_beats: 1.0, duration_beats: 1.0)"],
            1.5,
        );
        assert!(f.chars[0].replace.is_none());
        assert!(f.chars[2].replace.is_some());
        assert_eq!(
            eval("abc", 100.0, &["Decode()"], 5.0).chars,
            TextFrame::rest(3).chars
        );
    }

    #[test]
    fn layer_effects() {
        // ずっと : P(lt, 4.25, 1.25, inOutCubic).
        let f = eval("ずっと", 230.0, &["FillWipe(start_beats: 4.25)"], 4.875);
        near(f.effects.fill_reveal.map_or(-1.0, |r| r.amount), 0.5);
        // 揺れて : bloc plein après 1/5, texte révélé à 3/5, bloc retiré à la fin.
        let p = "BlockReveal(start_beats: 5.75)";
        let f = eval("揺れて", 175.0, &[p], 6.25);
        assert_eq!(f.effects.reveal.map(|r| r.amount), Some(0.0));
        assert!(
            f.effects
                .block
                .is_some_and(|b| b.from == 0.0 && (b.to - 1.0).abs() < 1e-3)
        );
        let f = eval("揺れて", 175.0, &[p], 6.75);
        assert_eq!(f.effects.reveal.map(|r| r.amount), Some(1.0));
        assert!(f.effects.block.is_some_and(|b| (b.from - 0.5).abs() < 1e-9));
        assert!(eval("揺れて", 175.0, &[p], 7.5).effects.block.is_none());
        // Kinetic hit : 1 + intensité sur le temps, retour à 1.
        near(
            eval("HIT", 100.0, &["KineticHit()"], 2.0).effects.scale,
            1.15,
        );
        near(
            eval("HIT", 100.0, &["KineticHit()"], 2.75).effects.scale,
            1.0,
        );
        // Wave : départ sans saut.
        near(
            eval("~~", 100.0, &["Wave(phase: 0.25)"], 0.0).chars[1]
                .offset
                .y,
            0.0,
        );
    }

    #[test]
    fn stagger_orders_and_curves() {
        use StaggerCurve::*;
        use StaggerOrder::*;
        assert_eq!(
            stagger_delays(4, LeftToRight, Linear, 0, 1.0),
            [0.0, 1.0, 2.0, 3.0]
        );
        assert_eq!(
            stagger_delays(4, RightToLeft, Linear, 0, 1.0),
            [3.0, 2.0, 1.0, 0.0]
        );
        assert_eq!(
            stagger_delays(5, CenterOut, Linear, 0, 1.0),
            [2.0, 1.0, 0.0, 1.0, 2.0]
        );
        assert_eq!(
            stagger_delays(5, EdgesIn, Linear, 0, 1.0),
            [0.0, 1.0, 2.0, 1.0, 0.0]
        );
        assert_eq!(
            stagger_delays(3, LeftToRight, EaseIn, 0, 1.0),
            [0.0, 0.5, 2.0]
        );
        assert_eq!(
            stagger_delays(3, LeftToRight, EaseOut, 0, 1.0),
            [0.0, 1.5, 2.0]
        );
        let mut r = stagger_delays(6, Random, Linear, 9, 1.0);
        assert_eq!(r, stagger_delays(6, Random, Linear, 9, 1.0));
        r.sort_by(f64::total_cmp);
        assert_eq!(r, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        assert!(stagger_delays(0, LeftToRight, Linear, 0, 1.0).is_empty());
    }

    #[test]
    fn seconds_without_tempo() {
        // Sans tempo : 120 BPM, 0,45 s = 0,9 beat (durée par défaut de Rise).
        let mut layer = TextLayer::new("a", "Inter", 100.0);
        layer.animators = vec![TextAnimator::Preset(preset("Rise(start: 1.0)"))];
        let info = [CharInfo::default()];
        assert!(evaluate_text(&layer, &info, 0.9, None, None, None).chars[0].is_hidden());
        let f = evaluate_text(&layer, &info, 1.5, None, None, None);
        near(f.chars[0].offset.y, 0.0);
    }
}
