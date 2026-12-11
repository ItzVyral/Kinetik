//! Panneaux Projet, Propriétés, Effets & presets, Historique, et fenêtre Réglages de la comp.

use super::{Action, Preview, State, layer_label};
use crate::edit::{self, PRESETS};
use eframe::egui::{self, Color32, RichText};
use kinetik_core::{Color, FrameRate, LayerKind, Tempo, TextAlign, TextAnimator};
use std::time::Instant;

pub fn project(ui: &mut egui::Ui, s: &mut State) {
    ui.heading("Compositions");
    let ids: Vec<(String, String)> = s
        .doc
        .project
        .comps
        .iter()
        .map(|(id, c)| (id.clone(), c.name.clone()))
        .collect();
    for (id, name) in ids {
        let r = ui.selectable_label(s.doc.comp_id == id, format!("🎞 {name}"));
        if r.clicked() {
            s.open_comp(&id);
        }
        if r.double_clicked() {
            s.open_comp(&id);
            s.comp_settings = true;
        }
        r.context_menu(|ui| super::context::project_comp_menu(ui, s, &id));
    }
    if ui.button("➕ Nouvelle composition").clicked() {
        s.new_comp();
    }
    ui.separator();
    ui.heading("Médias");
    let assets: Vec<(String, kinetik_core::Asset)> = s
        .doc
        .project
        .assets
        .iter()
        .map(|(id, a)| (id.clone(), a.clone()))
        .collect();
    if assets.is_empty() {
        ui.label(
            RichText::new("Aucun média. Glissez des fichiers sur la fenêtre, ou Ctrl+I.")
                .italics()
                .color(Color32::GRAY),
        );
    }
    for (id, asset) in assets {
        let (path, size) = (asset.path, asset.size);
        let ext = std::path::Path::new(&path)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let icon = match (size, ext.as_str()) {
            (Some(_), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff") => "🖼",
            (Some(_), _) => "🎞",
            _ => "🎵",
        };
        let text = match size {
            Some((w, h)) => format!("{icon} {id}  {w}×{h}"),
            None => format!("{icon} {id}"),
        };
        ui.label(text).on_hover_text(path);
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button("Importer… (Ctrl+I)").clicked() {
            s.request(Action::ImportFile);
        }
        if ui.button("Musique…").clicked() {
            s.request(Action::ImportAudio);
        }
    });
    ui.separator();
    ui.heading("Calques");
    ui.horizontal_wrapped(|ui| {
        for a in [
            Action::NewText,
            Action::NewShape,
            Action::NewZigzag,
            Action::NewSolid,
            Action::NewNull,
        ] {
            if ui
                .small_button(a.label().trim_start_matches("Nouveau "))
                .clicked()
            {
                s.request(a);
            }
        }
    });
    // Reste du panneau : clic droit = menu du projet.
    let rest = ui.allocate_response(
        ui.available_size().max(egui::vec2(10.0, 40.0)),
        egui::Sense::click(),
    );
    rest.context_menu(|ui| super::context::project_menu(ui, s));
}

pub fn properties(ui: &mut egui::Ui, s: &mut State) {
    // Le panneau défile : effets, courbes et expressions dépassent vite sa hauteur.
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| properties_content(ui, s));
}

