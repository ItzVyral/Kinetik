//! Timeline : calques (switches, parentage), propriétés dépliables, keyframes ◆, forme d'onde,
//! règle mesures/temps, magnétisme 1/16, marqueurs, zone de travail ; graph editor (Maj+F3).

use super::theme::{ACCENT, KEY_SELECTED, LABELS, PLAYHEAD};
use super::{State, graph};
use crate::doc::KeyRef;
use crate::edit;
use crate::props::{self, Animated, PropId, PropKind, Row};
use crate::ruler;
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, Vec2,
};
use kinetik_core::{Composition, LayerId};
use std::collections::{BTreeSet, HashMap};

const LEFT: f32 = 340.0;
const RULER_H: f32 = 30.0;
const WAVE_H: f32 = 46.0;
const LAYER_H: f32 = 22.0;
/// Ligne d'un clip vidéo : vignettes et forme d'onde de son audio.
const CLIP_H: f32 = 48.0;
const PROP_H: f32 = 20.0;
/// En-têtes de colonnes au-dessus des calques (AE).
const COLS_H: f32 = 18.0;

/// État de la timeline.
#[derive(Debug, Clone)]
pub struct TimelineState {
    /// Pixels par seconde.
    pub pps: f32,
    /// Temps au bord gauche des pistes.
    pub t0: f32,
    pub row_scroll: f32,
    pub expanded: BTreeSet<LayerId>,
    /// Propriétés affichées seules (P, S, R, T, A, U) par calque.
    pub filter: HashMap<LayerId, Vec<PropId>>,
    pub show_waveform: bool,
    /// Vignettes et forme d'onde des clips vidéo.
    pub thumbnails: bool,
    pub graph: bool,
    /// Temps sous le curseur au clic droit sur la règle.
    menu_time: f64,
    drag: Option<Drag>,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            pps: 120.0,
            t0: 0.0,
            row_scroll: 0.0,
            expanded: BTreeSet::new(),
            filter: HashMap::new(),
            show_waveform: true,
            thumbnails: true,
            graph: false,
            menu_time: 0.0,
            drag: None,
        }
    }
}

impl TimelineState {
    /// Affiche seulement ces propriétés ; la même demande une seconde fois les masque (AE).
    pub fn reveal(&mut self, map: HashMap<LayerId, Vec<PropId>>) {
        let same = !map.is_empty()
            && map
                .iter()
                .all(|(id, p)| self.filter.get(id) == Some(p) && self.expanded.contains(id));
        for (id, props) in map {
            if same {
                self.filter.remove(&id);
                self.expanded.remove(&id);
            } else {
                self.expanded.insert(id);
                self.filter.insert(id, props);
            }
        }
    }
}

