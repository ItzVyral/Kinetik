//! Tempo, phase, premier temps de la mesure, structure et vérification de la grille
//! (`docs/engine/audio-sync.md` §2, étapes 3–7, et les « leçons apprises » du §1).

use crate::bands::{BandAnalysis, HOP, flux_at};

/// Grille de temps détectée.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeatGrid {
    pub bpm: f64,
    /// Premier temps de la piste (s), dans `[0, période)`.
    pub first_beat: f64,
    /// Nombre de temps entre `first_beat` et le premier temps fort (0 ≤ · < `beats_per_bar`).
    pub downbeat_offset: u32,
    pub beats_per_bar: u32,
}

impl BeatGrid {
    pub fn period(&self) -> f64 {
        60.0 / self.bpm
    }

    /// Temps (s) du temps `k` (k = 0 : `first_beat`).
    pub fn beat_time(&self, k: f64) -> f64 {
        self.first_beat + k * self.period()
    }

    /// Position (en temps, fractionnaire) de l'instant `t`.
    pub fn beat_at(&self, t: f64) -> f64 {
        (t - self.first_beat) / self.period()
    }

    /// Début (s) de la mesure `bar` (1 = première mesure complète de la piste).
    pub fn bar_time(&self, bar: u32) -> f64 {
        let beats =
            f64::from(self.downbeat_offset) + f64::from(bar.saturating_sub(1) * self.beats_per_bar);
        self.beat_time(beats)
    }

    /// Mesure (1 = première) et temps dans la mesure (1–`beats_per_bar`) contenant `t`.
    pub fn bar_beat(&self, t: f64) -> (i64, u32) {
        let b = (self.beat_at(t) - f64::from(self.downbeat_offset)).floor() as i64;
        let per = i64::from(self.beats_per_bar.max(1));
        (b.div_euclid(per) + 1, b.rem_euclid(per) as u32 + 1)
    }
}

/// Lissage gaussien (σ = 1 pas) : rend la recherche de grille moins sensible au bruit.
fn smooth(flux: &[f32]) -> Vec<f32> {
    const K: [f32; 5] = [0.054, 0.244, 0.403, 0.244, 0.054];
    (0..flux.len())
        .map(|i| {
            K.iter()
                .enumerate()
                .map(|(j, k)| {
                    let idx = i as i64 + j as i64 - 2;
                    if idx < 0 {
                        0.0
                    } else {
                        flux.get(idx as usize).copied().unwrap_or(0.0) * k
                    }
                })
                .sum()
        })
        .collect()
}

/// Tempo grossier (étape 3) : autocorrélation du flux de 60 à 200 BPM par pas de 0,5, renforcée
/// par les multiples de la période ; l'ambiguïté double/moitié est levée vers 90–180 BPM.
pub fn coarse_bpm(flux: &[f32]) -> f64 {
    let mean = flux.iter().map(|&x| f64::from(x)).sum::<f64>() / flux.len().max(1) as f64;
    let f: Vec<f64> = flux.iter().map(|&x| f64::from(x) - mean).collect();
    let max_lag = (4.0 * 60.0 / 60.0 / HOP).ceil() as usize + 2;
    let acf: Vec<f64> = (0..=max_lag.min(f.len()))
        .map(|lag| f.iter().zip(&f[lag..]).map(|(a, b)| a * b).sum::<f64>())
        .collect();
    let acf_at = |lag: f64| {
        let i = lag.floor() as usize;
        let t = lag - i as f64;
        match (acf.get(i), acf.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * t,
            _ => 0.0,
        }
    };
    let score = |bpm: f64| {
        let lag = 60.0 / bpm / HOP;
        (1..=4)
            .map(|m| acf_at(lag * f64::from(m)) / f64::from(m))
            .sum::<f64>()
    };
    let mut best = (120.0, f64::MIN);
    let mut bpm = 60.0;
    while bpm <= 200.0 + 1e-9 {
        let s = score(bpm);
        if s > best.1 {
            best = (bpm, s);
        }
        bpm += 0.5;
    }
    let mut b = best.0;
    while b < 90.0 {
        b *= 2.0;
    }
    while b >= 180.0 {
        b /= 2.0;
    }
    b
}