fn properties_content(ui: &mut egui::Ui, s: &mut State) {
    let Some(comp) = s.doc.comp().cloned() else {
        return;
    };
    let Some(i) = s.selected_layer() else {
        ui.label(RichText::new(&comp.name).strong());
        ui.label(format!(
            "{}×{} · {:.3} img/s · {:.2} s",
            comp.size.0,
            comp.size.1,
            comp.fps.fps(),
            comp.duration
        ));
        if let Some(t) = comp.tempo {
            ui.label(format!("{:.2} BPM · décalage {:.3} s", t.bpm, t.offset));
        }
        if ui.button("Réglages de la composition (Ctrl+K)").clicked() {
            s.comp_settings = true;
        }
        ui.label(
            RichText::new("Sélectionnez un calque pour éditer ses propriétés.")
                .italics()
                .color(Color32::GRAY),
        );
        return;
    };
    let Some(layer) = comp.layers.get(i).cloned() else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(layer_label(&layer.kind)).color(Color32::GRAY));
        let mut name = layer.name.clone();
        if ui.text_edit_singleline(&mut name).changed() {
            s.doc.gesture("Renommer", |c| {
                if let Some(l) = c.layers.get_mut(i) {
                    l.name = name;
                }
            });
        }
    });
    if let LayerKind::Text(text) = &layer.kind {
        ui.separator();
        ui.label(RichText::new("Texte").strong());
        let mut content = text.text.clone();
        let r = ui.add(
            egui::TextEdit::multiline(&mut content)
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        if s.focus_text {
            r.request_focus();
            s.focus_text = false;
        }
        if r.changed() {
            s.doc.gesture("Modifier le texte", |c| {
                if let Some(LayerKind::Text(t)) = c.layers.get_mut(i).map(|l| &mut l.kind) {
                    t.text = content.clone();
                }
                if let Some(l) = c.layers.get_mut(i) {
                    l.name = content
                        .lines()
                        .next()
                        .unwrap_or("Texte")
                        .chars()
                        .take(32)
                        .collect();
                }
            });
        }
        if r.lost_focus() {
            s.doc.end_gesture();
        }
        let mut font = text.font.clone();
        let mut weight = text.weight;
        let mut align = text.align;
        let mut vertical = text.vertical;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("police")
                .selected_text(&font)
                .show_ui(ui, |ui| {
                    for f in [
                        "Inter",
                        "Archivo Black",
                        "Bodoni Moda",
                        "Dela Gothic One",
                        "Shippori Mincho",
                        "Zen Kaku Gothic New",
                    ] {
                        ui.selectable_value(&mut font, f.to_owned(), f);
                    }
                });
            ui.add(
                egui::DragValue::new(&mut weight)
                    .range(100.0..=900.0)
                    .speed(10.0)
                    .prefix("graisse "),
            );
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut align, TextAlign::Left, "⬅");
            ui.selectable_value(&mut align, TextAlign::Center, "↔");
            ui.selectable_value(&mut align, TextAlign::Right, "➡");
            ui.checkbox(&mut vertical, "Vertical");
        });
        if (font.as_str(), weight, align, vertical)
            != (text.font.as_str(), text.weight, text.align, text.vertical)
        {
            s.doc.edit("Style du texte", |c| {
                if let Some(LayerKind::Text(t)) = c.layers.get_mut(i).map(|l| &mut l.kind) {
                    t.font = font;
                    t.weight = weight;
                    t.align = align;
                    t.vertical = vertical;
                }
            });
        }
        // Presets appliqués.
        if !text.animators.is_empty() {
            ui.separator();
            ui.label(RichText::new("Animations").strong());
        }
        let mut remove = None;
        let mut retime: Option<(usize, f64)> = None;
        for (k, a) in text.animators.iter().enumerate() {
            ui.horizontal(|ui| {
                match a {
                    TextAnimator::Preset(p) => {
                        ui.label(format!("✨ {}", p.name()));
                        let timing = p.timing();
                        if let Some(mut b) = timing.start_beats {
                            if ui
                                .add(
                                    egui::DragValue::new(&mut b)
                                        .speed(0.05)
                                        .prefix("début ")
                                        .suffix(" temps"),
                                )
                                .changed()
                            {
                                retime = Some((k, b));
                            }
                        } else if let Some(mut st) = timing.start {
                            if ui
                                .add(
                                    egui::DragValue::new(&mut st)
                                        .speed(0.01)
                                        .prefix("début ")
                                        .suffix(" s"),
                                )
                                .changed()
                            {
                                retime = Some((k, st));
                            }
                        }
                    }
                    TextAnimator::Animator(an) => {
                        ui.label(format!("🔧 {}", an.name));
                    }
                }
                if ui.small_button("✖").clicked() {
                    remove = Some(k);
                }
            });
        }
        if let Some(k) = remove {
            s.doc.edit("Retirer une animation", |c| {
                if let Some(LayerKind::Text(t)) = c.layers.get_mut(i).map(|l| &mut l.kind) {
                    t.animators.remove(k);
                }
            });
        }
        if let Some((k, v)) = retime {
            s.doc.gesture("Début de l'animation", |c| {
                if let Some(LayerKind::Text(t)) = c.layers.get_mut(i).map(|l| &mut l.kind)
                    && let Some(TextAnimator::Preset(p)) = t.animators.get_mut(k)
                {
                    let beats = p.timing().start_beats.is_some();
                    p.set_start(v, beats);
                }
            });
        }
    }
    if let LayerKind::Particles(p) = &layer.kind {
        particles_section(ui, s, i, p);
    }
    effects_section(ui, s, i, &layer);
    ui.separator();
    ui.label(RichText::new("Transform").strong());
    ui.label(
        RichText::new("Les valeurs s'éditent dans la timeline (P, S, R, T, A).")
            .small()
            .color(Color32::GRAY),
    );
    let tempo = comp.tempo;
    ui.label(format!(
        "Début {:.3} s · fin {:.3} s",
        layer.in_time(tempo.as_ref()),
        layer.out_time(tempo.as_ref(), comp.duration)
    ));
    expressions(ui, s, i, &layer);
}