#[derive(Debug, Clone)]
enum Drag {
    Playhead,
    Keys {
        base: Box<Composition>,
        /// Clé saisie : temps de comp d'origine.
        grabbed: f64,
        origin_x: f32,
        keys: Vec<KeyRef>,
    },
    Bar {
        base: Box<Composition>,
        layer: usize,
        part: BarPart,
        origin_x: f32,
        grabbed: f64,
    },
    PickWhip {
        child: usize,
    },
    Marquee {
        from: Pos2,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BarPart {
    Body,
    In,
    Out,
}

/// Ligne affichée.
#[derive(Debug, Clone)]
enum Line {
    /// Calque, et vrai pour un clip affiché avec ses vignettes (ligne haute).
    Layer(usize, bool),
    Header {
        label: String,
        depth: usize,
    },
    Prop {
        layer: usize,
        id: PropId,
        depth: usize,
    },
}

fn lines(s: &State, comp: &Composition) -> Vec<Line> {
    let mut out = Vec::new();
    for (i, l) in comp.layers.iter().enumerate() {
        let tall = s.timeline.thumbnails && matches!(l.kind, kinetik_core::LayerKind::Footage(_));
        out.push(Line::Layer(i, tall));
        let Some(id) = l.id else { continue };
        if !s.timeline.expanded.contains(&id) {
            continue;
        }
        match s.timeline.filter.get(&id) {
            Some(only) => {
                for p in only {
                    out.push(Line::Prop {
                        layer: i,
                        id: p.clone(),
                        depth: 1,
                    });
                }
            }
            None => {
                for r in props::rows(l) {
                    out.push(match r {
                        Row::Header { label, depth } => Line::Header {
                            label,
                            depth: depth + 1,
                        },
                        Row::Prop { id, depth } => Line::Prop {
                            layer: i,
                            id,
                            depth: depth + 1,
                        },
                    });
                }
            }
        }
    }
    out
}

fn line_height(l: &Line) -> f32 {
    match l {
        Line::Layer(_, false) => LAYER_H,
        Line::Layer(_, true) => CLIP_H,
        _ => PROP_H,
    }
}

/// Conversion temps ↔ x dans les pistes.
#[derive(Clone, Copy)]
struct Scale {
    x0: f32,
    t0: f32,
    pps: f32,
}

impl Scale {
    fn x(self, t: f64) -> f32 {
        self.x0 + (t as f32 - self.t0) * self.pps
    }
    fn t(self, x: f32) -> f64 {
        f64::from(self.t0 + (x - self.x0) / self.pps)
    }
}

/// Candidats de magnétisme : grille (1/16 ou images), tête de lecture, marqueurs, in/out et
/// keyframes des calques (sauf `exclude`).
fn snap_time(s: &State, comp: &Composition, t: f64, pps: f32, exclude: Option<usize>) -> f64 {
    let fps = comp.fps;
    if !s.snapping {
        return fps.frame_to_time(fps.time_to_frame(t));
    }
    let tempo = comp.tempo;
    let mut c = ruler::grid_candidates(t, tempo.as_ref(), fps);
    c.push(s.time);
    c.extend(comp.markers.iter().map(|m| m.time(tempo.as_ref())));
    // Magnétisme sur les frappes de grosse caisse et de caisse claire proches.
    for kind in [kinetik_core::HitKind::Kick, kinetik_core::HitKind::Snare] {
        let times = comp.hit_times(kind);
        let k = times.partition_point(|&h| h < t);
        c.extend(
            times[k.saturating_sub(1)..(k + 1).min(times.len())]
                .iter()
                .copied(),
        );
    }
    for (i, l) in comp.layers.iter().enumerate() {
        if Some(i) == exclude {
            continue;
        }
        c.push(l.in_time(tempo.as_ref()));
        c.push(l.out_time(tempo.as_ref(), comp.duration));
        c.extend(edit::layer_key_times(l, tempo.as_ref()));
    }
    let snapped = ruler::snap(t, c, f64::from(8.0 / pps));
    // Toujours sur une image au moins.
    if (snapped - t).abs() < 1e-12 {
        fps.frame_to_time(fps.time_to_frame(t))
    } else {
        snapped
    }
}

pub fn ui(ui: &mut egui::Ui, s: &mut State) {
    let Some(comp) = s.doc.comp().cloned() else {
        return;
    };
    let tempo = comp.tempo;
    let full = ui.available_rect_before_wrap();
    if !full.is_finite() || full.width() < LEFT + 20.0 || full.height() < RULER_H + 10.0 {
        return;
    }
    ui.allocate_rect(full, Sense::hover());
    let painter = ui.painter_at(full);
    painter.rect_filled(full, 0.0, Color32::from_rgb(0x1B, 0x1B, 0x1E));

    let show_wave =
        s.timeline.show_waveform && s.music.as_ref().is_some_and(|m| m.waveform.is_some());
    let header_h = RULER_H + if show_wave { WAVE_H } else { 0.0 } + COLS_H;
    let ruler_rect = Rect::from_min_max(
        Pos2::new(full.left() + LEFT, full.top()),
        Pos2::new(full.right(), full.top() + RULER_H),
    );
    let tracks = Rect::from_min_max(
        Pos2::new(full.left() + LEFT, full.top() + header_h),
        full.max,
    );
    let left_rows = Rect::from_min_max(
        Pos2::new(full.left(), full.top() + header_h),
        Pos2::new(full.left() + LEFT, full.bottom()),
    );
    let sc = Scale {
        x0: tracks.left(),
        t0: s.timeline.t0,
        pps: s.timeline.pps,
    };

    // Zoom (Ctrl+molette ou pincement) et défilement (molette).
    if ui.rect_contains_pointer(full) {
        let (scroll, zoom, ctrl, shift, hover) = ui.input(|i| {
            (
                i.smooth_scroll_delta,
                i.zoom_delta(),
                i.modifiers.command,
                i.modifiers.shift,
                i.pointer.hover_pos(),
            )
        });
        let over_tracks = hover.is_some_and(|p| p.x > tracks.left());
        if (zoom - 1.0).abs() > 1e-4 || (ctrl && scroll.y != 0.0) {
            let k = zoom * if ctrl { (scroll.y / 300.0).exp() } else { 1.0 };
            let anchor = hover.map_or(sc.t(tracks.center().x), |p| sc.t(p.x)) as f32;
            let pps = (s.timeline.pps * k).clamp(4.0, 4000.0);
            s.timeline.t0 = anchor - (anchor - s.timeline.t0) * s.timeline.pps / pps;
            s.timeline.pps = pps;
        } else if shift || (over_tracks && scroll.x != 0.0) {
            let dx = if shift { scroll.y } else { scroll.x };
            s.timeline.t0 = (s.timeline.t0 - dx / s.timeline.pps).max(-1.0);
        } else if scroll.y != 0.0 {
            s.timeline.row_scroll = (s.timeline.row_scroll - scroll.y).max(0.0);
        }
    }
    let sc = Scale {
        x0: tracks.left(),
        t0: s.timeline.t0,
        pps: s.timeline.pps,
    };

    header(
        ui,
        s,
        Rect::from_min_max(
            full.min,
            Pos2::new(full.left() + LEFT, full.top() + header_h),
        ),
    );
    columns(
        ui,
        Rect::from_min_max(
            Pos2::new(full.left(), full.top() + header_h - COLS_H),
            Pos2::new(full.right(), full.top() + header_h),
        ),
    );
    draw_ruler(ui, s, &comp, ruler_rect, sc);
    if show_wave {
        let wave_rect = Rect::from_min_max(
            Pos2::new(tracks.left(), ruler_rect.bottom()),
            Pos2::new(tracks.right(), ruler_rect.bottom() + WAVE_H),
        );
        draw_waveform(ui, s, &comp, wave_rect, sc);
    }

    // Grille musicale en fond des pistes.
    let track_painter = ui.painter_at(tracks);
    for tick in ruler::ticks(
        sc.t(tracks.left()),
        sc.t(tracks.right()),
        f64::from(sc.pps),
        14.0,
        tempo.as_ref(),
        comp.fps,
    ) {
        let a = match tick.level {
            0 => 28,
            1 => 14,
            _ => 7,
        };
        track_painter.vline(
            sc.x(tick.t),
            tracks.y_range(),
            Stroke::new(1.0, Color32::from_white_alpha(a)),
        );
    }
    // Hors comp : grisé.
    let end_x = sc.x(comp.duration);
    if end_x < tracks.right() {
        track_painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(end_x.max(tracks.left()), tracks.top()),
                tracks.max,
            ),
            0.0,
            Color32::from_black_alpha(90),
        );
    }

    let all = lines(s, &comp);
    let total_h: f32 = all.iter().map(line_height).sum();
    s.timeline.row_scroll = s
        .timeline
        .row_scroll
        .min((total_h - tracks.height() + 40.0).max(0.0));

