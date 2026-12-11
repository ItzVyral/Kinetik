//! Frappes séparées (`docs/engine/frappes-et-pistes.md` §2) : instants des coups de grosse
//! caisse, caisse claire, charleston, des notes de basse et des attaques de la voix, à partir
//! des pistes de [`crate::stems`].
//!
//! Pour chaque type : un signal (piste et bande), son enveloppe RMS tous les [`HOP`], le flux
//! d'attaque (hausse du log de l'énergie), puis les pics :
//! - maximum local sur ±30 ms ;
//! - au-dessus de la moyenne locale (±0,4 s) plus une demi-fois l'écart type du flux du
//!   morceau, et au-dessus de 8 % du flux maximal (le silence et les queues de réverbération
//!   n'en produisent pas) ;
//! - séparés d'un intervalle minimal propre au type (un charleston peut battre en
//!   doubles-croches, une voix non).

use crate::bands::{Biquad, HOP, onset_flux, rms_envelope};
use crate::stems::Stems;

/// Instants (s) des frappes de chaque type.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hits {
    pub kick: Vec<f64>,
    pub snare: Vec<f64>,
    pub hat: Vec<f64>,
    pub bass: Vec<f64>,
    pub voice: Vec<f64>,
}

fn mono(channels: &[Vec<f32>]) -> Vec<f32> {
    let n = channels.first().map_or(0, Vec::len);
    let k = channels.len().max(1) as f32;
    (0..n)
        .map(|i| channels.iter().map(|c| c[i]).sum::<f32>() / k)
        .collect()
}

fn filtered(x: &[f32], chain: &mut [Biquad]) -> Vec<f32> {
    x.iter()
        .map(|&v| {
            let mut y = f64::from(v);
            for b in chain.iter_mut() {
                y = b.process(y);
            }
            y as f32
        })
        .collect()
}

/// Moyenne glissante sur `2r + 1` valeurs.
fn smooth(v: &[f32], r: usize) -> Vec<f32> {
    (0..v.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(v.len()));
            v[a..b].iter().sum::<f32>() / (b - a) as f32
        })
        .collect()
}

/// Pics du flux (instants en s), intervalle minimal `gap` (s).
pub fn peaks(flux: &[f32], gap: f64) -> Vec<f64> {
    let n = flux.len();
    if n == 0 {
        return Vec::new();
    }
    let mean = flux.iter().map(|&v| f64::from(v)).sum::<f64>() / n as f64;
    let std = (flux
        .iter()
        .map(|&v| (f64::from(v) - mean).powi(2))
        .sum::<f64>()
        / n as f64)
        .sqrt();
    let max = flux.iter().copied().fold(0.0f32, f32::max);
    let local = (0.030 / HOP).round() as usize;
    let win = (0.4 / HOP).round() as usize;
    // Moyennes locales par sommes cumulées.
    let mut prefix = Vec::with_capacity(n + 1);
    prefix.push(0.0f64);
    for &v in flux {
        let last = prefix.last().copied().unwrap_or(0.0);
        prefix.push(last + f64::from(v));
    }
    let mut out: Vec<f64> = Vec::new();
    for i in 0..n {
        let v = flux[i];
        if v <= 0.08 * max || v <= 0.0 {
            continue;
        }
        let (a, b) = (i.saturating_sub(local), (i + local + 1).min(n));
        if flux[a..b].iter().any(|&w| w > v) {
            continue;
        }
        // Premier des maxima égaux seulement.
        if flux[a..i].contains(&v) {
            continue;
        }
        let (wa, wb) = (i.saturating_sub(win), (i + win + 1).min(n));
        let local_mean = (prefix[wb] - prefix[wa]) / (wb - wa) as f64;
        if f64::from(v) < local_mean + 0.5 * std {
            continue;
        }
        let t = i as f64 * HOP;
        match out.last() {
            Some(&last) if t - last < gap => {}
            _ => out.push(t),
        }
    }
    out
}

/// Hausse d'énergie (RMS linéaire) de `env` à l'instant d'indice `i` : maximum des 40 ms
/// suivantes moins la moyenne des 20 ms précédentes.
fn rise(env: &[f32], i: usize) -> f32 {
    let after = env[i.min(env.len())..(i + 8).min(env.len())]
        .iter()
        .copied()
        .fold(0.0f32, f32::max);
    let a = i.saturating_sub(4);
    let before = if i > a {
        env[a..i.min(env.len())].iter().sum::<f32>() / (i.min(env.len()) - a).max(1) as f32
    } else {
        0.0
    };
    (after - before).max(0.0)
}