/// Pile d'effets du calque `i` : ajout, ordre, suppression. Les paramètres se règlent et
/// s'animent dans la timeline (E).
fn effects_section(ui: &mut egui::Ui, s: &mut State, i: usize, layer: &kinetik_core::Layer) {
    enum Op {
        Up(usize),
        Down(usize),
        Remove(usize),
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Effets").strong());
        egui::ComboBox::from_id_salt("ajout-effet")
            .selected_text("Ajouter…")
            .show_ui(ui, |ui| {
                for (label, src) in crate::edit::EFFECTS {
                    if ui.selectable_label(false, label).clicked() {
                        s.doc.selection.only_layer(i);
                        s.add_effect(label, src);
                    }
                }
            });
    });
    if layer.effects.is_empty() {
        let hint = if matches!(layer.kind, LayerKind::Adjustment) {
            "Un calque d'effets applique ses effets à tout ce qui est dessous."
        } else {
            "Aucun effet."
        };
        ui.label(RichText::new(hint).small().color(Color32::GRAY));
        return;
    }
    let mut op = None;
    let n = layer.effects.len();
    for (k, e) in layer.effects.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(format!("{}. {}", k + 1, crate::props::effect_label(e)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("✖")
                    .on_hover_text("Supprimer l'effet")
                    .clicked()
                {
                    op = Some(Op::Remove(k));
                }
                if ui
                    .add_enabled(k + 1 < n, egui::Button::new("⏷").small())
                    .on_hover_text("Descendre (appliqué après)")
                    .clicked()
                {
                    op = Some(Op::Down(k));
                }
                if ui
                    .add_enabled(k > 0, egui::Button::new("⏶").small())
                    .on_hover_text("Monter (appliqué avant)")
                    .clicked()
                {
                    op = Some(Op::Up(k));
                }
            });
        });
    }
    for (k, e) in layer.effects.iter().enumerate() {
        if matches!(e, kinetik_core::Effect::Curves { .. }) {
            ui.label(RichText::new(format!("{}. Courbes", k + 1)).small());
            curves_editor(ui, s, i, k, e);
        }
    }
    if ui.small_button("Régler dans la timeline (E)").clicked() {
        s.doc.selection.only_layer(i);
        s.request(Action::ShowEffects);
    }
    if let Some(op) = op {
        s.doc.edit("Pile d'effets", |c| {
            if let Some(l) = c.layers.get_mut(i) {
                match op {
                    Op::Up(k) => l.effects.swap(k, k - 1),
                    Op::Down(k) => l.effects.swap(k, k + 1),
                    Op::Remove(k) => {
                        l.effects.remove(k);
                    }
                }
            }
        });
    }
}