    if s.timeline.graph {
        // Lignes à gauche, graph editor à droite.
        rows(ui, s, &comp, &all, left_rows, None, sc);
        graph::ui(ui, s, &comp, tracks, sc.t0, sc.pps);
    } else {
        // Fond des pistes : marquee et désélection.
        let bg = ui.interact(
            tracks,
            ui.scope_id().with("pistes"),
            Sense::click_and_drag(),
        );
        rows(ui, s, &comp, &all, left_rows, Some(tracks), sc);
        bg.context_menu(|ui| super::context::comp_menu(ui, s));
        if bg.clicked() && !ui.input(|i| i.modifiers.shift) {
            s.doc.selection.keys.clear();
        }
        if bg.drag_started()
            && let Some(p) = bg.interact_pointer_pos()
        {
            s.timeline.drag = Some(Drag::Marquee { from: p });
        }
        if let Some(Drag::Marquee { from }) = &s.timeline.drag
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
        {
            let r = Rect::from_two_pos(*from, p);
            ui.painter().rect(
                r,
                0.0,
                Color32::from_rgba_unmultiplied(90, 150, 255, 30),
                Stroke::new(1.0, KEY_SELECTED),
                StrokeKind::Inside,
            );
            if bg.drag_stopped() {
                select_keys_in(s, &comp, &all, r, tracks, sc);
                s.timeline.drag = None;
            }
        }
    }

    // Clip glissé depuis la bibliothèque : repère à l'instant visé, ajouté au relâchement.
    if egui::DragAndDrop::has_payload_of_type::<super::library::DraggedClip>(ui.ctx())
        && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
        && tracks.contains(pos)
    {
        let t = snap_time(s, &comp, sc.t(pos.x).max(0.0), sc.pps, None);
        let x = sc.x(t);
        ui.painter_at(full)
            .vline(x, tracks.y_range(), Stroke::new(2.0, ACCENT));
        if ui.input(|i| i.pointer.any_released())
            && let Some(clip) =
                egui::DragAndDrop::take_payload::<super::library::DraggedClip>(ui.ctx())
        {
            super::library::place(s, &clip.0, t);
        }
    }
    // Tête de lecture.
    let x = sc.x(s.time);
    if x >= tracks.left() && x <= tracks.right() {
        ui.painter_at(full).vline(
            x,
            Rect::from_min_max(Pos2::new(x, ruler_rect.top()), Pos2::new(x, full.bottom()))
                .y_range(),
            Stroke::new(1.5, PLAYHEAD),
        );
        ui.painter_at(full).add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(x - 6.0, ruler_rect.top()),
                Pos2::new(x + 6.0, ruler_rect.top()),
                Pos2::new(x, ruler_rect.top() + 9.0),
            ],
            PLAYHEAD,
            Stroke::NONE,
        ));
    }
    // Suivre la tête de lecture pendant la lecture.
    if s.playing && (x > tracks.right() - 20.0 || x < tracks.left()) {
        s.timeline.t0 = s.time as f32 - 0.1 * tracks.width() / s.timeline.pps;
    }

    // Fin des glisser.
    if ui.input(|i| i.pointer.any_released())
        && !matches!(s.timeline.drag, Some(Drag::Marquee { .. }))
    {
        if let Some(Drag::PickWhip { child }) = s.timeline.drag.take()
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
        {
            drop_pick_whip(s, &comp, &all, left_rows, child, p);
        }
        s.timeline.drag = None;
        s.doc.end_gesture();
    }
    if let Some(Drag::PickWhip { child }) = &s.timeline.drag
        && let Some(p) = ui.input(|i| i.pointer.hover_pos())
    {
        let y = row_top(
            &all,
            left_rows,
            s.timeline.row_scroll,
            |l| matches!(l, Line::Layer(i, _) if i == child),
        );
        if let Some(y) = y {
            ui.painter().line_segment(
                [
                    Pos2::new(left_rows.left() + LEFT - 60.0, y + LAYER_H / 2.0),
                    p,
                ],
                Stroke::new(1.5, ACCENT),
            );
        }
    }
}

fn row_top(all: &[Line], rect: Rect, scroll: f32, pred: impl Fn(&Line) -> bool) -> Option<f32> {
    let mut y = rect.top() - scroll;
    for l in all {
        if pred(l) {
            return Some(y);
        }
        y += line_height(l);
    }
    None
}

fn header(ui: &mut egui::Ui, s: &mut State, rect: Rect) {
    ui.scope_builder(
        UiBuilder::new().max_rect(rect.shrink2(Vec2::new(6.0, 3.0))),
        |ui| {
            ui.horizontal(|ui| {
                let fps = s.fps();
                ui.label(
                    egui::RichText::new(ruler::timecode(s.time, fps))
                        .monospace()
                        .size(16.0)
                        .color(PLAYHEAD),
                );
                if let Some(tempo) = s.tempo() {
                    ui.label(
                        egui::RichText::new(ruler::bar_beat_label(s.time, &tempo))
                            .monospace()
                            .size(14.0),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.toggle_value(&mut s.timeline.graph, "Graph")
                        .on_hover_text("Graph editor (Maj+F3)");
                    ui.toggle_value(&mut s.snapping, "📌")
                        .on_hover_text("Magnétisme : temps (1/16), images, keyframes, marqueurs");
                    ui.toggle_value(&mut s.timeline.show_waveform, "〰")
                        .on_hover_text("Forme d'onde (LL)");
                    if ui
                        .button(if s.playing { "⏸" } else { "▶" })
                        .on_hover_text("Lecture (Espace)")
                        .clicked()
                    {
                        s.toggle_play();
                    }
                });
            });
        },
    );
}

/// Ligne des en-têtes de colonnes (AE : interrupteurs, n°, nom du calque, parent et lien).
fn columns(ui: &mut egui::Ui, rect: Rect) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::from_rgb(0x22, 0x22, 0x26));
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, Color32::from_black_alpha(160)),
    );
    let font = FontId::proportional(11.0);
    let c = Color32::from_gray(150);
    let y = rect.center().y;
    for (x, text) in [
        (22.0, "👁"),
        (44.0, "⚫"),
        (64.0, "🔒"),
        (112.0, "#   Nom du calque"),
        (272.0, "Parent et lien"),
    ] {
        p.text(
            Pos2::new(rect.left() + x, y),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            c,
        );
    }
    p.vline(
        rect.left() + LEFT,
        rect.y_range(),
        Stroke::new(1.0, Color32::from_black_alpha(160)),
    );
}