/// Flux **moyen** sur les temps de la grille `(bpm, phase)` jusqu'à `end` secondes. Une somme
/// favoriserait les tempos rapides (plus de temps sur la piste, ~1 % par BPM à 144), biais qui
/// compte depuis que la recherche fine couvre plusieurs BPM.
fn grid_score(flux: &[f32], bpm: f64, phase: f64, end: f64) -> f64 {
    let period = 60.0 / bpm;
    let mut t = phase;
    let (mut s, mut n) = (0.0, 0u32);
    while t < end {
        s += flux_at(flux, t);
        n += 1;
        t += period;
    }
    if n == 0 { 0.0 } else { s / f64::from(n) }
}

/// Demi-largeur (BPM) de la recherche fine autour du tempo grossier. L'autocorrélation est
/// échantillonnée au pas d'analyse : une erreur d'un pas sur la période vaut `bpm² · HOP / 60`,
/// soit 1,7 BPM à 144 (« her », JVKE : grossier 142,5 pour 143,97). On couvre 1,5 pas, au moins
/// ±0,75 BPM.
fn refine_span(coarse: f64) -> f64 {
    (1.5 * coarse * coarse * HOP / 60.0).max(0.75)
}

/// Tempo fin et phase (étape 4) : recherche conjointe BPM (pas de 0,01, sur ± [`refine_span`]
/// autour du tempo grossier) × phase (pas de 5 ms) sur **toute** la piste, puis phase affinée à
/// 0,25 ms. Renvoie `(bpm, premier temps)`.
pub fn refine_grid(flux: &[f32], coarse: f64) -> (f64, f64) {
    let f = smooth(flux);
    let end = f.len() as f64 * HOP;
    let steps = (refine_span(coarse) / 0.01).ceil() as i32;
    let mut best = (coarse, 0.0, f64::MIN);
    for step in -steps..=steps {
        let bpm = coarse + f64::from(step) * 0.01;
        let period = 60.0 / bpm;
        let phases = (period / HOP).ceil() as usize;
        for j in 0..phases {
            let phase = j as f64 * HOP;
            let s = grid_score(&f, bpm, phase, end);
            if s > best.2 {
                best = (bpm, phase, s);
            }
        }
    }
    let (bpm, coarse_phase, _) = best;
    let mut fine = (coarse_phase, f64::MIN);
    for k in -20..=20 {
        let phase = coarse_phase + f64::from(k) * HOP / 20.0;
        let s = grid_score(&f, bpm, phase, end);
        if s > fine.1 {
            fine = (phase, s);
        }
    }
    let period = 60.0 / bpm;
    // Arrondi au 1/100 de BPM (la précision visée) sans perdre la phase.
    ((bpm * 100.0).round() / 100.0, fine.0.rem_euclid(period))
}

/// Somme d'un flux sur les temps, par position dans la mesure.
fn beat_sums(flux: &[f32], bpm: f64, first_beat: f64, per: u32) -> Vec<f64> {
    let f = smooth(flux);
    let period = 60.0 / bpm;
    let end = f.len() as f64 * HOP;
    let mut sums = vec![0.0; per.max(1) as usize];
    let mut k = 0usize;
    loop {
        let t = first_beat + k as f64 * period;
        if t >= end {
            break;
        }
        let n = sums.len();
        sums[k % n] += flux_at(&f, t);
        k += 1;
    }
    sums
}

/// Premier temps fort (étape 5). En 4/4, la caisse claire (médiums) marque les temps 2 et 4 :
/// la paire de positions la plus chargée en médiums est le contretemps, et le temps fort est,
/// dans l'autre paire, celui qui porte le plus de grosse caisse (basses). Sans contretemps net
/// (écart < 10 %), ou hors 4/4, la position la plus chargée en basses l'emporte.
pub fn downbeat_offset(
    low_flux: &[f32],
    mid_flux: &[f32],
    bpm: f64,
    first_beat: f64,
    beats_per_bar: u32,
) -> u32 {
    let per = beats_per_bar.max(1);
    let low = beat_sums(low_flux, bpm, first_beat, per);
    let argmax = |v: &[f64], c: &[u32]| {
        c.iter()
            .copied()
            .max_by(|&a, &b| v[a as usize].total_cmp(&v[b as usize]))
            .unwrap_or(0)
    };
    if per == 4 {
        let mid = beat_sums(mid_flux, bpm, first_beat, per);
        let (odd, even) = (mid[1] + mid[3], mid[0] + mid[2]);
        if odd > 1.1 * even {
            return argmax(&low, &[0, 2]);
        }
        if even > 1.1 * odd {
            return argmax(&low, &[1, 3]);
        }
    }
    argmax(&low, &(0..per).collect::<Vec<_>>())
}

