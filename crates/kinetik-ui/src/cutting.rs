//! Mode montage (phase 20) : les calques métrage et précomp vus comme des clips sur des pistes,
//! avec les outils d'un logiciel de montage (Premiere : B, N, Y, U, C).
//!
//! - **Pistes** : chaque clip va sur la piste la plus basse où il ne chevauche aucun autre,
//!   en partant du bas de la pile (le calque le plus bas est sur V1).
//! - **Ripple** (B) : rogner un bord décale tous les clips qui suivent sur la piste ; pas de
//!   trou, pas de chevauchement.
//! - **Roll** (N) : déplacer une coupe entre deux clips voisins (fin du premier et début du
//!   second ensemble) ; la durée totale ne change pas.
//! - **Slip** (Y) : faire glisser le contenu dans le clip (autre passage du média) sans bouger
//!   le clip.
//! - **Slide** (U) : déplacer le clip entre ses voisins, qui s'allongent ou raccourcissent.
//! - **Lame** (C) : couper un clip en deux (Ctrl+Maj+D d'AE).

use crate::edit;
use kinetik_core::{Composition, Layer, LayerKind, Tempo};

/// Clip du mode montage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    /// Indice du calque.
    pub layer: usize,
    /// Piste (0 = V1, en bas).
    pub track: usize,
    pub start: f64,
    pub end: f64,
}

/// Calque montable : métrage ou précomp.
pub fn is_clip(l: &Layer) -> bool {
    matches!(l.kind, LayerKind::Footage(_) | LayerKind::Comp(_))
}

/// Clips de la comp répartis sur des pistes (du bas de la pile vers le haut).
pub fn clips(comp: &Composition) -> Vec<Clip> {
    let tempo = comp.tempo;
    let mut tracks: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut out = Vec::new();
    for (i, l) in comp.layers.iter().enumerate().rev() {
        if !is_clip(l) {
            continue;
        }
        let (a, b) = (
            l.in_time(tempo.as_ref()),
            l.out_time(tempo.as_ref(), comp.duration),
        );
        let free = |t: &Vec<(f64, f64)>| t.iter().all(|&(x, y)| b <= x + 1e-9 || a >= y - 1e-9);
        let track = match tracks.iter().position(free) {
            Some(k) => k,
            None => {
                tracks.push(Vec::new());
                tracks.len() - 1
            }
        };
        tracks[track].push((a, b));
        out.push(Clip {
            layer: i,
            track,
            start: a,
            end: b,
        });
    }
    out
}

fn shift(l: &mut Layer, dt: f64, tempo: Option<&Tempo>, dur: f64) {
    edit::shift_layer(l, dt, tempo, dur);
}

/// Clips de la même piste que `layer` qui commencent après lui (à sa fin ou plus tard).
fn after(comp: &Composition, layer: usize) -> Vec<usize> {
    let all = clips(comp);
    let Some(me) = all.iter().find(|c| c.layer == layer).copied() else {
        return Vec::new();
    };
    all.iter()
        .filter(|c| c.track == me.track && c.layer != layer && c.start >= me.end - 1e-9)
        .map(|c| c.layer)
        .collect()
}

/// Ripple sur la fin du clip : la fin bouge de `dt`, les clips suivants de la piste aussi.
pub fn ripple_out(comp: &mut Composition, layer: usize, dt: f64) {
    let tempo = comp.tempo;
    let dur = comp.duration;
    let later = after(comp, layer);
    let Some(l) = comp.layers.get_mut(layer) else {
        return;
    };
    let (a, b) = (l.in_time(tempo.as_ref()), l.out_time(tempo.as_ref(), dur));
    let dt = dt.max(a - b + 1e-3);
    edit::trim_out(l, b + dt, tempo.as_ref());
    for i in later {
        if let Some(o) = comp.layers.get_mut(i) {
            shift(o, dt, tempo.as_ref(), dur);
        }
    }
}