/// Éditeur de l'effet Courbes `k` du calque `i` (`09-couleur.md` §3) : canal RVB ou rouge,
/// vert, bleu ; glisser un point le déplace, cliquer ailleurs en ajoute un, clic droit sur un
/// point le retire.
fn curves_editor(ui: &mut egui::Ui, s: &mut State, i: usize, k: usize, e: &kinetik_core::Effect) {
    let kinetik_core::Effect::Curves {
        rgb,
        red,
        green,
        blue,
    } = e
    else {
        return;
    };
    let id = egui::Id::unique(("courbes", i, k));
    let mut ch: usize = ui.data(|d| d.get_temp(id).unwrap_or(0));
    const CHANNELS: [(&str, Color32); 4] = [
        ("RVB", Color32::from_gray(230)),
        ("Rouge", Color32::from_rgb(240, 80, 80)),
        ("Vert", Color32::from_rgb(90, 210, 110)),
        ("Bleu", Color32::from_rgb(90, 150, 250)),
    ];
    ui.horizontal(|ui| {
        for (n, (name, _)) in CHANNELS.iter().enumerate() {
            if ui.selectable_label(ch == n, *name).clicked() {
                ch = n;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, ch));
    let current = match ch {
        0 => rgb,
        1 => red,
        2 => green,
        _ => blue,
    };
    let mut pts: Vec<(f64, f64)> = if current.is_empty() {
        vec![(0.0, 0.0), (1.0, 1.0)]
    } else {
        let mut v = current.clone();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    };
    let side = ui.available_width().clamp(120.0, 220.0);
    let (rect, resp) =
        ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click_and_drag());
    let to_screen = |(x, y): (f64, f64)| {
        egui::Pos2::new(
            rect.left() + x as f32 * side,
            rect.bottom() - y as f32 * side,
        )
    };
    let to_curve = |p: egui::Pos2| {
        (
            f64::from((p.x - rect.left()) / side).clamp(0.0, 1.0),
            f64::from((rect.bottom() - p.y) / side).clamp(0.0, 1.0),
        )
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, Color32::from_gray(24));
    for q in 1..4 {
        let f = q as f32 / 4.0;
        let grid = egui::Stroke::new(1.0, Color32::from_gray(45));
        painter.vline(rect.left() + f * side, rect.y_range(), grid);
        painter.hline(rect.x_range(), rect.top() + f * side, grid);
    }
    painter.line_segment(
        [rect.left_bottom(), rect.right_top()],
        egui::Stroke::new(1.0, Color32::from_gray(60)),
    );
    let color = CHANNELS[ch].1;
    {
        let f = kinetik_render::color_fx::monotone_curve(&pts);
        let line: Vec<egui::Pos2> = (0..=64)
            .map(|n| {
                let x = f64::from(n) / 64.0;
                to_screen((x, f(x).clamp(0.0, 1.0)))
            })
            .collect();
        painter.add(egui::Shape::line(line, egui::Stroke::new(1.8, color)));
    }
    for &p in &pts {
        painter.circle_filled(to_screen(p), 4.0, color);
    }
    // Point sous le pointeur.
    let near = |pts: &[(f64, f64)], at: egui::Pos2| {
        pts.iter()
            .enumerate()
            .map(|(n, &p)| (n, to_screen(p).distance(at)))
            .filter(|(_, d)| *d < 9.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n)
    };
    let drag_id = id.with("glisse");
    let mut changed = false;
    if resp.drag_started()
        && let Some(at) = resp.interact_pointer_pos()
    {
        let n = near(&pts, at).unwrap_or_else(|| {
            pts.push(to_curve(at));
            pts.len() - 1
        });
        ui.data_mut(|d| d.insert_temp(drag_id, Some(pts[n])));
        changed = true;
    }
    if resp.dragged()
        && let Some(at) = resp.interact_pointer_pos()
        && let Some(Some(from)) = ui.data(|d| d.get_temp::<Option<(f64, f64)>>(drag_id))
        && let Some(n) = pts.iter().position(|&p| p == from)
    {
        pts[n] = to_curve(at);
        ui.data_mut(|d| d.insert_temp(drag_id, Some(pts[n])));
        changed = true;
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.insert_temp::<Option<(f64, f64)>>(drag_id, None));
        s.doc.end_gesture();
    }
    if resp.clicked()
        && let Some(at) = resp.interact_pointer_pos()
        && near(&pts, at).is_none()
    {
        pts.push(to_curve(at));
        changed = true;
    }
    if resp.secondary_clicked()
        && let Some(at) = resp.interact_pointer_pos()
        && let Some(n) = near(&pts, at)
    {
        pts.remove(n);
        changed = true;
    }
    if changed {
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let identity = pts == [(0.0, 0.0), (1.0, 1.0)];
        s.doc.gesture("Courbes", |c| {
            if let Some(kinetik_core::Effect::Curves {
                rgb,
                red,
                green,
                blue,
            }) = c.layers.get_mut(i).and_then(|l| l.effects.get_mut(k))
            {
                let target = match ch {
                    0 => rgb,
                    1 => red,
                    2 => green,
                    _ => blue,
                };
                *target = if identity { Vec::new() } else { pts };
            }
        });
        if !resp.dragged() {
            s.doc.end_gesture();
        }
    }
}