/// Section détectée (étape 6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    /// Mesure de début (1 = première mesure complète).
    pub bar: u32,
    pub time: f64,
    /// Énergie moyenne (large bande, log) de la section, pour la colorer.
    pub energy: f64,
}

/// Carte de structure : énergie (log) par mesure et par bande, chaque bande ramenée à son écart
/// type sur la piste (un changement de timbre compte autant qu'une coupure des basses) ; rupture
/// entre les 4 mesures qui précèdent et les 4 qui suivent ; les pics proéminents découpent la
/// piste.
pub fn structure(bands: &BandAnalysis, grid: &BeatGrid) -> Vec<Section> {
    let end = bands.wide.len() as f64 * HOP;
    let bar_len = grid.period() * f64::from(grid.beats_per_bar);
    let mut feats: Vec<[f64; 3]> = Vec::new();
    let mut bar = 1;
    loop {
        let t0 = grid.bar_time(bar);
        if t0 + bar_len > end {
            break;
        }
        let mean = |env: &[f32]| {
            let (a, b) = (
                (t0 / HOP).round() as usize,
                ((t0 + bar_len) / HOP).round() as usize,
            );
            let s = &env[a.min(env.len())..b.min(env.len())];
            (1e-6 + s.iter().map(|&x| f64::from(x)).sum::<f64>() / s.len().max(1) as f64).ln()
        };
        feats.push([mean(&bands.low), mean(&bands.mid), mean(&bands.wide)]);
        bar += 1;
    }
    const W: usize = 4;
    let n = feats.len();
    let mut spread = [0.0; 3];
    for (k, sp) in spread.iter_mut().enumerate() {
        let m = feats.iter().map(|f| f[k]).sum::<f64>() / n.max(1) as f64;
        let v = feats.iter().map(|f| (f[k] - m).powi(2)).sum::<f64>() / n.max(1) as f64;
        *sp = v.sqrt().max(1e-6);
    }
    let mut novelty = vec![0.0; n];
    for (b, nv) in novelty
        .iter_mut()
        .enumerate()
        .take(n.saturating_sub(W))
        .skip(W)
    {
        let avg = |r: std::ops::Range<usize>| {
            let mut m = [0.0; 3];
            for f in &feats[r] {
                for k in 0..3 {
                    m[k] += f[k] / W as f64;
                }
            }
            m
        };
        let (a, c) = (avg(b - W..b), avg(b..b + W));
        *nv = (0..3).map(|k| (a[k] - c[k]).abs() / spread[k]).sum();
    }
    let valid: Vec<f64> = novelty.iter().copied().filter(|v| *v > 0.0).collect();
    let mean = valid.iter().sum::<f64>() / valid.len().max(1) as f64;
    let sd =
        (valid.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / valid.len().max(1) as f64).sqrt();
    // Pics : maximum local (± 2 mesures), au-dessus de la moyenne, qui dépasse d'au moins
    // 0,75 écart type le plus haut des deux creux voisins (± 4 mesures). La proéminence garde
    // les changements de timbre modestes mais francs, et ignore les plateaux.
    let mut cuts = vec![0usize];
    for b in 1..n {
        let v = novelty[b];
        let lo = b.saturating_sub(2);
        let hi = (b + 3).min(n);
        if v <= mean || (lo..hi).any(|j| j != b && novelty[j] > v) {
            continue;
        }
        let left = novelty[b.saturating_sub(4)..b]
            .iter()
            .copied()
            .fold(f64::MAX, f64::min);
        let right = novelty[b + 1..(b + 5).min(n)]
            .iter()
            .copied()
            .fold(f64::MAX, f64::min);
        let base = match (left == f64::MAX, right == f64::MAX) {
            (true, true) => 0.0,
            (true, false) => right,
            (false, true) => left,
            (false, false) => left.max(right),
        };
        if v - base > 0.75 * sd {
            cuts.push(b);
        }
    }
    cuts.sort_unstable();
    cuts.iter()
        .enumerate()
        .map(|(i, &c)| {
            let stop = cuts.get(i + 1).copied().unwrap_or(n);
            let energy = feats[c..stop.max(c + 1).min(n.max(c + 1))]
                .iter()
                .map(|f| f[2])
                .sum::<f64>()
                / (stop.saturating_sub(c)).max(1) as f64;
            Section {
                bar: c as u32 + 1,
                time: grid.bar_time(c as u32 + 1),
                energy,
            }
        })
        .collect()
}