fn draw_ruler(ui: &mut egui::Ui, s: &mut State, comp: &Composition, rect: Rect, sc: Scale) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::from_rgb(0x24, 0x24, 0x28));
    let tempo = comp.tempo;
    for tick in ruler::ticks(
        sc.t(rect.left()),
        sc.t(rect.right()),
        f64::from(sc.pps),
        14.0,
        tempo.as_ref(),
        comp.fps,
    ) {
        let x = sc.x(tick.t);
        let h = match tick.level {
            0 => 12.0,
            1 => 7.0,
            _ => 4.0,
        };
        p.vline(
            x,
            (rect.bottom() - h)..=rect.bottom(),
            Stroke::new(1.0, Color32::from_gray(140)),
        );
        if let Some(label) = tick.label {
            p.text(
                Pos2::new(x + 3.0, rect.top() + 2.0),
                Align2::LEFT_TOP,
                label,
                FontId::monospace(10.0),
                Color32::from_gray(190),
            );
        }
    }
    // Zone de travail.
    let (a, b) = s.work_range();
    let wa = Rect::from_min_max(
        Pos2::new(sc.x(a), rect.bottom() - 4.0),
        Pos2::new(sc.x(b), rect.bottom()),
    );
    p.rect_filled(wa, 0.0, Color32::from_rgba_unmultiplied(90, 140, 220, 110));
    // Images en cache (vert, comme AE).
    let fps = comp.fps;
    for f in s.cached_frames() {
        let t = fps.frame_to_time(f);
        let r = Rect::from_min_max(
            Pos2::new(sc.x(t), rect.bottom() - 2.0),
            Pos2::new(sc.x(t + fps.frame_duration()), rect.bottom()),
        );
        p.rect_filled(r, 0.0, Color32::from_rgb(60, 200, 90));
    }
    // Marqueurs.
    for m in &comp.markers {
        let x = sc.x(m.time(tempo.as_ref()));
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(x - 5.0, rect.top() + 14.0),
                Pos2::new(x + 5.0, rect.top() + 14.0),
                Pos2::new(x, rect.top() + 22.0),
            ],
            ACCENT,
            Stroke::NONE,
        ));
        if !m.label.is_empty() {
            p.text(
                Pos2::new(x + 6.0, rect.top() + 12.0),
                Align2::LEFT_TOP,
                &m.label,
                FontId::proportional(10.0),
                ACCENT,
            );
        }
    }
    // Scrubbing.
    let r = ui.interact(rect, ui.scope_id().with("règle"), Sense::click_and_drag());
    if (r.clicked() || r.dragged() || r.drag_started())
        && let Some(pos) = r.interact_pointer_pos()
    {
        s.timeline.drag = Some(Drag::Playhead);
        let shift = ui.input(|i| i.modifiers.shift);
        let mut t = sc.t(pos.x).clamp(0.0, comp.duration);
        if shift || s.snapping {
            t = snap_time(s, comp, t, sc.pps, None);
        }
        let changed = (s.frame_time(t) - s.time).abs() > 1e-9;
        s.seek(t);
        if changed && !s.playing {
            s.scrub_audio();
        }
    }
    if r.secondary_clicked()
        && let Some(pos) = r.interact_pointer_pos()
    {
        s.timeline.menu_time = sc.t(pos.x);
    }
    let t = s.timeline.menu_time;
    r.context_menu(|ui| super::context::ruler_menu(ui, s, t));
}

fn draw_waveform(ui: &mut egui::Ui, s: &State, comp: &Composition, rect: Rect, sc: Scale) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::from_rgb(0x1F, 0x26, 0x24));
    let (Some(m), Some(audio)) = (s.music.as_ref(), comp.audio.as_ref()) else {
        return;
    };
    let Some(w) = m.waveform.as_ref() else { return };
    let cols = rect.width().max(1.0) as usize;
    let (t0, t1) = (
        sc.t(rect.left()) + audio.start_in_file,
        sc.t(rect.right()) + audio.start_in_file,
    );
    let mid = rect.center().y;
    let half = rect.height() / 2.0 - 2.0;
    // Atténuée sous les frappes, qui restent lisibles par-dessus.
    let color = if comp.hits.is_empty() {
        Color32::from_rgb(90, 200, 160)
    } else {
        Color32::from_rgb(52, 96, 84)
    };
    for (c, (lo, hi)) in w.peaks(t0, t1, cols).into_iter().enumerate() {
        let x = rect.left() + c as f32 + 0.5;
        p.vline(
            x,
            (mid - hi.clamp(-1.0, 1.0) * half)
                ..=(mid - lo.clamp(-1.0, 1.0) * half).max(mid - hi.clamp(-1.0, 1.0) * half + 1.0),
            Stroke::new(1.0, color),
        );
    }
    draw_hits(&p, comp, rect, sc);
}

/// Couleur des frappes de chaque type (timeline).
pub(super) fn hit_color(kind: kinetik_core::HitKind) -> Color32 {
    match kind {
        kinetik_core::HitKind::Kick => Color32::from_rgb(255, 90, 90),
        kinetik_core::HitKind::Snare => Color32::from_rgb(255, 210, 80),
        kinetik_core::HitKind::Hat => Color32::from_rgb(110, 220, 255),
        kinetik_core::HitKind::Bass => Color32::from_rgb(190, 130, 255),
        kinetik_core::HitKind::Voice => Color32::from_rgb(255, 140, 200),
    }
}

/// Frappes détectées par-dessus la forme d'onde : une rangée par type.
fn draw_hits(p: &egui::Painter, comp: &Composition, rect: Rect, sc: Scale) {
    let kinds: Vec<_> = kinetik_core::HitKind::ALL
        .into_iter()
        .filter(|k| !comp.hit_times(*k).is_empty())
        .collect();
    if kinds.is_empty() {
        return;
    }
    let row = rect.height() / kinds.len() as f32;
    let (t0, t1) = (sc.t(rect.left()), sc.t(rect.right()));
    for (r, kind) in kinds.iter().enumerate() {
        let y = rect.top() + r as f32 * row;
        let color = hit_color(*kind);
        let times = comp.hit_times(*kind);
        let from = times.partition_point(|&t| t < t0);
        for &t in times[from..].iter().take_while(|&&t| t <= t1) {
            let x = sc.x(t);
            p.vline(x, y + 1.0..=y + row - 1.0, Stroke::new(2.0, color));
        }
        p.text(
            Pos2::new(rect.left() + 3.0, y + row / 2.0),
            egui::Align2::LEFT_CENTER,
            kind.key()[..1].to_uppercase(),
            egui::FontId::monospace(9.0),
            color,
        );
    }
}