/// Réglages d'un calque de particules (`docs/engine/particules.md`).
fn particles_section(ui: &mut egui::Ui, s: &mut State, i: usize, p: &kinetik_core::ParticleLayer) {
    use kinetik_core::{Bursts, Emitter, HitKind, ParticleShape, Property};
    let mut q = p.clone();
    let layers: Vec<(kinetik_core::LayerId, String)> = s
        .doc
        .comp()
        .map(|c| {
            c.layers
                .iter()
                .filter(|l| !matches!(l.kind, LayerKind::Particles(_)))
                .filter_map(|l| Some((l.id?, l.name.clone())))
                .collect()
        })
        .unwrap_or_default();
    ui.separator();
    ui.label(RichText::new("Particules").strong());
    let num = |ui: &mut egui::Ui,
               label: &str,
               v: &mut f64,
               range: std::ops::RangeInclusive<f64>,
               speed: f64| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(v)
                .range(range)
                .speed(speed)
                .max_decimals(2),
        );
        ui.end_row();
    };
    egui::Grid::new(("particules", i))
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Forme");
            egui::ComboBox::from_id_salt(("forme", i))
                .selected_text(format!("{:?}", q.shape))
                .show_ui(ui, |ui| {
                    for (shape, name) in [
                        (ParticleShape::Spark, "Étincelle"),
                        (ParticleShape::Petal, "Pétale"),
                        (ParticleShape::Heart, "Cœur"),
                        (ParticleShape::Shard, "Éclat"),
                        (ParticleShape::Dot, "Point"),
                        (ParticleShape::Star, "Étoile"),
                    ] {
                        ui.selectable_value(&mut q.shape, shape, name);
                    }
                });
            ui.end_row();
            ui.label("Couleurs");
            ui.horizontal(|ui| {
                let mut remove = None;
                for (k, c) in q.colors.iter_mut().enumerate() {
                    let mut rgba = c.to_srgb();
                    if ui.color_edit_button_rgba_unmultiplied(&mut rgba).changed() {
                        *c = Color::from_srgb(rgba[0], rgba[1], rgba[2], rgba[3]);
                    }
                    if ui.small_button("−").clicked() {
                        remove = Some(k);
                    }
                }
                if let Some(k) = remove.filter(|_| q.colors.len() > 1) {
                    q.colors.remove(k);
                }
                if ui.small_button("+").clicked() {
                    q.colors.push(Color::WHITE);
                }
            });
            ui.end_row();
            ui.label("Émetteur");
            ui.horizontal(|ui| {
                let kind = match q.emitter {
                    Emitter::Point(_) => 0,
                    Emitter::Rect { .. } => 1,
                    Emitter::Layer(_) => 2,
                };
                let mut k = kind;
                ui.selectable_value(&mut k, 0, "Point");
                ui.selectable_value(&mut k, 1, "Rectangle");
                ui.add_enabled_ui(!layers.is_empty(), |ui| {
                    ui.selectable_value(&mut k, 2, "Calque");
                });
                if k != kind {
                    let c = s.doc.comp().map_or(glam::DVec2::ZERO, |c| {
                        glam::DVec2::new(f64::from(c.size.0), f64::from(c.size.1)) / 2.0
                    });
                    q.emitter = match k {
                        1 => Emitter::Rect { center: c, size: c },
                        2 => {
                            Emitter::Layer(layers.first().map_or(kinetik_core::LayerId(0), |l| l.0))
                        }
                        _ => Emitter::Point(c),
                    };
                }
            });
            ui.end_row();
            match &mut q.emitter {
                Emitter::Point(x) => {
                    ui.label("Position");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut x.x).speed(1.0));
                        ui.add(egui::DragValue::new(&mut x.y).speed(1.0));
                    });
                    ui.end_row();
                }
                Emitter::Rect { center, size } => {
                    ui.label("Centre, taille");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut center.x).speed(1.0));
                        ui.add(egui::DragValue::new(&mut center.y).speed(1.0));
                        ui.add(
                            egui::DragValue::new(&mut size.x)
                                .speed(1.0)
                                .range(0.0..=20_000.0),
                        );
                        ui.add(
                            egui::DragValue::new(&mut size.y)
                                .speed(1.0)
                                .range(0.0..=20_000.0),
                        );
                    });
                    ui.end_row();
                }
                Emitter::Layer(id) => {
                    ui.label("Calque");
                    let name = layers
                        .iter()
                        .find(|l| l.0 == *id)
                        .map_or("?", |l| l.1.as_str())
                        .to_owned();
                    egui::ComboBox::from_id_salt(("émetteur", i))
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            for (lid, n) in &layers {
                                ui.selectable_value(id, *lid, n);
                            }
                        });
                    ui.end_row();
                }
            }
            ui.label("Débit (par s)");
            match &mut q.rate {
                Property::Static(r) => {
                    ui.add(egui::DragValue::new(r).range(0.0..=5000.0).speed(1.0));
                }
                Property::Animated(_) => {
                    ui.label(RichText::new("animé (timeline)").weak());
                }
            }
            ui.end_row();
            ui.label("Rafales");
            ui.horizontal(|ui| {
                let kind = match q.bursts {
                    Bursts::None => 0,
                    Bursts::Beats { .. } => 1,
                    Bursts::Hits { .. } => 2,
                };
                let mut k = kind;
                ui.selectable_value(&mut k, 0, "Aucune");
                ui.selectable_value(&mut k, 1, "Sur les temps");
                ui.selectable_value(&mut k, 2, "Sur les frappes");
                if k != kind {
                    q.bursts = match k {
                        1 => Bursts::Beats {
                            every: 1.0,
                            count: 30,
                        },
                        2 => Bursts::Hits {
                            kind: HitKind::Kick,
                            count: 30,
                        },
                        _ => Bursts::None,
                    };
                }
                match &mut q.bursts {
                    Bursts::Beats { every, count } => {
                        ui.add(
                            egui::DragValue::new(every)
                                .range(0.25..=64.0)
                                .speed(0.25)
                                .prefix("tous les ")
                                .suffix(" temps"),
                        );
                        ui.add(egui::DragValue::new(count).range(1..=2000).prefix("× "));
                    }
                    Bursts::Hits { kind, count } => {
                        egui::ComboBox::from_id_salt(("frappe", i))
                            .selected_text(kind.label())
                            .show_ui(ui, |ui| {
                                for h in HitKind::ALL {
                                    ui.selectable_value(kind, h, h.label());
                                }
                            });
                        ui.add(egui::DragValue::new(count).range(1..=2000).prefix("× "));
                    }
                    Bursts::None => {}
                }
            });
            ui.end_row();
            num(ui, "Durée de vie (s)", &mut q.lifetime, 0.05..=60.0, 0.01);
            num(ui, "Vitesse (px/s)", &mut q.speed, 0.0..=20_000.0, 5.0);
            num(ui, "Direction (°)", &mut q.direction, -360.0..=360.0, 1.0);
            num(ui, "Ouverture (°)", &mut q.spread, 0.0..=360.0, 1.0);
            num(ui, "Taille (px)", &mut q.size, 0.5..=2000.0, 0.5);
            ui.label("Gravité, vent");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut q.gravity.x).speed(5.0));
                ui.add(egui::DragValue::new(&mut q.gravity.y).speed(5.0));
            });
            ui.end_row();
            num(ui, "Résistance de l'air", &mut q.drag, 0.0..=50.0, 0.05);
            num(ui, "Turbulence", &mut q.turbulence, 0.0..=20_000.0, 5.0);
            num(
                ui,
                "Taille des tourbillons",
                &mut q.turbulence_scale,
                1.0..=20_000.0,
                5.0,
            );
            num(ui, "Rotation (°/s)", &mut q.spin, 0.0..=5000.0, 5.0);
            ui.label("Variations");
            ui.horizontal(|ui| {
                for (v, name) in [
                    (&mut q.lifetime_var, "vie"),
                    (&mut q.speed_var, "vitesse"),
                    (&mut q.size_var, "taille"),
                ] {
                    ui.add(
                        egui::DragValue::new(v)
                            .range(0.0..=1.0)
                            .speed(0.01)
                            .prefix(format!("{name} ")),
                    );
                }
            });
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                ui.checkbox(&mut q.shrink, "Rétrécir en fin de vie");
                ui.add(egui::DragValue::new(&mut q.seed).prefix("graine "));
            });
            ui.end_row();
        });
    if q != *p {
        s.doc.gesture("Particules", |c| {
            if let Some(l) = c.layers.get_mut(i) {
                l.kind = LayerKind::Particles(Box::new(q));
            }
        });
    }
}

