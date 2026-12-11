//! Panneau Montage (phase 20) : les clips de la comp sur des pistes, et les outils d'un
//! logiciel de montage (`crate::cutting`) — sélection (V), ripple (B), roll (N), slip (Y),
//! slide (U), lame (C), touches actives quand le pointeur est sur le panneau.

use super::State;
use super::theme::ACCENT;
use crate::cutting::{self as cut, Clip};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use kinetik_core::LayerKind;

/// Outil du mode montage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Ripple,
    Roll,
    Slip,
    Slide,
    Blade,
}

impl Tool {
    const ALL: [(Tool, &'static str, &'static str, egui::Key); 6] = [
        (Tool::Select, "Sélection", "V", egui::Key::V),
        (Tool::Ripple, "Ripple", "B", egui::Key::B),
        (Tool::Roll, "Roll", "N", egui::Key::N),
        (Tool::Slip, "Slip", "Y", egui::Key::Y),
        (Tool::Slide, "Slide", "U", egui::Key::U),
        (Tool::Blade, "Lame", "C", egui::Key::C),
    ];
}

/// Glisser en cours : calque(s) et dernier instant vu.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    Move(usize),
    TrimIn(usize),
    TrimOut(usize),
    RippleIn(usize),
    RippleOut(usize),
    Roll(usize, usize),
    Slip(usize),
    Slide(usize),
}

/// État du panneau.
#[derive(Debug, Clone, Default)]
pub struct CutState {
    pub tool: Tool,
    drag: Option<(Drag, f64)>,
}

const TRACK_H: f32 = 54.0;
const RULER_H: f32 = 24.0;
const EDGE: f32 = 7.0;