/// Lignes de gauche (calques, propriétés) et, si `tracks`, leurs pistes.
fn rows(
    ui: &mut egui::Ui,
    s: &mut State,
    comp: &Composition,
    all: &[Line],
    left: Rect,
    tracks: Option<Rect>,
    sc: Scale,
) {
    let tempo = comp.tempo;
    let mut y = left.top() - s.timeline.row_scroll;
    let clip_left = ui.painter_at(left);
    for line in all {
        let h = line_height(line);
        let row = Rect::from_min_size(Pos2::new(left.left(), y), Vec2::new(LEFT, h));
        y += h;
        if row.bottom() < left.top() || row.top() > left.bottom() {
            continue;
        }
        let track = tracks.map(|t| {
            Rect::from_min_max(
                Pos2::new(t.left(), row.top()),
                Pos2::new(t.right(), row.bottom()),
            )
        });
        match line {
            Line::Layer(i, _) => {
                let selected = s.doc.selection.layers.contains(i);
                let fill = if selected {
                    Color32::from_rgb(0x34, 0x3B, 0x4A)
                } else {
                    Color32::from_rgb(0x26, 0x26, 0x2B)
                };
                clip_left.rect_filled(row, 0.0, fill);
                clip_left.hline(
                    row.x_range(),
                    row.bottom(),
                    Stroke::new(1.0, Color32::from_black_alpha(120)),
                );
                layer_left(ui, s, comp, *i, row.intersect(left));
                if let Some(track) = track {
                    let tp = ui.painter_at(track.intersect(tracks.unwrap_or(track)));
                    if selected {
                        tp.rect_filled(track, 0.0, Color32::from_white_alpha(6));
                    }
                    layer_bar(ui, s, comp, *i, track, sc);
                }
            }
            Line::Header { label, depth } => {
                clip_left.text(
                    Pos2::new(row.left() + 14.0 + *depth as f32 * 14.0, row.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(11.5),
                    Color32::from_gray(170),
                );
            }
            Line::Prop { layer, id, depth } => {
                prop_left(ui, s, comp, *layer, id, *depth, row.intersect(left));
                if let Some(track) = track {
                    prop_keys(ui, s, comp, *layer, id, track, sc, tempo);
                }
            }
        }
    }
}

fn layer_left(ui: &mut egui::Ui, s: &mut State, comp: &Composition, i: usize, row: Rect) {
    let Some(l) = comp.layers.get(i) else { return };
    let id = l.id;
    let color = LABELS[l.id.map_or(i, |id| id.0 as usize) % LABELS.len()];
    ui.painter().rect_filled(
        Rect::from_min_size(row.min + Vec2::new(4.0, 6.0), Vec2::new(8.0, 10.0)),
        1.0,
        color,
    );
    let mut toggles = (l.switches.visible, l.switches.solo, l.switches.locked);
    let expanded = id.is_some_and(|id| s.timeline.expanded.contains(&id));
    let mut toggle_expand = false;
    let mut select = false;
    let mut whip = false;
    let mut parent_change: Option<Option<LayerId>> = None;
    let mut name_resp = None;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(row.shrink2(Vec2::new(16.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let eye = if toggles.0 { "👁" } else { "  " };
            ui.toggle_value(&mut toggles.0, eye)
                .on_hover_text("Visible");
            ui.toggle_value(&mut toggles.1, "⚫").on_hover_text("Solo");
            ui.toggle_value(&mut toggles.2, "🔒")
                .on_hover_text("Verrouillé");
            if ui.small_button(if expanded { "⏷" } else { "⏵" }).clicked() {
                toggle_expand = true;
            }
            let name = egui::RichText::new(format!("{}  {}", i + 1, l.name)).size(12.5);
            let r = ui.add_sized(
                [150.0, 18.0],
                egui::Label::new(name).truncate().sense(Sense::click()),
            );
            if r.clicked() {
                select = true;
            }
            name_resp = Some(r);
            // Pick whip (@) et liste des parents.
            let w = ui
                .add(egui::Label::new("@").sense(Sense::drag()))
                .on_hover_text("Glisser sur un calque pour le choisir comme parent");
            if w.drag_started() {
                whip = true;
            }
            let parent_name = l
                .parent
                .and_then(|p| comp.layer(p))
                .map_or_else(|| "Aucun".to_owned(), |p| p.name.clone());
            egui::ComboBox::from_id_salt(("parent", i))
                .selected_text(parent_name)
                .width(64.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(l.parent.is_none(), "Aucun").clicked() {
                        parent_change = Some(None);
                    }
                    for (j, other) in comp.layers.iter().enumerate() {
                        if j != i
                            && let Some(oid) = other.id
                            && ui
                                .selectable_label(
                                    l.parent == Some(oid),
                                    format!("{} {}", j + 1, other.name),
                                )
                                .clicked()
                        {
                            parent_change = Some(Some(oid));
                        }
                    }
                });
        },
    );
    if let Some(r) = name_resp {
        r.context_menu(|ui| super::context::layer_menu(ui, s, i));
    }
    if toggles != (l.switches.visible, l.switches.solo, l.switches.locked) {
        s.doc.edit("Switches du calque", |c| {
            if let Some(l) = c.layers.get_mut(i) {
                (l.switches.visible, l.switches.solo, l.switches.locked) = toggles;
            }
        });
    }
    if let Some(p) = parent_change {
        s.doc.edit("Parent", |c| {
            if let Some(l) = c.layers.get_mut(i) {
                l.parent = p;
            }
        });
    }
    if toggle_expand && let Some(id) = id {
        if expanded {
            s.timeline.expanded.remove(&id);
        } else {
            s.timeline.expanded.insert(id);
        }
        s.timeline.filter.remove(&id);
    }
    if select {
        if ui.input(|i| i.modifiers.command || i.modifiers.shift) {
            if !s.doc.selection.layers.remove(&i) {
                s.doc.selection.layers.insert(i);
            }
        } else {
            s.doc.selection.only_layer(i);
        }
    }
    if whip {
        s.timeline.drag = Some(Drag::PickWhip { child: i });
    }
}

fn drop_pick_whip(
    s: &mut State,
    comp: &Composition,
    all: &[Line],
    left: Rect,
    child: usize,
    p: Pos2,
) {
    let mut y = left.top() - s.timeline.row_scroll;
    for line in all {
        let h = line_height(line);
        if let Line::Layer(j, _) = line
            && p.y >= y
            && p.y < y + h
            && *j != child
            && let Some(pid) = comp.layers.get(*j).and_then(|l| l.id)
        {
            s.doc.edit("Parent (pick whip)", |c| {
                if let Some(l) = c.layers.get_mut(child) {
                    l.parent = Some(pid);
                }
            });
            return;
        }
        y += h;
    }
}

/// Vignettes du clip (au bon instant du média pour chaque position) et forme d'onde de son
/// audio, dans la barre du calque.
fn clip_strip(
    s: &mut State,
    p: &egui::Painter,
    l: &kinetik_core::Layer,
    path: &std::path::Path,
    bar: Rect,
    sc: Scale,
    tempo: Option<&kinetik_core::Tempo>,
) {
    let wave_h = 10.0;
    let thumbs_rect = Rect::from_min_max(bar.min, Pos2::new(bar.max.x, bar.max.y - wave_h));
    let clip = p.with_clip_rect(bar.intersect(p.clip_rect()));
    if let Some(strip) = s.thumbs.strip(path) {
        let tw = strip.width();
        if tw > 1.0 {
            let th = thumbs_rect.height();
            let w = tw * th / super::thumbs::THUMB_H as f32;
            let left = clip.clip_rect().left().max(thumbs_rect.left());
            let mut x = thumbs_rect.left() + ((left - thumbs_rect.left()) / w).floor() * w;
            while x < thumbs_rect.right().min(clip.clip_rect().right()) {
                let media_t = l.local_time(sc.t(x + w / 2.0), tempo);
                if let Some(tex) = strip.at(media_t) {
                    clip.image(
                        tex.id(),
                        Rect::from_min_size(Pos2::new(x, thumbs_rect.top()), Vec2::new(w, th)),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_white_alpha(230),
                    );
                }
                x += w;
            }
        }
    }
    if let Some(wave) = s.thumbs.wave(path) {
        let r = Rect::from_min_max(Pos2::new(bar.min.x, bar.max.y - wave_h), bar.max);
        let visible = r.intersect(clip.clip_rect());
        if visible.width() >= 1.0 {
            clip.rect_filled(visible, 0.0, Color32::from_black_alpha(140));
            let cols = visible.width() as usize;
            let (t0, t1) = (
                l.local_time(sc.t(visible.left()), tempo),
                l.local_time(sc.t(visible.right()), tempo),
            );
            let cy = r.center().y;
            // Normalisée sur le pic du clip : un dialogue à −30 dB reste lisible.
            let peak = wave.levels.last().map_or(1.0, |l| {
                l.iter().fold(1e-3f32, |m, &(lo, hi)| m.max(hi).max(-lo))
            });
            for (k, (lo, hi)) in wave.peaks(t0, t1, cols).into_iter().enumerate() {
                let x = visible.left() + k as f32 + 0.5;
                let a = (hi.max(-lo) / peak).clamp(0.0, 1.0) * wave_h * 0.5;
                clip.vline(
                    x,
                    (cy - a)..=(cy + a),
                    Stroke::new(1.0, Color32::from_rgb(120, 220, 170)),
                );
            }
        }
    }
}

fn layer_bar(
    ui: &mut egui::Ui,
    s: &mut State,
    comp: &Composition,
    i: usize,
    track: Rect,
    sc: Scale,
) {
    let Some(l) = comp.layers.get(i) else { return };
    let tempo = comp.tempo;
    let (a, b) = (
        l.in_time(tempo.as_ref()),
        l.out_time(tempo.as_ref(), comp.duration),
    );
    let bar = Rect::from_min_max(
        Pos2::new(sc.x(a), track.top() + 3.0),
        Pos2::new(sc.x(b), track.bottom() - 3.0),
    );
    let color = LABELS[l.id.map_or(i, |id| id.0 as usize) % LABELS.len()];
    let selected = s.doc.selection.layers.contains(&i);
    let p = ui.painter_at(track);
    p.rect_filled(
        bar,
        2.0,
        color.gamma_multiply(if selected { 0.75 } else { 0.45 }),
    );
    if let kinetik_core::LayerKind::Footage(asset) = &l.kind
        && s.timeline.thumbnails
        && bar.height() > 30.0
        && let Some(path) = s.media_path(asset)
    {
        clip_strip(s, &p, l, &path, bar, sc, tempo.as_ref());
    }
    if selected {
        p.rect_stroke(
            bar,
            2.0,
            Stroke::new(1.0, Color32::WHITE),
            StrokeKind::Inside,
        );
    }
    if l.switches.locked {
        return;
    }
    let base_id = ui.scope_id().with(("barre", l.id));
    let edge = 5.0;
    let parts = [
        (BarPart::Body, bar.shrink2(Vec2::new(edge, 0.0))),
        (
            BarPart::In,
            Rect::from_min_max(bar.min, Pos2::new(bar.left() + edge, bar.bottom())),
        ),
        (
            BarPart::Out,
            Rect::from_min_max(Pos2::new(bar.right() - edge, bar.top()), bar.max),
        ),
    ];
    for (part, r) in parts {
        if !r.is_positive() {
            continue;
        }
        let resp = ui.interact(
            r.intersect(track),
            base_id.with(part as u8),
            Sense::click_and_drag(),
        );
        if part != BarPart::Body && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        resp.context_menu(|ui| super::context::layer_menu(ui, s, i));
        if resp.clicked() {
            if ui.input(|i| i.modifiers.shift) {
                s.doc.selection.layers.insert(i);
            } else {
                s.doc.selection.only_layer(i);
            }
        }
        if resp.drag_started()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            if !s.doc.selection.layers.contains(&i) {
                s.doc.selection.only_layer(i);
            }
            let grabbed = match part {
                BarPart::Body | BarPart::In => a,
                BarPart::Out => b,
            };
            s.timeline.drag = Some(Drag::Bar {
                base: Box::new(comp.clone()),
                layer: i,
                part,
                origin_x: pos.x,
                grabbed,
            });
        }
    }
    if let Some(Drag::Bar {
        base,
        layer,
        part,
        origin_x,
        grabbed,
    }) = s.timeline.drag.clone()
        && layer == i
        && let Some(pos) = ui.input(|inp| inp.pointer.hover_pos())
    {
        let target = snap_time(
            s,
            &base,
            grabbed + f64::from((pos.x - origin_x) / sc.pps),
            sc.pps,
            Some(layer),
        );
        let dt = target - grabbed;
        let label = match part {
            BarPart::Body => "Déplacer le calque",
            BarPart::In => "Couper le début",
            BarPart::Out => "Couper la fin",
        };
        s.doc.gesture(label, |c| {
            *c = (*base).clone();
            let tempo = c.tempo;
            let dur = c.duration;
            if let Some(l) = c.layers.get_mut(layer) {
                match part {
                    BarPart::Body => edit::shift_layer(l, dt, tempo.as_ref(), dur),
                    BarPart::In => edit::trim_in(l, target, tempo.as_ref()),
                    BarPart::Out => edit::trim_out(l, target, tempo.as_ref()),
                }
            }
        });
    }
}