/// Propriétés du transform qui acceptent une expression, et leur nom.
const EXPRESSION_PATHS: [(&str, &str); 6] = [
    ("transform.position", "Position"),
    ("transform.scale", "Échelle"),
    ("transform.rotation", "Rotation"),
    ("transform.opacity", "Opacité"),
    ("transform.anchor", "Point d'ancrage"),
    ("transform.position_z", "Position Z"),
];

/// Éditeur d'expressions (JavaScript compatible AE) du calque `i`.
fn expressions(ui: &mut egui::Ui, s: &mut State, i: usize, layer: &kinetik_core::Layer) {
    ui.separator();
    egui::CollapsingHeader::new(RichText::new("Expressions").strong())
        .default_open(!layer.expressions.is_empty())
        .show(ui, |ui| {
            ui.label(
                RichText::new(
                    "JavaScript compatible AE : value, time, wiggle(), loopOut(), linear()… \
                     et beat, onBeat(), audio.amp(\"low\"), stagger().",
                )
                .small()
                .color(Color32::GRAY),
            );
            for (path, label) in EXPRESSION_PATHS {
                let current = layer.expressions.get(path).cloned();
                let mut on = current.is_some();
                let mut code = current.clone().unwrap_or_default();
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on, label).changed() {
                        let p = path.to_owned();
                        s.doc.edit("Expression", |c| {
                            if let Some(l) = c.layers.get_mut(i) {
                                if on {
                                    l.expressions.insert(p, "value".into());
                                } else {
                                    l.expressions.remove(&p);
                                }
                            }
                        });
                    }
                });
                if current.is_some() {
                    let r = ui.add(
                        egui::TextEdit::multiline(&mut code)
                            .code_editor()
                            .desired_rows(1)
                            .desired_width(f32::INFINITY),
                    );
                    if r.changed() {
                        let p = path.to_owned();
                        s.doc.gesture("Modifier l'expression", |c| {
                            if let Some(l) = c.layers.get_mut(i) {
                                l.expressions.insert(p, code.clone());
                            }
                        });
                    }
                }
            }
        });
}