/// Écart entre un temps de la grille et l'attaque la plus proche (étape 7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeatCheck {
    pub beat: usize,
    pub time: f64,
    /// Attaque − temps de la grille (s).
    pub offset: f64,
}

/// Seuil de dérive signalé par l'interface (s).
pub const DRIFT_WARNING: f64 = 0.015;

/// Pic de flux le plus proche de chaque temps (± 60 ms) : `(temps, instant du temps, instant
/// du pic, hauteur)`, instant affiné au sous-pas (sommet de la parabole des trois voisins).
fn beat_peaks(flux: &[f32], grid: &BeatGrid) -> Vec<(usize, f64, f64, f64)> {
    const SEARCH: f64 = 0.060;
    let end = flux.len() as f64 * HOP;
    let mut peaks = Vec::new();
    let mut k = 0usize;
    loop {
        let t = grid.beat_time(k as f64);
        if t >= end {
            break;
        }
        let (a, b) = (
            ((t - SEARCH) / HOP).floor().max(1.0) as usize,
            (((t + SEARCH) / HOP).ceil() as usize).min(flux.len()),
        );
        if let Some(i) = (a..b).max_by(|&x, &y| flux[x].total_cmp(&flux[y])) {
            let (l, c, r) = (
                f64::from(flux[i - 1]),
                f64::from(flux[i]),
                flux.get(i + 1).copied().map_or(0.0, f64::from),
            );
            let den = l - 2.0 * c + r;
            let d = if den.abs() > 1e-12 {
                (0.5 * (l - r) / den).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            peaks.push((k, t, (i as f64 + d + 0.5) * HOP, c));
        }
        k += 1;
    }
    peaks
}

/// Pour chaque temps portant une attaque nette (pic du flux au-dessus de la médiane des pics,
/// à ±60 ms), son décalage à la grille.
pub fn verify(flux: &[f32], grid: &BeatGrid) -> Vec<BeatCheck> {
    let peaks = beat_peaks(flux, grid);
    let mut heights: Vec<f64> = peaks.iter().map(|p| p.3).collect();
    heights.sort_by(f64::total_cmp);
    let median = heights.get(heights.len() / 2).copied().unwrap_or(0.0);
    peaks
        .into_iter()
        .filter(|p| p.3 > median && p.3 > 0.0)
        .map(|(beat, time, at, _)| BeatCheck {
            beat,
            time,
            offset: at - time,
        })
        .collect()
}

/// Ajustement final par moindres carrés `t = a + k·T` sur les attaques nettes proches de la
/// grille (± 30 ms) : sur un extrait court, plusieurs tempos tiennent dans la largeur des pics
/// et la recherche exhaustive ne départage pas ; les instants mesurés, si. Tempo arrondi au
/// 1/100, phase recalculée pour ce tempo.
pub fn fit_to_onsets(flux: &[f32], bpm: f64, first_beat: f64) -> (f64, f64) {
    let grid = BeatGrid {
        bpm,
        first_beat,
        downbeat_offset: 0,
        beats_per_bar: 4,
    };
    // Toutes les attaques nettes (> 25 % de la plus forte), pas seulement celles au-dessus de
    // la médiane : des tics d'égale force sont tous utiles à l'ajustement.
    let peaks = beat_peaks(flux, &grid);
    let max = peaks.iter().map(|p| p.3).fold(0.0, f64::max);
    let pts: Vec<(f64, f64)> = peaks
        .iter()
        .filter(|p| p.3 > 0.25 * max && (p.2 - p.1).abs() < 0.030)
        .map(|p| (p.0 as f64, p.2))
        .collect();
    if pts.len() < 4 {
        return (bpm, first_beat);
    }
    let n = pts.len() as f64;
    let (mk, mt) = (
        pts.iter().map(|p| p.0).sum::<f64>() / n,
        pts.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let skk: f64 = pts.iter().map(|p| (p.0 - mk).powi(2)).sum();
    if skk <= 0.0 {
        return (bpm, first_beat);
    }
    let period = pts.iter().map(|p| (p.0 - mk) * (p.1 - mt)).sum::<f64>() / skk;
    let fitted = (60.0 / period * 100.0).round() / 100.0;
    // On ne quitte pas la fenêtre de la recherche fine (protection contre un ajustement aberrant).
    if !period.is_finite() || (fitted - bpm).abs() > 0.75 {
        return (bpm, first_beat);
    }
    let period = 60.0 / fitted;
    // Phase moyenne des attaques pour le tempo arrondi.
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |(x, y), p| {
        let a = std::f64::consts::TAU * (p.1 / period);
        (x + a.cos(), y + a.sin())
    });
    let phase = (sy.atan2(sx) / std::f64::consts::TAU).rem_euclid(1.0) * period;
    (fitted, phase)
}

/// Analyse complète d'une piste.
#[derive(Debug, Clone)]
pub struct TrackAnalysis {
    pub duration: f64,
    pub coarse_bpm: f64,
    pub grid: BeatGrid,
    pub sections: Vec<Section>,
    pub checks: Vec<BeatCheck>,
}

impl TrackAnalysis {
    pub fn new(mono: &[f32], rate: u32) -> Self {
        let bands = BandAnalysis::new(mono, rate);
        let coarse = coarse_bpm(&bands.flux);
        let (bpm, first_beat) = refine_grid(&bands.flux, coarse);
        let (bpm, first_beat) = fit_to_onsets(&bands.flux, bpm, first_beat);
        let downbeat = downbeat_offset(&bands.low_flux, &bands.mid_flux, bpm, first_beat, 4);
        let grid = BeatGrid {
            bpm,
            first_beat,
            downbeat_offset: downbeat,
            beats_per_bar: 4,
        };
        let sections = structure(&bands, &grid);
        let checks = verify(&bands.flux, &grid);
        Self {
            duration: mono.len() as f64 / f64::from(rate.max(1)),
            coarse_bpm: coarse,
            grid,
            sections,
            checks,
        }
    }

    /// Médiane des écarts absolus (s).
    pub fn median_abs_offset(&self) -> f64 {
        let mut v: Vec<f64> = self.checks.iter().map(|c| c.offset.abs()).collect();
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Piste synthétique : grosse caisse (60 Hz amortie) sur les temps forts, clic aigu sur
    /// chaque temps, au tempo `bpm` avec un premier temps à `first`.
    fn click_track(bpm: f64, first: f64, seconds: f64, rate: u32) -> Vec<f32> {
        let r = f64::from(rate);
        let n = (seconds * r) as usize;
        let mut s = vec![0.0f32; n];
        let period = 60.0 / bpm;
        let mut k = 0;
        loop {
            let t0 = first + f64::from(k) * period;
            if t0 >= seconds {
                break;
            }
            let i0 = (t0 * r).round() as usize;
            let strong = k % 4 == 1;
            for i in 0..(0.12 * r) as usize {
                let Some(x) = s.get_mut(i0 + i) else { break };
                let t = i as f64 / r;
                let hat = (std::f64::consts::TAU * 3000.0 * t).sin() * (-t * 120.0).exp() * 0.3;
                let kick = if strong {
                    (std::f64::consts::TAU * 60.0 * t).sin() * (-t * 25.0).exp() * 0.8
                } else {
                    0.0
                };
                *x += (hat + kick) as f32;
            }
            k += 1;
        }
        s
    }

    #[test]
    fn grid_arithmetic() {
        let g = BeatGrid {
            bpm: 120.0,
            first_beat: 0.25,
            downbeat_offset: 1,
            beats_per_bar: 4,
        };
        assert_eq!(g.period(), 0.5);
        assert_eq!(g.beat_time(2.0), 1.25);
        assert_eq!(g.bar_time(1), 0.75);
        assert_eq!(g.bar_time(3), 4.75);
        assert_eq!(g.bar_beat(0.75), (1, 1));
        assert_eq!(g.bar_beat(1.3), (1, 2));
        assert_eq!(g.bar_beat(0.3), (0, 4));
    }

    #[test]
    fn detects_tempo_phase_and_downbeat() {
        let rate = 22_050;
        let audio = click_track(117.0, 0.37, 60.0, rate);
        let a = TrackAnalysis::new(&audio, rate);
        assert!(
            (a.coarse_bpm - 117.0).abs() <= 1.0,
            "grossier {}",
            a.coarse_bpm
        );
        assert!((a.grid.bpm - 117.0).abs() < 0.015, "fin {}", a.grid.bpm);
        // Un temps à 0,37 s + k·période : écart de phase < 3 ms.
        let k = a.grid.beat_at(0.37 + 40.0 * 60.0 / 117.0).round();
        let err = a.grid.beat_time(k) - (0.37 + 40.0 * 60.0 / 117.0);
        assert!(err.abs() < 0.003, "phase {err}");
        // Grosse caisse sur les temps k ≡ 1 (mod 4).
        assert_eq!(a.grid.bar_beat(0.37 + 60.0 / 117.0 + 0.01).1, 1);
        assert!(a.median_abs_offset() < 0.003);
        assert!(!a.checks.is_empty());
    }

    #[test]
    fn grid_score_is_unbiased_by_tempo() {
        // Flux uniforme : aucun tempo ne doit l'emporter (une somme croîtrait avec le BPM).
        let flux = vec![1.0f32; 12_000];
        let end = flux.len() as f64 * HOP;
        let (slow, fast) = (
            grid_score(&flux, 142.0, 0.1, end),
            grid_score(&flux, 146.0, 0.1, end),
        );
        assert!(
            (slow - 1.0).abs() < 1e-9 && (fast - 1.0).abs() < 1e-9,
            "{slow} {fast}"
        );
        assert_eq!(grid_score(&flux, 120.0, end + 1.0, end), 0.0);
    }

    #[test]
    fn refine_covers_coarse_lag_error() {
        // « her » (JVKE) : tempo grossier 142,5 pour 143,97 réels. Un pas d'autocorrélation
        // (5 ms) vaut 1,7 BPM à 144, et la recherche fine à ±0,75 BPM s'arrêtait à 143,25.
        assert!(refine_span(144.0) > 144.0 * 144.0 * HOP / 60.0);
        let rate = 22_050;
        let bands = BandAnalysis::new(&click_track(143.97, 0.2, 60.0, rate), rate);
        let (bpm, first) = refine_grid(&bands.flux, 142.5);
        assert!((bpm - 143.97).abs() < 0.015, "fin {bpm}");
        assert!((first - 0.2).abs() < 0.003, "phase {first}");
    }

    #[test]
    fn backbeat_disambiguates_downbeat() {
        let rate = 22_050u32;
        let r = f64::from(rate);
        let (bpm, first) = (120.0, 0.2);
        let mut s = vec![0.0f32; (40.0 * r) as usize];
        for k in 0..78 {
            let i0 = ((first + f64::from(k) * 0.5) * r) as usize;
            // Mesures commençant aux temps k ≡ 2 (mod 4) : grosse caisse sur 1 et 4 (à égalité),
            // caisse claire (bruit filtré par la bande médiums) sur 2 et 4.
            let pos = (k + 2) % 4;
            let kick = pos == 0 || pos == 3;
            let snare = pos == 1 || pos == 3;
            let mut seed = 12345u32.wrapping_add(k as u32);
            for i in 0..(0.12 * r) as usize {
                let Some(x) = s.get_mut(i0 + i) else { break };
                let t = i as f64 / r;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = f64::from(seed >> 8) / f64::from(1u32 << 24) * 2.0 - 1.0;
                let mut v = 0.0;
                if kick {
                    v += (std::f64::consts::TAU * 60.0 * t).sin() * (-t * 25.0).exp() * 0.8;
                }
                if snare {
                    v += noise * (-t * 40.0).exp() * 0.5;
                }
                *x += v as f32;
            }
        }
        let a = TrackAnalysis::new(&s, rate);
        assert!((a.grid.bpm - bpm).abs() < 0.015);
        // Premier temps fort : k = 2 → 1,2 s.
        let downbeat = a.grid.bar_time(1);
        assert!(
            ((downbeat - 1.2) / 2.0).fract().abs() < 0.01
                || ((downbeat - 1.2) / 2.0).fract().abs() > 0.99,
            "{downbeat}"
        );
    }

    #[test]
    fn half_and_double_tempo_fold_into_range() {
        let rate = 22_050;
        // 140 BPM n'est pas pris pour 70 (moitié) ni 280 (double).
        let a = TrackAnalysis::new(&click_track(140.0, 0.1, 40.0, rate), rate);
        assert!((a.grid.bpm - 140.0).abs() < 0.015, "{}", a.grid.bpm);
    }

    #[test]
    fn structure_finds_energy_change() {
        let rate = 22_050;
        let bpm = 120.0;
        let mut audio = click_track(bpm, 0.0, 64.0, rate);
        // À partir de la mesure 17 (32 s), un bourdon fort s'ajoute.
        for (i, x) in audio.iter_mut().enumerate() {
            let t = i as f64 / f64::from(rate);
            if t >= 32.0 {
                *x += (0.4 * (std::f64::consts::TAU * 2000.0 * t).sin()) as f32;
            }
        }
        let a = TrackAnalysis::new(&audio, rate);
        assert!(
            a.sections.iter().any(|s| (s.time - 32.0).abs() < 2.1),
            "{:?}",
            a.sections
        );
    }
}