fn prop_left(
    ui: &mut egui::Ui,
    s: &mut State,
    comp: &Composition,
    i: usize,
    id: &PropId,
    depth: usize,
    row: Rect,
) {
    let Some(layer) = comp.layers.get(i) else {
        return;
    };
    let Some(prop) = props::prop(layer, id) else {
        return;
    };
    let tempo = comp.tempo;
    let local = layer.local_time(s.time, tempo.as_ref());
    let animated = prop.is_animated();
    let highlighted = s.doc.selection.prop.as_ref() == Some(&(i, id.clone()));
    if highlighted {
        ui.painter()
            .rect_filled(row, 0.0, Color32::from_rgb(0x2E, 0x34, 0x40));
    }
    let mut values = prop.components_at(local, tempo.as_ref());
    let kind = prop.kind();
    let mut stopwatch = false;
    let mut add_key = false;
    let mut select = false;
    let mut changed = false;
    let mut done = false;
    let mut label_resp = None;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(
                row.shrink2(Vec2::new(4.0, 0.0))
                    .with_min_x(row.left() + 10.0 + depth as f32 * 14.0),
            )
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let sw = ui
                .add(
                    egui::Button::new(egui::RichText::new("⏱").color(if animated {
                        ACCENT
                    } else {
                        Color32::GRAY
                    }))
                    .frame(false),
                )
                .on_hover_text("Chronomètre : animer la propriété");
            stopwatch = sw.clicked();
            if animated {
                add_key = ui
                    .add(egui::Button::new("♦").frame(false))
                    .on_hover_text("Ajouter une keyframe")
                    .clicked();
            }
            let label = ui.add_sized(
                [96.0, 16.0],
                egui::Label::new(egui::RichText::new(id.label()).size(12.0))
                    .truncate()
                    .sense(Sense::click()),
            );
            select = label.clicked();
            label_resp = Some(label);
            match kind {
                PropKind::Scalar | PropKind::Vec2 => {
                    for v in &mut values {
                        let r = ui.add(egui::DragValue::new(v).speed(0.5).max_decimals(2));
                        changed |= r.changed();
                        done |= r.drag_stopped() || r.lost_focus();
                    }
                }
                PropKind::Color => {
                    let mut rgba = [
                        values[0] as f32,
                        values[1] as f32,
                        values[2] as f32,
                        values.get(3).copied().unwrap_or(1.0) as f32,
                    ];
                    let r = ui.color_edit_button_rgba_unmultiplied(&mut rgba);
                    if r.changed() {
                        values = rgba.iter().map(|&x| f64::from(x)).collect();
                        changed = true;
                    }
                    done |= !r.has_focus() && r.changed();
                }
            }
        },
    );
    if let Some(r) = label_resp {
        r.context_menu(|ui| super::context::prop_menu(ui, s, i, id, animated));
    }
    let id = id.clone();
    if stopwatch {
        s.doc.edit("Chronomètre", |c| {
            if let Some(p) = c.layers.get_mut(i).and_then(|l| props::prop_mut(l, &id)) {
                p.toggle_stopwatch(local, tempo.as_ref());
            }
        });
    }
    if add_key {
        s.doc.edit("Ajouter une keyframe", |c| {
            if let Some(p) = c.layers.get_mut(i).and_then(|l| props::prop_mut(l, &id)) {
                p.add_key(local, tempo.as_ref());
            }
        });
    }
    if changed {
        let label = format!("Modifier {}", id.label());
        s.doc.gesture(&label, |c| {
            if let Some(p) = c.layers.get_mut(i).and_then(|l| props::prop_mut(l, &id)) {
                p.set_components(local, &values, tempo.as_ref());
            }
        });
    }
    if done {
        s.doc.end_gesture();
    }
    if select {
        s.doc.selection.prop = Some((i, id));
        s.doc.selection.only_layer(i);
    }
}