/// Ripple sur le début du clip : `dt` > 0 retire `dt` secondes au début (le clip garde sa
/// place, son contenu commence plus loin, et lui et les clips suivants reculent de `dt`).
pub fn ripple_in(comp: &mut Composition, layer: usize, dt: f64) {
    let tempo = comp.tempo;
    let dur = comp.duration;
    let later = after(comp, layer);
    let Some(l) = comp.layers.get_mut(layer) else {
        return;
    };
    let (a, b) = (l.in_time(tempo.as_ref()), l.out_time(tempo.as_ref(), dur));
    let dt = dt.min(b - a - 1e-3);
    // Contenu décalé de dt (slip), puis fin ramenée de dt : le début reste en place.
    let start = l.start_time(tempo.as_ref());
    edit::set_comp_time(&mut l.start, &mut l.start_beats, start - dt, tempo.as_ref());
    edit::trim_out(l, b - dt, tempo.as_ref());
    for i in later {
        if let Some(o) = comp.layers.get_mut(i) {
            shift(o, -dt, tempo.as_ref(), dur);
        }
    }
}

/// Roll : la coupe entre `left` (qui finit) et `right` (qui commence) bouge de `dt`.
pub fn roll(comp: &mut Composition, left: usize, right: usize, dt: f64) {
    let tempo = comp.tempo;
    let dur = comp.duration;
    let (Some(l), Some(r)) = (comp.layers.get(left), comp.layers.get(right)) else {
        return;
    };
    let (la, cut, rb) = (
        l.in_time(tempo.as_ref()),
        l.out_time(tempo.as_ref(), dur),
        r.out_time(tempo.as_ref(), dur),
    );
    let t = (cut + dt).clamp(la + 1e-3, rb - 1e-3);
    edit::trim_out(&mut comp.layers[left], t, tempo.as_ref());
    edit::trim_in(&mut comp.layers[right], t, tempo.as_ref());
}

/// Slip : le contenu du clip glisse de `dt` (positif : on voit un passage plus ancien).
pub fn slip(comp: &mut Composition, layer: usize, dt: f64) {
    let tempo = comp.tempo;
    if let Some(l) = comp.layers.get_mut(layer) {
        let s = l.start_time(tempo.as_ref());
        edit::set_comp_time(&mut l.start, &mut l.start_beats, s + dt, tempo.as_ref());
    }
}

/// Voisins d'un clip sur sa piste : (celui qui finit à son début, celui qui commence à sa fin).
pub fn neighbours(comp: &Composition, layer: usize) -> (Option<usize>, Option<usize>) {
    let all = clips(comp);
    let Some(me) = all.iter().find(|c| c.layer == layer).copied() else {
        return (None, None);
    };
    let near = |x: f64, y: f64| (x - y).abs() < 1e-6;
    let left = all
        .iter()
        .find(|c| c.track == me.track && c.layer != layer && near(c.end, me.start))
        .map(|c| c.layer);
    let right = all
        .iter()
        .find(|c| c.track == me.track && c.layer != layer && near(c.start, me.end))
        .map(|c| c.layer);
    (left, right)
}

/// Slide : le clip se déplace de `dt` entre ses voisins, qui s'adaptent (le voisin de gauche
/// finit plus tard ou plus tôt, celui de droite commence d'autant).
pub fn slide(comp: &mut Composition, layer: usize, dt: f64) {
    let tempo = comp.tempo;
    let dur = comp.duration;
    let (left, right) = neighbours(comp, layer);
    let Some(me) = comp.layers.get(layer) else {
        return;
    };
    let (a, b) = (me.in_time(tempo.as_ref()), me.out_time(tempo.as_ref(), dur));
    // Les voisins gardent au moins une milliseconde.
    let mut dt = dt;
    if let Some(l) = left.and_then(|i| comp.layers.get(i)) {
        dt = dt.max(l.in_time(tempo.as_ref()) + 1e-3 - a);
    }
    if let Some(r) = right.and_then(|i| comp.layers.get(i)) {
        dt = dt.min(r.out_time(tempo.as_ref(), dur) - 1e-3 - b);
    }
    shift(&mut comp.layers[layer], dt, tempo.as_ref(), dur);
    if let Some(i) = left {
        edit::trim_out(&mut comp.layers[i], a + dt, tempo.as_ref());
    }
    if let Some(i) = right {
        edit::trim_in(&mut comp.layers[i], b + dt, tempo.as_ref());
    }
}