/// Valeur au rang `q` (0–1) de `v`.
fn quantile(v: &[f32], q: f64) -> f32 {
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    s.get(((s.len() as f64 - 1.0) * q).round() as usize)
        .copied()
        .unwrap_or(0.0)
}

/// Frappes d'un morceau à partir de ses pistes séparées.
///
/// Batterie : les attaques candidates sont les pics du flux de trois bandes (sous 120 Hz,
/// 1,5–5 kHz, au-dessus de 8 kHz), fusionnés à 20 ms près. Chacune est classée par la hausse
/// d'énergie **linéaire** de chaque bande, rapportée à la hausse forte du morceau (95e
/// centile) : le flux logarithmique, insensible au niveau, prendrait une fuite d'une bande
/// voisine sur du silence pour une frappe. Grosse caisse : basses ≥ 30 % ; caisse claire :
/// médiums ≥ 35 % ; charleston : aigus ≥ 30 % sans médiums (sinon c'est une caisse claire).
pub fn detect(stems: &Stems) -> Hits {
    let r = f64::from(stems.sample_rate);
    let rate = stems.sample_rate;
    let drums = mono(&stems.drums);
    let env = |sig: &[f32], chain: &mut [Biquad]| rms_envelope(&filtered(sig, chain), rate);
    let low = env(
        &drums,
        &mut [Biquad::lowpass(r, 120.0), Biquad::lowpass(r, 120.0)],
    );
    let mid = env(
        &drums,
        &mut [
            Biquad::highpass(r, 1500.0),
            Biquad::highpass(r, 1500.0),
            Biquad::lowpass(r, 5000.0),
        ],
    );
    let high = env(
        &drums,
        &mut [Biquad::highpass(r, 8000.0), Biquad::highpass(r, 8000.0)],
    );
    let mut candidates: Vec<f64> = [&low, &mid, &high]
        .iter()
        .flat_map(|e| peaks(&onset_flux(e), 0.04))
        .collect();
    candidates.sort_by(f64::total_cmp);
    candidates.dedup_by(|b, a| *b - *a < 0.02);
    let idx = |t: f64| (t / HOP).round() as usize;
    let rises = |e: &[f32]| {
        candidates
            .iter()
            .map(|&t| rise(e, idx(t)))
            .collect::<Vec<_>>()
    };
    let (rl, rm, rh) = (rises(&low), rises(&mid), rises(&high));
    let (ql, qm, qh) = (
        quantile(&rl, 0.95).max(1e-9),
        quantile(&rm, 0.95).max(1e-9),
        quantile(&rh, 0.95).max(1e-9),
    );
    let mut hits = Hits::default();
    for (k, &t) in candidates.iter().enumerate() {
        let (l, m, h) = (rl[k] / ql, rm[k] / qm, rh[k] / qh);
        if l >= 0.3 {
            hits.kick.push(t);
        }
        if m >= 0.35 {
            hits.snare.push(t);
        } else if h >= 0.3 {
            hits.hat.push(t);
        }
    }
    // Basse et voix : enveloppe lissée (40 et 30 ms), l'ondulation d'une note tenue n'est pas
    // une attaque. Une note **élève durablement** le niveau : 50 ms puis 150 ms après
    // l'attaque, il dépasse celui des 50 ms d'avant d'au moins 25 % du niveau fort du morceau. Une fuite de
    // grosse caisse dans la piste de basse, brève, ne le fait pas, même sur une note tenue.
    let notes = |sig: &[f32], chain: &mut [Biquad], hops: usize, gap: f64| {
        let e = smooth(&env(sig, chain), hops);
        let hold = (0.15 / HOP).round() as usize;
        let level = quantile(&e, 0.95).max(1e-9);
        let mut kept: Vec<f64> = Vec::new();
        for t in peaks(&onset_flux(&e), 0.0).into_iter().filter(|&t| {
            let i = idx(t).min(e.len());
            let a = i.saturating_sub(10);
            let before = if i > a {
                e[a..i].iter().sum::<f32>() / (i - a) as f32
            } else {
                0.0
            };
            let at = |k: usize| e.get(i + k).copied().unwrap_or(0.0) - before;
            // Déjà là 50 ms après, toujours là 150 ms après.
            at(10) >= 0.25 * level && at(hold) >= 0.25 * level
        }) {
            // Intervalle minimal appliqué après le tri : une fausse attaque écartée ne masque
            // pas la vraie qui la suit.
            if kept.last().is_none_or(|&last| t - last >= gap) {
                kept.push(t);
            }
        }
        kept
    };
    hits.bass = notes(
        &mono(&stems.bass),
        &mut [Biquad::lowpass(r, 300.0)],
        4,
        0.12,
    );
    hits.voice = notes(
        &mono(&stems.vocals),
        &mut [Biquad::highpass(r, 150.0)],
        3,
        0.15,
    );
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// Bruit déterministe dans [−1, 1].
    fn noise(i: usize) -> f32 {
        let mut h = (i as u32).wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        (h % 20001) as f32 / 10000.0 - 1.0
    }

    /// Rappel et précision à ±25 ms.
    fn check(found: &[f64], truth: &[f64], name: &str) {
        let hit = |a: &[f64], b: &[f64]| {
            a.iter()
                .filter(|&&t| b.iter().any(|&u| (t - u).abs() < 0.025))
                .count() as f64
                / a.len().max(1) as f64
        };
        let (recall, precision) = (hit(truth, found), hit(found, truth));
        assert!(
            recall >= 0.9 && precision >= 0.9,
            "{name} : rappel {recall:.2}, précision {precision:.2}\ntrouvés {found:?}\nattendus {truth:?}"
        );
    }

    /// Morceau synthétique à 120 BPM, 4,25 s : grosse caisse sur chaque temps, caisse claire
    /// sur les temps 2 et 4, charleston sur les contretemps, basse toutes les 2 temps, voix
    /// sur des phrases décalées.
    #[test]
    fn hits_are_found_on_a_synthetic_groove() {
        let n = 17 * RATE as usize / 4;
        let tau = std::f32::consts::TAU;
        let t = |i: usize| i as f64 / f64::from(RATE);
        // 0,25 s de silence avant le premier temps.
        let pre = 0.25;
        let kicks: Vec<f64> = (0..7).map(|k| pre + f64::from(k) * 0.5).collect();
        let snares: Vec<f64> = (0..4).map(|k| pre + 0.5 + f64::from(k)).collect();
        let hats: Vec<f64> = (0..7).map(|k| pre + 0.25 + f64::from(k) * 0.5).collect();
        let basses: Vec<f64> = (0..4).map(|k| pre + f64::from(k)).collect();
        let voices = [pre + 0.35, pre + 1.6, pre + 2.85];
        let mut mix = vec![0.0f32; n];
        for (i, out) in mix.iter_mut().enumerate() {
            let ti = t(i);
            let mut v = 0.0f32;
            for &k in &kicks {
                let d = ti - k;
                if (0.0..0.4).contains(&d) {
                    let f = 50.0 + 100.0 * (-d / 0.03).exp();
                    v += 0.8 * (-d / 0.05).exp() as f32 * (tau * (f * d) as f32).sin();
                }
            }
            for &k in &snares {
                let d = ti - k;
                if (0.0..0.15).contains(&d) {
                    v += 0.4 * (-d / 0.04).exp() as f32 * noise(i);
                }
            }
            for &k in &hats {
                let d = ti - k;
                if (0.0..0.04).contains(&d) {
                    v += 0.25 * (-d / 0.01).exp() as f32 * (noise(i) - noise(i + 1));
                }
            }
            for &k in &basses {
                let d = ti - k;
                if (0.0..0.9).contains(&d) {
                    // Attaque de 10 ms, fin en fondu (pas de clic).
                    let env = (d / 0.01).min(1.0) * (-d / 0.6).exp() * ((0.9 - d) / 0.1).min(1.0);
                    v += 0.35 * env as f32 * (tau * 55.0 * d as f32).sin();
                }
            }
            for &k in &voices {
                let d = ti - k;
                if (0.0..0.7).contains(&d) {
                    let env = (d / 0.02).min(1.0) * if d > 0.6 { (0.7 - d) / 0.1 } else { 1.0 };
                    let ph = tau * 330.0 * d as f32 + 1.5 * (tau * 5.5 * d as f32).sin();
                    v += 0.25
                        * env as f32
                        * (ph.sin() + 0.5 * (2.0 * ph).sin() + 0.25 * (3.0 * ph).sin());
                }
            }
            *out = v;
        }
        let stems = crate::stems::separate(&[mix.clone(), mix], RATE);
        let h = detect(&stems);
        check(&h.kick, &kicks, "grosse caisse");
        check(&h.snare, &snares, "caisse claire");
        check(&h.hat, &hats, "charleston");
        check(&h.bass, &basses, "basse");
        check(&h.voice, &voices, "voix");
    }
}