#[allow(clippy::too_many_arguments, reason = "dessin d'une piste")]
fn prop_keys(
    ui: &mut egui::Ui,
    s: &mut State,
    comp: &Composition,
    i: usize,
    id: &PropId,
    track: Rect,
    sc: Scale,
    tempo: Option<kinetik_core::Tempo>,
) {
    let Some(layer) = comp.layers.get(i) else {
        return;
    };
    let Some(prop) = props::prop(layer, id) else {
        return;
    };
    let times: Vec<f64> = prop
        .key_times(tempo.as_ref())
        .into_iter()
        .map(|t| layer.comp_time(t, tempo.as_ref()))
        .collect();
    let p = ui.painter_at(track);
    p.hline(
        track.x_range(),
        track.bottom(),
        Stroke::new(1.0, Color32::from_black_alpha(60)),
    );
    for (k, &t) in times.iter().enumerate() {
        let c = Pos2::new(sc.x(t), track.center().y);
        if c.x < track.left() - 8.0 || c.x > track.right() + 8.0 {
            continue;
        }
        let key = KeyRef {
            layer: i,
            prop: id.clone(),
            key: k,
        };
        let selected = s.doc.selection.keys.contains(&key);
        let r = 5.5;
        let shape = |fill: Color32| {
            egui::Shape::convex_polygon(
                vec![
                    c + Vec2::new(0.0, -r),
                    c + Vec2::new(r, 0.0),
                    c + Vec2::new(0.0, r),
                    c + Vec2::new(-r, 0.0),
                ],
                fill,
                Stroke::new(1.0, Color32::from_black_alpha(200)),
            )
        };
        p.add(shape(if selected {
            KEY_SELECTED
        } else {
            Color32::from_gray(200)
        }));
        let resp = ui.interact(
            Rect::from_center_size(c, Vec2::splat(12.0)).intersect(track),
            ui.scope_id().with(("clé", i, id, k)),
            Sense::click_and_drag(),
        );
        let shift = ui.input(|inp| inp.modifiers.shift);
        if resp.clicked() || (resp.drag_started() && !selected) {
            if shift {
                if !s.doc.selection.keys.remove(&key) {
                    s.doc.selection.keys.insert(key.clone());
                }
            } else {
                s.doc.selection.keys.clear();
                s.doc.selection.keys.insert(key.clone());
            }
            s.doc.selection.prop = Some((i, id.clone()));
        }
        if resp.double_clicked() {
            s.seek(t);
        }
        if resp.secondary_clicked() && !selected {
            s.doc.selection.keys.clear();
            s.doc.selection.keys.insert(key.clone());
            s.doc.selection.prop = Some((i, id.clone()));
        }
        resp.context_menu(|ui| super::context::key_menu(ui, s));
        if resp.drag_started()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            s.timeline.drag = Some(Drag::Keys {
                base: Box::new(comp.clone()),
                grabbed: t,
                origin_x: pos.x,
                keys: s.doc.selection.keys.iter().cloned().collect(),
            });
        }
    }
    // Glisser des clés sélectionnées (traité une fois, sur la piste de la clé saisie).
    if let Some(Drag::Keys {
        base,
        grabbed,
        origin_x,
        keys,
    }) = s.timeline.drag.clone()
        && keys.first().is_some_and(|k| k.layer == i && k.prop == *id)
        && let Some(pos) = ui.input(|inp| inp.pointer.hover_pos())
    {
        let target = snap_time(
            s,
            &base,
            grabbed + f64::from((pos.x - origin_x) / sc.pps),
            sc.pps,
            None,
        );
        let dt = target - grabbed;
        let mut groups: Vec<(usize, PropId, Vec<usize>)> = Vec::new();
        for k in &keys {
            match groups.iter_mut().find(|g| g.0 == k.layer && g.1 == k.prop) {
                Some(g) => g.2.push(k.key),
                None => groups.push((k.layer, k.prop.clone(), vec![k.key])),
            }
        }
        let mut new_sel = BTreeSet::new();
        s.doc.gesture("Déplacer des keyframes", |c| {
            *c = (*base).clone();
            let tempo = c.tempo;
            for (l, pid, idx) in &groups {
                let Some(layer) = c.layers.get_mut(*l) else {
                    continue;
                };
                // dt en temps de comp → temps local (étirement).
                let local_dt = dt * 100.0
                    / if layer.stretch.abs() < 1e-9 {
                        100.0
                    } else {
                        layer.stretch
                    };
                if let Some(p) = props::prop_mut(layer, pid) {
                    for k in p.shift_keys(idx, local_dt, tempo.as_ref()) {
                        new_sel.insert(KeyRef {
                            layer: *l,
                            prop: pid.clone(),
                            key: k,
                        });
                    }
                }
            }
        });
        s.doc.selection.keys = new_sel;
    }
}