/// Lame : coupe le clip à `t` ; renvoie l'indice de la seconde partie.
pub fn blade(comp: &mut Composition, layer: usize, t: f64) -> Option<usize> {
    edit::split_layer(comp, layer, t)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;
    use kinetik_core::FrameRate;

    /// Trois plans de 2 s bout à bout (A 0–2, B 2–4, C 4–6), plus un plan D au-dessus de B
    /// (2,5–3,5), qui va sur la piste 2.
    fn edit() -> Composition {
        let mut c = Composition::new("c", (1920, 1080), FrameRate::FPS_30, 10.0);
        for (name, a, b) in [
            ("A", 0.0, 2.0),
            ("B", 2.0, 4.0),
            ("C", 4.0, 6.0),
            ("D", 2.5, 3.5),
        ] {
            let mut l = Layer::new(name, LayerKind::Footage("m".into()));
            edit::trim_in(&mut l, a, None);
            edit::trim_out(&mut l, b, None);
            edit::set_comp_time(&mut l.start, &mut l.start_beats, a - 10.0, None);
            edit::insert_layer(&mut c, l);
        }
        c
    }

    fn idx(c: &Composition, name: &str) -> usize {
        c.layers.iter().position(|l| l.name == name).unwrap()
    }

    fn span(c: &Composition, name: &str) -> (f64, f64) {
        let l = &c.layers[idx(c, name)];
        (l.in_time(None), l.out_time(None, c.duration))
    }

    fn close(a: (f64, f64), b: (f64, f64)) {
        assert!(
            (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
            "{a:?} ≠ {b:?}"
        );
    }

    #[test]
    fn clips_are_packed_on_tracks() {
        let c = edit();
        let all = clips(&c);
        let track = |n: &str| all.iter().find(|x| x.layer == idx(&c, n)).unwrap().track;
        assert_eq!((track("A"), track("B"), track("C")), (0, 0, 0));
        assert_eq!(track("D"), 1);
    }

    #[test]
    fn ripple_shifts_the_rest_of_the_track() {
        let mut c = edit();
        let b = idx(&c, "B");
        ripple_out(&mut c, b, -0.5);
        close(span(&c, "B"), (2.0, 3.5));
        close(span(&c, "C"), (3.5, 5.5));
        // D est sur une autre piste : il ne bouge pas.
        close(span(&c, "D"), (2.5, 3.5));
        // Ripple du début de C : 0,5 s retirée, C reste collé à B.
        let cc = idx(&c, "C");
        let before = c.layers[cc].local_time(3.5, None);
        ripple_in(&mut c, cc, 0.5);
        close(span(&c, "C"), (3.5, 5.0));
        assert!((c.layers[cc].local_time(3.5, None) - (before + 0.5)).abs() < 1e-9);
    }

    #[test]
    fn roll_moves_the_cut_only() {
        let mut c = edit();
        let (a, b) = (idx(&c, "A"), idx(&c, "B"));
        let content = c.layers[b].local_time(3.0, None);
        roll(&mut c, a, b, 0.4);
        close(span(&c, "A"), (0.0, 2.4));
        close(span(&c, "B"), (2.4, 4.0));
        // Le contenu de B ne bouge pas.
        assert!((c.layers[b].local_time(3.0, None) - content).abs() < 1e-9);
    }

    #[test]
    fn slip_changes_the_content_not_the_place() {
        let mut c = edit();
        let b = idx(&c, "B");
        let content = c.layers[b].local_time(3.0, None);
        slip(&mut c, b, 0.25);
        close(span(&c, "B"), (2.0, 4.0));
        assert!((c.layers[b].local_time(3.0, None) - (content - 0.25)).abs() < 1e-9);
    }

    #[test]
    fn slide_moves_the_clip_between_its_neighbours() {
        let mut c = edit();
        let b = idx(&c, "B");
        assert_eq!(neighbours(&c, b), (Some(idx(&c, "A")), Some(idx(&c, "C"))));
        slide(&mut c, b, 0.5);
        close(span(&c, "A"), (0.0, 2.5));
        close(span(&c, "B"), (2.5, 4.5));
        close(span(&c, "C"), (4.5, 6.0));
    }

    #[test]
    fn blade_splits_a_clip() {
        let mut c = edit();
        let b = idx(&c, "B");
        blade(&mut c, b, 3.0).unwrap();
        let parts: Vec<(f64, f64)> = c
            .layers
            .iter()
            .filter(|l| l.name.starts_with('B'))
            .map(|l| (l.in_time(None), l.out_time(None, 10.0)))
            .collect();
        assert_eq!(parts.len(), 2);
        assert!(
            parts.contains(&(2.0, 3.0)) && parts.contains(&(3.0, 4.0)),
            "{parts:?}"
        );
    }
}