pub fn panel(ui: &mut egui::Ui, s: &mut State) {
    let Some(comp) = s.doc.comp().cloned() else {
        return;
    };
    let hovered = ui.rect_contains_pointer(ui.max_rect());
    // Outils.
    ui.horizontal(|ui| {
        ui.label(RichText::new("Montage").strong());
        for (tool, name, key, k) in Tool::ALL {
            if ui
                .selectable_label(s.cutting.tool == tool, format!("{name} ({key})"))
                .clicked()
            {
                s.cutting.tool = tool;
            }
            if hovered && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(k)) {
                s.cutting.tool = tool;
            }
        }
    });
    let all = cut::clips(&comp);
    let tracks = all.iter().map(|c| c.track + 1).max().unwrap_or(1);
    let avail = ui.available_size();
    let height = (RULER_H + TRACK_H * tracks as f32 + 8.0).max(avail.y);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail.x, height), Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::from_gray(26));
    let left = 44.0;
    let area = Rect::from_min_max(Pos2::new(rect.left() + left, rect.top()), rect.max);
    let pps = (area.width() as f64 / comp.duration.max(0.1)) as f32;
    let x = |t: f64| area.left() + t as f32 * pps;
    let t_of = |px: f32| f64::from((px - area.left()) / pps).clamp(0.0, comp.duration);
    // Règle.
    let ruler = Rect::from_min_size(area.min, Vec2::new(area.width(), RULER_H));
    p.rect_filled(ruler, 0.0, Color32::from_gray(34));
    for tick in crate::ruler::ticks(
        0.0,
        comp.duration,
        f64::from(pps),
        7.0,
        comp.tempo.as_ref(),
        comp.fps,
    ) {
        let tx = x(tick.t);
        let h = match tick.level {
            0 => RULER_H,
            1 => RULER_H * 0.5,
            _ => RULER_H * 0.25,
        };
        p.vline(
            tx,
            ruler.bottom() - h..=ruler.bottom(),
            Stroke::new(1.0, Color32::from_gray(90)),
        );
        if let Some(label) = tick.label {
            p.text(
                Pos2::new(tx + 3.0, ruler.top() + 2.0),
                egui::Align2::LEFT_TOP,
                label,
                egui::FontId::monospace(10.0),
                Color32::from_gray(170),
            );
        }
    }
    // Pistes (V1 en bas).
    let track_rect = |k: usize| {
        let top = ruler.bottom() + (tracks - 1 - k) as f32 * TRACK_H;
        Rect::from_min_max(
            Pos2::new(rect.left(), top),
            Pos2::new(rect.right(), top + TRACK_H),
        )
    };
    for k in 0..tracks {
        let r = track_rect(k);
        p.rect_filled(
            r.shrink2(Vec2::new(0.0, 1.0)),
            0.0,
            Color32::from_gray(if k % 2 == 0 { 30 } else { 33 }),
        );
        p.text(
            Pos2::new(rect.left() + 8.0, r.center().y),
            egui::Align2::LEFT_CENTER,
            format!("V{}", k + 1),
            egui::FontId::monospace(12.0),
            Color32::from_gray(160),
        );
    }
    // Clips.
    let clip_rect = |c: &Clip| {
        let r = track_rect(c.track);
        Rect::from_min_max(
            Pos2::new(x(c.start), r.top() + 3.0),
            Pos2::new(x(c.end), r.bottom() - 3.0),
        )
    };
    for c in &all {
        let r = clip_rect(c);
        let l = &comp.layers[c.layer];
        let selected = s.doc.selection.layers.contains(&c.layer);
        p.rect_filled(r, 3.0, Color32::from_rgb(52, 74, 110));
        // Vignettes du métrage.
        if let LayerKind::Footage(asset) = &l.kind
            && let Some(path) = s.media_path(asset)
            && let Some(strip) = s.thumbs.strip(&path)
        {
            let tw = (r.height() * 16.0 / 9.0).max(8.0);
            let mut px = r.left();
            while px < r.right() {
                let t = t_of(px + tw / 2.0);
                let media = kinetik_anim::content_time(
                    l,
                    l.local_time(t, comp.tempo.as_ref()),
                    comp.tempo.as_ref(),
                );
                if let Some(tex) = strip.at(media) {
                    let cell =
                        Rect::from_min_size(Pos2::new(px, r.top()), Vec2::new(tw, r.height()))
                            .intersect(r);
                    let u = (cell.width() / tw).clamp(0.0, 1.0);
                    p.image(
                        tex.id(),
                        cell,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(u, 1.0)),
                        Color32::from_white_alpha(200),
                    );
                }
                px += tw;
            }
        }
        p.text(
            r.left_top() + Vec2::new(4.0, 2.0),
            egui::Align2::LEFT_TOP,
            &l.name,
            egui::FontId::proportional(11.0),
            Color32::WHITE,
        );
        p.rect_stroke(
            r,
            3.0,
            Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected {
                    ACCENT
                } else {
                    Color32::from_gray(110)
                },
            ),
            StrokeKind::Inside,
        );
    }
    // Tête de lecture.
    p.vline(
        x(s.time),
        rect.y_range(),
        Stroke::new(1.5, Color32::from_rgb(90, 160, 255)),
    );

    // Interactions.
    let pointer = resp.interact_pointer_pos().or_else(|| resp.hover_pos());
    let hit = |pos: Pos2| {
        all.iter()
            .find(|c| {
                clip_rect(c)
                    .expand2(Vec2::new(EDGE / 2.0, 0.0))
                    .contains(pos)
            })
            .copied()
    };
    if let Some(pos) = resp.hover_pos()
        && let Some(c) = hit(pos)
    {
        let r = clip_rect(&c);
        let edge = (pos.x - r.left()).abs() < EDGE || (pos.x - r.right()).abs() < EDGE;
        let icon = match s.cutting.tool {
            Tool::Blade => egui::CursorIcon::Crosshair,
            Tool::Slip | Tool::Slide => egui::CursorIcon::ResizeHorizontal,
            _ if edge => egui::CursorIcon::ResizeColumn,
            _ => egui::CursorIcon::Grab,
        };
        ui.ctx().set_cursor_icon(icon);
    }
    if resp.drag_started()
        && let Some(pos) = pointer
    {
        let t = t_of(pos.x);
        if let Some(c) = hit(pos) {
            s.doc.selection.only_layer(c.layer);
            let r = clip_rect(&c);
            let at_in = (pos.x - r.left()).abs() < EDGE;
            let at_out = (pos.x - r.right()).abs() < EDGE;
            let drag = match (s.cutting.tool, at_in, at_out) {
                (Tool::Select, true, _) => Some(Drag::TrimIn(c.layer)),
                (Tool::Select, _, true) => Some(Drag::TrimOut(c.layer)),
                (Tool::Select, ..) => Some(Drag::Move(c.layer)),
                (Tool::Ripple, true, _) => Some(Drag::RippleIn(c.layer)),
                (Tool::Ripple, _, true) => Some(Drag::RippleOut(c.layer)),
                (Tool::Roll, true, _) => cut::neighbours(&comp, c.layer)
                    .0
                    .map(|l| Drag::Roll(l, c.layer)),
                (Tool::Roll, _, true) => cut::neighbours(&comp, c.layer)
                    .1
                    .map(|r| Drag::Roll(c.layer, r)),
                (Tool::Slip, ..) => Some(Drag::Slip(c.layer)),
                (Tool::Slide, ..) => Some(Drag::Slide(c.layer)),
                _ => None,
            };
            s.cutting.drag = drag.map(|d| (d, t));
        } else {
            s.time = t;
        }
    }
    if resp.dragged()
        && let (Some(pos), Some((drag, last))) = (pointer, s.cutting.drag)
    {
        let t = s.frame_time(t_of(pos.x));
        let dt = t - last;
        if dt.abs() > 1e-9 {
            let tempo = comp.tempo;
            let dur = comp.duration;
            s.doc.gesture("Montage", |c| match drag {
                Drag::Move(i) => {
                    if let Some(l) = c.layers.get_mut(i) {
                        crate::edit::shift_layer(l, dt, tempo.as_ref(), dur);
                    }
                }
                Drag::TrimIn(i) => {
                    if let Some(l) = c.layers.get_mut(i) {
                        let a = l.in_time(tempo.as_ref());
                        crate::edit::trim_in(l, a + dt, tempo.as_ref());
                    }
                }
                Drag::TrimOut(i) => {
                    if let Some(l) = c.layers.get_mut(i) {
                        let b = l.out_time(tempo.as_ref(), dur);
                        crate::edit::trim_out(l, b + dt, tempo.as_ref());
                    }
                }
                Drag::RippleIn(i) => cut::ripple_in(c, i, dt),
                Drag::RippleOut(i) => cut::ripple_out(c, i, dt),
                Drag::Roll(a, b) => cut::roll(c, a, b, dt),
                Drag::Slip(i) => cut::slip(c, i, -dt),
                Drag::Slide(i) => cut::slide(c, i, dt),
            });
            s.cutting.drag = Some((drag, t));
            if matches!(drag, Drag::Roll(..) | Drag::TrimIn(_) | Drag::TrimOut(_)) {
                s.time = t;
            }
        }
    }
    if resp.drag_stopped() {
        s.cutting.drag = None;
        s.doc.end_gesture();
    }
    if resp.clicked()
        && let Some(pos) = pointer
    {
        let t = s.frame_time(t_of(pos.x));
        match hit(pos) {
            Some(c) if s.cutting.tool == Tool::Blade => {
                s.doc.edit("Lame", |comp| cut::blade(comp, c.layer, t));
            }
            Some(c) => s.doc.selection.only_layer(c.layer),
            None => s.time = t,
        }
    }
    if all.is_empty() {
        p.text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            "Aucun clip : importez des vidéos (Ctrl+I) ou faites un montage auto depuis la bibliothèque",
            egui::FontId::proportional(13.0),
            Color32::GRAY,
        );
    }
}