/// Sélectionne les keyframes dans le rectangle `r` (écran).
fn select_keys_in(
    s: &mut State,
    comp: &Composition,
    all: &[Line],
    r: Rect,
    tracks: Rect,
    sc: Scale,
) {
    let tempo = comp.tempo;
    if !ui_shift_held(s) {
        s.doc.selection.keys.clear();
    }
    let mut y = tracks.top() - s.timeline.row_scroll;
    for line in all {
        let h = line_height(line);
        let cy = y + h / 2.0;
        y += h;
        let Line::Prop { layer, id, .. } = line else {
            continue;
        };
        if cy < r.top() || cy > r.bottom() {
            continue;
        }
        let Some(l) = comp.layers.get(*layer) else {
            continue;
        };
        let Some(p) = props::prop(l, id) else {
            continue;
        };
        for (k, t) in p.key_times(tempo.as_ref()).into_iter().enumerate() {
            let x = sc.x(l.comp_time(t, tempo.as_ref()));
            if x >= r.left() && x <= r.right() {
                s.doc.selection.keys.insert(KeyRef {
                    layer: *layer,
                    prop: id.clone(),
                    key: k,
                });
            }
        }
    }
}

fn ui_shift_held(_s: &State) -> bool {
    false
}

/// Propriété (pour le graph editor) : (calque, id, propriété).
pub(super) fn selected_prop<'a>(
    s: &State,
    comp: &'a Composition,
) -> Option<(usize, PropId, &'a dyn Animated)> {
    let (i, id) = s.doc.selection.prop.clone()?;
    let l = comp.layers.get(i)?;
    let p = props::prop(l, &id)?;
    Some((i, id, p))
}
