//! Graph editor (`03-graph-editor-easing.md` §1–2, §5) : courbe de valeur ou de vitesse de la
//! propriété sélectionnée, poignées AE (influence, vitesse), bibliothèque de courbes.

use super::State;
use super::theme::{ACCENT, KEY_SELECTED};
use crate::doc::KeyRef;
use crate::props::{self, PropKind};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, UiBuilder, Vec2};
use kinetik_core::{Composition, Ease, EasingFn};

/// État du graph editor.
#[derive(Debug, Clone, Default)]
pub struct GraphState {
    /// Vitesse plutôt que valeur.
    pub speed: bool,
    /// Courbe copiée : (sortie de la clé, entrée de la suivante).
    copied: Option<(Ease, Ease)>,
    drag: Option<Handle>,
    /// Plage verticale figée pendant un glisser.
    frozen: Option<(f64, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Handle {
    Key(usize),
    Out(usize),
    In(usize),
}

/// Courbes en un clic (§2 et §3).
const LIBRARY: [(&str, CurveKind); 9] = [
    ("Linéaire", CurveKind::Linear),
    ("Easy Ease", CurveKind::Bezier(100.0 / 3.0)),
    ("Ease pro 80 %", CurveKind::Bezier(80.0)),
    ("outExpo", CurveKind::Named(EasingFn::OutExpo)),
    ("outQuint", CurveKind::Named(EasingFn::OutQuint)),
    ("outBack", CurveKind::Named(EasingFn::OutBack)),
    ("inOutCubic", CurveKind::Named(EasingFn::InOutCubic)),
    ("Snap", CurveKind::Css(0.16, 1.0, 0.3, 1.0)),
    ("Maintien", CurveKind::Hold),
];

#[derive(Debug, Clone, Copy)]
enum CurveKind {
    Linear,
    Bezier(f64),
    Named(EasingFn),
    Css(f64, f64, f64, f64),
    Hold,
}

impl CurveKind {
    /// (sortie de K0, entrée de K1).
    fn eases(self) -> (Ease, Ease) {
        match self {
            CurveKind::Linear => (Ease::Linear, Ease::Linear),
            CurveKind::Bezier(inf) => {
                let e = Ease::Bezier {
                    influence: inf,
                    speed: 0.0,
                };
                (e, e)
            }
            CurveKind::Named(f) => (Ease::Named(f), Ease::Linear),
            CurveKind::Css(a, b, c, d) => (Ease::CubicBezier(a, b, c, d), Ease::Linear),
            CurveKind::Hold => (Ease::Hold, Ease::Linear),
        }
    }
}

/// Applique une courbe aux segments qui partent des clés sélectionnées de la propriété.
fn apply_curve(
    s: &mut State,
    layer: usize,
    id: &props::PropId,
    keys: &[usize],
    (out, inn): (Ease, Ease),
) {
    s.doc.edit("Courbe", |c| {
        if let Some(p) = c.layers.get_mut(layer).and_then(|l| props::prop_mut(l, id)) {
            let n = p.key_times(None).len();
            for &k in keys {
                if k + 1 < n {
                    p.set_eases(k, None, Some(out));
                    p.set_eases(k + 1, Some(inn), None);
                }
            }
        }
    });
}

pub fn ui(ui: &mut egui::Ui, s: &mut State, comp: &Composition, rect: Rect, t0: f32, pps: f32) {
    if !rect.is_finite() || rect.width() > 20_000.0 {
        return;
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(0x19, 0x19, 0x1C));
    let Some((layer_i, id, prop)) = super::timeline::selected_prop(s, comp) else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Cliquez sur le nom d'une propriété pour afficher sa courbe",
            FontId::proportional(13.0),
            Color32::GRAY,
        );
        return;
    };
    if prop.kind() == PropKind::Color {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Courbe non disponible pour une couleur",
            FontId::proportional(13.0),
            Color32::GRAY,
        );
        return;
    }
    let Some(layer) = comp.layers.get(layer_i) else {
        return;
    };
    let tempo = comp.tempo;
    let x_of = |t: f64| rect.left() + (t as f32 - t0) * pps;
    let t_of = |x: f32| f64::from(t0 + (x - rect.left()) / pps);
    let local = |t: f64| layer.local_time(t, tempo.as_ref());
    let key_times: Vec<f64> = prop.key_times(tempo.as_ref());
    let key_comp: Vec<f64> = key_times
        .iter()
        .map(|&t| layer.comp_time(t, tempo.as_ref()))
        .collect();
    let selected: Vec<usize> = s
        .doc
        .selection
        .keys
        .iter()
        .filter(|k| k.layer == layer_i && k.prop == id)
        .map(|k| k.key)
        .collect();

    // Barre d'outils : valeur/vitesse, bibliothèque, copier/coller la courbe.
    let bar = Rect::from_min_size(
        rect.min + Vec2::new(6.0, 4.0),
        Vec2::new(rect.width() - 12.0, 22.0),
    );
    let mut curve = None;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(bar)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.selectable_value(&mut s.graph.speed, false, "Valeur");
            ui.selectable_value(&mut s.graph.speed, true, "Vitesse");
            ui.separator();
            for (label, kind) in LIBRARY {
                if ui.small_button(label).clicked() {
                    curve = Some(kind.eases());
                }
            }
            ui.separator();
            if ui.small_button("Copier la courbe").clicked()
                && let Some(&k) = selected.first()
                && let (Some((_, out)), Some((inn, _))) = (prop.key_eases(k), prop.key_eases(k + 1))
            {
                s.graph.copied = Some((out, inn));
            }
            if ui
                .add_enabled(
                    s.graph.copied.is_some(),
                    egui::Button::new("Coller").small(),
                )
                .clicked()
            {
                curve = s.graph.copied;
            }
        },
    );
    if let Some(c) = curve {
        if selected.is_empty() {
            s.set_status("Sélectionnez les keyframes de départ des segments");
        } else {
            apply_curve(s, layer_i, &id, &selected, c);
        }
        return;
    }

    // Échantillons.
    let plot = Rect::from_min_max(
        Pos2::new(rect.left(), bar.bottom() + 6.0),
        rect.max - Vec2::new(0.0, 6.0),
    );
    let n_comp = prop.components_at(0.0, tempo.as_ref()).len();
    let step = 2.0;
    let mut samples: Vec<(f64, Vec<f64>)> = Vec::new();
    let mut x = plot.left();
    while x <= plot.right() {
        let t = t_of(x);
        samples.push((t, prop.components_at(local(t), tempo.as_ref())));
        x += step;
    }
    let series: Vec<Vec<(f64, f64)>> = if s.graph.speed {
        // Vitesse : |dv/dt| (norme pour les vecteurs, comme le Speed Graph d'AE).
        vec![
            samples
                .windows(2)
                .map(|w| {
                    let dt = (w[1].0 - w[0].0).max(1e-9);
                    let d: f64 = w[1]
                        .1
                        .iter()
                        .zip(&w[0].1)
                        .map(|(a, b)| (a - b).powi(2))
                        .sum::<f64>()
                        .sqrt();
                    ((w[0].0 + w[1].0) / 2.0, d / dt)
                })
                .collect(),
        ]
    } else {
        (0..n_comp)
            .map(|c| samples.iter().map(|(t, v)| (*t, v[c])).collect())
            .collect()
    };
    let (mut lo, mut hi) = series
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &(_, v)| {
            (a.min(v), b.max(v))
        });
    if !s.graph.speed {
        for k in 0..key_times.len() {
            for v in prop.key_components(k).unwrap_or_default() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    if !lo.is_finite() {
        return;
    }
    if (hi - lo).abs() < 1e-9 {
        lo -= 1.0;
        hi += 1.0;
    }
    let pad = (hi - lo) * 0.12;
    let (lo, hi) = s.graph.frozen.unwrap_or((lo - pad, hi + pad));
    let y_of = |v: f64| plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height();
    let v_of = |y: f32| lo + f64::from((plot.bottom() - y) / plot.height()) * (hi - lo);

    // Graduations horizontales.
    for i in 0..=4 {
        let v = lo + (hi - lo) * f64::from(i) / 4.0;
        let y = y_of(v);
        painter.hline(
            plot.x_range(),
            y,
            Stroke::new(1.0, Color32::from_white_alpha(10)),
        );
        painter.text(
            Pos2::new(plot.left() + 4.0, y - 2.0),
            Align2::LEFT_BOTTOM,
            format!("{v:.1}"),
            FontId::monospace(9.5),
            Color32::from_gray(120),
        );
    }
    let colors = [
        Color32::from_rgb(240, 90, 90),
        Color32::from_rgb(110, 210, 110),
        Color32::from_rgb(110, 150, 255),
        Color32::GRAY,
    ];
    for (c, pts) in series.iter().enumerate() {
        let line: Vec<Pos2> = pts
            .iter()
            .map(|&(t, v)| Pos2::new(x_of(t), y_of(v)))
            .collect();
        painter.add(egui::Shape::line(
            line,
            Stroke::new(1.6, if s.graph.speed { ACCENT } else { colors[c % 4] }),
        ));
    }
    if s.graph.speed {
        return;
    }

    // Clés et poignées (valeur, composante 0 pour les vecteurs).
    let scalar = n_comp == 1;
    let mut handles: Vec<(Handle, Pos2)> = Vec::new();
    for (k, &t) in key_comp.iter().enumerate() {
        let v = prop.key_components(k).unwrap_or_default();
        for (c, &vc) in v.iter().enumerate() {
            let p = Pos2::new(x_of(t), y_of(vc));
            let sel = selected.contains(&k);
            painter.rect_filled(
                Rect::from_center_size(p, Vec2::splat(if sel { 8.0 } else { 6.0 })),
                0.0,
                if sel { KEY_SELECTED } else { colors[c % 4] },
            );
            if c == 0 {
                handles.push((Handle::Key(k), p));
            }
        }
        if !scalar || k + 1 >= key_comp.len() {
            continue;
        }
        // Segment k → k+1 : poignées AE si aucune courbe globale.
        let (Some((_, out)), Some((inn, _))) = (prop.key_eases(k), prop.key_eases(k + 1)) else {
            continue;
        };
        if out.is_whole_segment() || inn.is_whole_segment() || out == Ease::Hold {
            continue;
        }
        let (t1, v0, v1) = (
            key_comp[k + 1],
            v[0],
            prop.key_components(k + 1).unwrap_or_default()[0],
        );
        let dt = t1 - t;
        let avg = (v1 - v0) / dt.max(1e-9);
        let (inf_o, sp_o) = match out {
            Ease::Bezier { influence, speed } => (influence / 100.0, speed),
            _ => (1.0 / 3.0, avg),
        };
        let (inf_i, sp_i) = match inn {
            Ease::Bezier { influence, speed } => (influence / 100.0, speed),
            _ => (1.0 / 3.0, avg),
        };
        let ho = Pos2::new(x_of(t + dt * inf_o), y_of(v0 + sp_o * dt * inf_o));
        let hi_ = Pos2::new(x_of(t1 - dt * inf_i), y_of(v1 - sp_i * dt * inf_i));
        let a = Pos2::new(x_of(t), y_of(v0));
        let b = Pos2::new(x_of(t1), y_of(v1));
        painter.line_segment([a, ho], Stroke::new(1.0, Color32::from_rgb(250, 210, 80)));
        painter.line_segment([b, hi_], Stroke::new(1.0, Color32::from_rgb(250, 210, 80)));
        painter.circle_filled(ho, 4.0, Color32::from_rgb(250, 210, 80));
        painter.circle_filled(hi_, 4.0, Color32::from_rgb(250, 210, 80));
        handles.push((Handle::Out(k), ho));
        handles.push((Handle::In(k + 1), hi_));
    }

    let resp = ui.interact(plot, ui.scope_id().with("graph"), Sense::click_and_drag());
    let pointer = resp.interact_pointer_pos();
    if resp.drag_started()
        && let Some(p) = pointer
    {
        s.graph.drag = handles
            .iter()
            .filter(|(_, hp)| hp.distance(p) < 9.0)
            .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
            .map(|(h, _)| *h);
        s.graph.frozen = Some((lo, hi));
        if let Some(Handle::Key(k)) = s.graph.drag {
            s.doc.selection.keys.clear();
            s.doc.selection.keys.insert(KeyRef {
                layer: layer_i,
                prop: id.clone(),
                key: k,
            });
        }
    }
    if resp.clicked()
        && pointer.is_some_and(|p| !handles.iter().any(|(_, hp)| hp.distance(p) < 9.0))
    {
        s.doc
            .selection
            .keys
            .retain(|k| !(k.layer == layer_i && k.prop == id));
    }
    if resp.dragged()
        && let (Some(h), Some(p)) = (s.graph.drag, pointer)
    {
        let (t, v) = (t_of(p.x), v_of(p.y));
        let id2 = id.clone();
        let tempo2 = tempo;
        s.doc.gesture("Modifier la courbe", |c| {
            let Some(l) = c.layers.get_mut(layer_i) else {
                return;
            };
            let stretch = l.stretch;
            let start = l.start_time(tempo2.as_ref());
            let to_local =
                |tc: f64| (tc - start) * 100.0 / if stretch.abs() < 1e-9 { 100.0 } else { stretch };
            let Some(p) = props::prop_mut(l, &id2) else {
                return;
            };
            let times: Vec<f64> = p.key_times(tempo2.as_ref());
            match h {
                Handle::Key(k) => {
                    let mut vals = p.key_components(k).unwrap_or_default();
                    if let Some(v0) = vals.first_mut() {
                        *v0 = v;
                    }
                    p.set_key_components(k, &vals);
                    let lt = to_local(t);
                    let lo_t = if k > 0 {
                        times[k - 1] + 1e-3
                    } else {
                        f64::NEG_INFINITY
                    };
                    let hi_t = times.get(k + 1).map_or(f64::INFINITY, |x| x - 1e-3);
                    p.move_key(k, lt.clamp(lo_t, hi_t), tempo2.as_ref());
                }
                Handle::Out(k) => {
                    let (Some(&a), Some(&b)) = (times.get(k), times.get(k + 1)) else {
                        return;
                    };
                    let lt = to_local(t);
                    let dt = b - a;
                    let v0 = p.key_components(k).unwrap_or_default()[0];
                    let inf = ((lt - a) / dt).clamp(0.001, 1.0);
                    let speed = (v - v0) / (inf * dt);
                    p.set_eases(
                        k,
                        None,
                        Some(Ease::Bezier {
                            influence: inf * 100.0,
                            speed,
                        }),
                    );
                    if p.key_eases(k + 1)
                        .is_some_and(|(e, _)| !matches!(e, Ease::Bezier { .. }))
                    {
                        let avg = (p.key_components(k + 1).unwrap_or_default()[0] - v0) / dt;
                        p.set_eases(
                            k + 1,
                            Some(Ease::Bezier {
                                influence: 100.0 / 3.0,
                                speed: avg,
                            }),
                            None,
                        );
                    }
                }
                Handle::In(k) => {
                    let (Some(&a), Some(&b)) = (times.get(k - 1), times.get(k)) else {
                        return;
                    };
                    let lt = to_local(t);
                    let dt = b - a;
                    let v1 = p.key_components(k).unwrap_or_default()[0];
                    let inf = ((b - lt) / dt).clamp(0.001, 1.0);
                    let speed = (v1 - v) / (inf * dt);
                    p.set_eases(
                        k,
                        Some(Ease::Bezier {
                            influence: inf * 100.0,
                            speed,
                        }),
                        None,
                    );
                    if p.key_eases(k - 1)
                        .is_some_and(|(_, e)| !matches!(e, Ease::Bezier { .. }))
                    {
                        let avg = (v1 - p.key_components(k - 1).unwrap_or_default()[0]) / dt;
                        p.set_eases(
                            k - 1,
                            None,
                            Some(Ease::Bezier {
                                influence: 100.0 / 3.0,
                                speed: avg,
                            }),
                        );
                    }
                }
            }
        });
    }
    if resp.drag_stopped() {
        s.graph.drag = None;
        s.graph.frozen = None;
        s.doc.end_gesture();
    }
    // Infobulle numérique de la clé sélectionnée (Keyframe Velocity d'AE).
    if let Some(&k) = selected.first()
        && let Some((inn, out)) = prop.key_eases(k)
    {
        let txt = format!("entrée {}   sortie {}", ease_text(inn), ease_text(out));
        painter.text(
            plot.right_bottom() - Vec2::new(8.0, 6.0),
            Align2::RIGHT_BOTTOM,
            txt,
            FontId::monospace(11.0),
            Color32::from_gray(200),
        );
    }
}

fn ease_text(e: Ease) -> String {
    match e {
        Ease::Linear => "linéaire".into(),
        Ease::Hold => "maintien".into(),
        Ease::Bezier { influence, speed } => format!("{influence:.1} % · {speed:.1}/s"),
        Ease::Named(f) => format!("{f:?}"),
        Ease::CubicBezier(a, b, c, d) => format!("({a}, {b}, {c}, {d})"),
        Ease::Spring(_) => "ressort".into(),
    }
}