pub fn presets(ui: &mut egui::Ui, s: &mut State) {
    ui.label(RichText::new("Presets de texte").strong());
    ui.label(RichText::new("Clic : appliquer au calque texte sélectionné, au temps courant. Survol : aperçu. Glisser sur un calque de la timeline possible aussi.").small().color(Color32::GRAY));
    let target = s.selected_layer().filter(|&i| {
        s.doc
            .comp()
            .and_then(|c| c.layers.get(i))
            .is_some_and(|l| matches!(l.kind, LayerKind::Text(_)))
    });
    let mut hovered = None;
    egui::Grid::new("presets")
        .num_columns(2)
        .spacing([6.0, 6.0])
        .show(ui, |ui| {
            for (n, (label, ident)) in PRESETS.iter().enumerate() {
                let r = ui.add_enabled(
                    target.is_some(),
                    egui::Button::new(*label).min_size(egui::vec2(120.0, 26.0)),
                );
                if r.hovered() {
                    hovered = Some(*ident);
                }
                if r.clicked()
                    && let Some(i) = target
                {
                    apply_preset(s, i, ident);
                }
                if n % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    if target.is_none() {
        ui.label(
            RichText::new("Sélectionnez un calque texte.")
                .italics()
                .color(Color32::GRAY),
        );
    }
    // Aperçu au survol : le preset joue en boucle dans le viewer.
    match (hovered, target) {
        (Some(ident), Some(i)) => {
            if s.preview.as_ref().is_none_or(|p| p.ident != ident) {
                let mut project = s.doc.project.clone();
                let t = s.time;
                let mut len = 2.0;
                if let Some(c) = project.comps.get_mut(&s.doc.comp_id) {
                    let tempo = c.tempo;
                    if let Some(l) = c.layers.get_mut(i) {
                        let local = l.local_time(t, tempo.as_ref());
                        if let Some(p) = edit::preset(ident, local, tempo.as_ref()) {
                            edit::apply_preset(l, p);
                        }
                    }
                    len = tempo.map_or(2.0, |tp| tp.beat_duration() * 4.0) + 0.5;
                }
                let id = s.new_preview_id();
                s.preview = Some(Preview {
                    project,
                    id,
                    ident,
                    start: t,
                    len,
                    since: Instant::now(),
                });
            }
        }
        _ => s.preview = None,
    }
}

fn apply_preset(s: &mut State, i: usize, ident: &str) {
    let t = s.time;
    s.preview = None;
    s.doc.edit("Appliquer un preset", |c| {
        let tempo = c.tempo;
        if let Some(l) = c.layers.get_mut(i) {
            let local = l.local_time(t, tempo.as_ref());
            if let Some(p) = edit::preset(ident, local, tempo.as_ref()) {
                edit::apply_preset(l, p);
            }
        }
    });
}

pub fn history(ui: &mut egui::Ui, s: &mut State) {
    ui.label(RichText::new("Historique").strong());
    let labels: Vec<String> = s.doc.history.labels().map(str::to_owned).collect();
    if labels.is_empty() {
        ui.label(
            RichText::new("Aucune modification")
                .italics()
                .color(Color32::GRAY),
        );
    }
    let n = labels.len();
    for (k, l) in labels.iter().enumerate().rev() {
        // Cliquer sur une étape annule tout ce qui suit.
        if ui.selectable_label(k + 1 == n, l).clicked() {
            for _ in 0..(n - k - 1) {
                s.doc.undo();
            }
        }
    }
    if let Some(r) = s.doc.history.redo_label() {
        ui.label(RichText::new(format!("↻ {r}")).color(Color32::GRAY));
    }
}

/// Carte de tempo : changements de BPM (mesure.temps où il commence, BPM), ajout au temps
/// courant, suppression. Les temps posés en beats (calques, marqueurs) suivent la carte.
fn tempo_map(ui: &mut egui::Ui, t: &mut kinetik_core::Tempo, now: f64) {
    ui.separator();
    ui.label(RichText::new("Carte de tempo (tempo variable)").strong());
    let mut list = t.changes.as_slice().to_vec();
    let mut changed = false;
    let mut remove = None;
    if list.is_empty() {
        ui.label(
            RichText::new(
                "Tempo constant. Ajoutez un changement là où la musique accélère ou ralentit.",
            )
            .small()
            .color(Color32::GRAY),
        );
    }
    for (k, ch) in list.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let (bar, beat) = t.bar_and_beat(ch.beat);
            ui.label(format!("mesure {}.{}", bar + 1, beat.floor() as i64 + 1));
            changed |= ui
                .add(
                    egui::DragValue::new(&mut ch.beat)
                        .range(0.25..=100_000.0)
                        .speed(0.25)
                        .prefix("temps ")
                        .max_decimals(2),
                )
                .changed();
            changed |= ui
                .add(
                    egui::DragValue::new(&mut ch.bpm)
                        .range(20.0..=400.0)
                        .speed(0.01)
                        .suffix(" BPM")
                        .max_decimals(2),
                )
                .changed();
            if ui.small_button("✖").on_hover_text("Retirer").clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        list.remove(k);
        changed = true;
    }
    let full = list.len() >= kinetik_core::MAX_TEMPO_CHANGES;
    if ui
        .add_enabled(!full, egui::Button::new("+ Changement au temps courant"))
        .on_hover_text("Nouveau tempo à partir du temps le plus proche de la tête de lecture")
        .clicked()
    {
        let beat = t.secs_to_beats(now).round().max(1.0);
        list.push(kinetik_core::TempoChange {
            beat,
            bpm: t.bpm_at_beat(beat),
        });
        changed = true;
    }
    if changed {
        t.changes = kinetik_core::TempoChanges::from_slice(&list);
    }
}

/// Fenêtres flottantes : réglages de la comp.
pub fn windows(ctx: &egui::Context, s: &mut State) {
    if !s.comp_settings {
        return;
    }
    let Some(comp) = s.doc.comp().cloned() else {
        return;
    };
    let mut open = true;
    let mut c = comp.clone();
    let now = s.time;
    let assets: Vec<String> = s.doc.project.assets.keys().cloned().collect();
    let mut detect = false;
    egui::Window::new("Réglages de la composition")
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            egui::Grid::new("comp").num_columns(2).show(ui, |ui| {
                ui.label("Nom");
                ui.text_edit_singleline(&mut c.name);
                ui.end_row();
                ui.label("Taille");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut c.size.0).range(16..=8192));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut c.size.1).range(16..=8192));
                    for (w, h) in [(1920, 1080), (1080, 1920), (1080, 1080), (3840, 2160)] {
                        if ui.small_button(format!("{w}×{h}")).clicked() {
                            c.size = (w, h);
                        }
                    }
                });
                ui.end_row();
                ui.label("Cadence");
                egui::ComboBox::from_id_salt("fps")
                    .selected_text(format!("{:.3}", c.fps.fps()))
                    .show_ui(ui, |ui| {
                        for f in [
                            FrameRate::FPS_24,
                            FrameRate::FPS_30,
                            FrameRate::FPS_60,
                            FrameRate::NTSC_30,
                        ] {
                            ui.selectable_value(&mut c.fps, f, format!("{:.3}", f.fps()));
                        }
                    });
                ui.end_row();
                ui.label("Durée (s)");
                ui.add(
                    egui::DragValue::new(&mut c.duration)
                        .range(0.1..=3600.0)
                        .speed(0.1),
                );
                ui.end_row();
                ui.label("Fond");
                let mut rgba = c.bg.to_srgb();
                if ui.color_edit_button_rgba_unmultiplied(&mut rgba).changed() {
                    c.bg = Color::from_srgb(rgba[0], rgba[1], rgba[2], rgba[3]);
                }
                ui.end_row();
                ui.label("Tempo");
                ui.horizontal(|ui| {
                    let mut on = c.tempo.is_some();
                    ui.checkbox(&mut on, "");
                    if on && c.tempo.is_none() {
                        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
                    } else if !on {
                        c.tempo = None;
                    }
                    if let Some(t) = c.tempo.as_mut() {
                        ui.add(
                            egui::DragValue::new(&mut t.bpm)
                                .range(20.0..=400.0)
                                .speed(0.01)
                                .suffix(" BPM")
                                .max_decimals(2),
                        );
                        ui.add(
                            egui::DragValue::new(&mut t.offset)
                                .speed(0.001)
                                .prefix("décalage ")
                                .suffix(" s")
                                .max_decimals(3),
                        );
                        ui.add(
                            egui::DragValue::new(&mut t.beats_per_bar)
                                .range(1..=16)
                                .suffix("/4"),
                        );
                    }
                });
                ui.end_row();
                ui.label("Musique");
                ui.horizontal(|ui| {
                    let current = c
                        .audio
                        .as_ref()
                        .map_or_else(|| "Aucune".to_owned(), |a| a.asset.clone());
                    egui::ComboBox::from_id_salt("musique")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(c.audio.is_none(), "Aucune").clicked() {
                                c.audio = None;
                            }
                            for a in &assets {
                                if ui
                                    .selectable_label(
                                        c.audio.as_ref().is_some_and(|x| &x.asset == a),
                                        a,
                                    )
                                    .clicked()
                                {
                                    c.audio = Some(kinetik_core::CompAudio {
                                        asset: a.clone(),
                                        start_in_file: 0.0,
                                        fade_in: 0.0,
                                        fade_out: 0.0,
                                    });
                                }
                            }
                        });
                    if let Some(a) = c.audio.as_mut() {
                        ui.add(
                            egui::DragValue::new(&mut a.start_in_file)
                                .speed(0.001)
                                .prefix("début dans le fichier ")
                                .suffix(" s")
                                .max_decimals(3),
                        );
                        ui.add(
                            egui::DragValue::new(&mut a.fade_out)
                                .range(0.0..=10.0)
                                .speed(0.01)
                                .prefix("fondu ")
                                .suffix(" s"),
                        );
                    }
                });
                ui.end_row();
            });
            if c.audio.is_some() && ui.button("Détecter le tempo de la musique").clicked() {
                detect = true;
            }
            if let Some(t) = c.tempo.as_mut() {
                tempo_map(ui, t, now);
            }
        });
    if c != comp {
        s.doc.gesture("Réglages de la composition", |x| *x = c);
    }
    if !open {
        s.comp_settings = false;
        s.doc.end_gesture();
        s.load_music();
    }
    if detect {
        s.doc.end_gesture();
        s.load_music();
        s.request(Action::DetectTempo);
    }
    // Fin du geste quand aucun champ n'est saisi.
    if !ctx.egui_is_using_pointer() && !ctx.egui_wants_keyboard_input() {
        s.doc.end_gesture();
    }
}
