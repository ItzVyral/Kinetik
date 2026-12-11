//! Viewer de composition : image rendue par Vello (même GPU qu'egui), zoom/pan, zones de
//! sécurité, poignées de transform, plume, outils texte et forme, Roto Brush.

use super::theme::ACCENT;
use super::{State, Tool};
use crate::edit;
use crate::props::{self, PropId, TransformField};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use glam::{DMat4, DVec2, DVec3};
use kinetik_anim::{evaluate_transform, world_matrices};
use kinetik_core::{
    Color, Composition, Layer, LayerKind, Path, Property, ShapeGroup, ShapeItem, ShapeLayer, Vertex,
};

/// État du viewer.
#[derive(Debug, Clone)]
pub struct ViewerState {
    /// Zoom (1 = 100 %) ; `None` : ajusté à la fenêtre.
    pub zoom: Option<f32>,
    pub pan: Vec2,
    /// Damier sous les zones transparentes (bouton « grille de transparence » d'AE).
    pub transparency_grid: bool,
    /// Rayon du pinceau Roto Brush (px du média).
    pub roto_radius: f64,
    drag: Option<Drag>,
}

#[derive(Debug, Clone)]
enum Drag {
    Pan,
    Move {
        layer: usize,
        last: DVec2,
    },
    Scale {
        layer: usize,
        anchor: Pos2,
        start_dist: f32,
        start: Vec<f64>,
    },
    Rotate {
        layer: usize,
        anchor: Pos2,
        last_angle: f32,
    },
    Anchor {
        layer: usize,
        last: DVec2,
    },
    Vertex {
        layer: usize,
        group: usize,
        item: usize,
        vertex: usize,
    },
    NewShape {
        from: DVec2,
        ellipse: bool,
    },
    /// Coup de Roto Brush en cours (px du média, repère du calque).
    Roto {
        layer: usize,
        foreground: bool,
        points: Vec<DVec2>,
    },
}

impl Default for ViewerState {
    fn default() -> Self {
        Self {
            zoom: None,
            pan: Vec2::ZERO,
            transparency_grid: false,
            roto_radius: 20.0,
            drag: None,
        }
    }
}

impl ViewerState {
    pub fn fit(&mut self) {
        self.zoom = None;
        self.pan = Vec2::ZERO;
    }
}

/// Repère écran ↔ composition.
#[derive(Clone, Copy)]
struct View {
    origin: Pos2,
    zoom: f32,
}

impl View {
    fn to_screen(self, p: DVec2) -> Pos2 {
        self.origin + Vec2::new(p.x as f32, p.y as f32) * self.zoom
    }
    fn to_comp(self, p: Pos2) -> DVec2 {
        let v = (p - self.origin) / self.zoom;
        DVec2::new(f64::from(v.x), f64::from(v.y))
    }
}

pub(super) fn apply(m: &DMat4, p: DVec2) -> DVec2 {
    let v = m.transform_point3(DVec3::new(p.x, p.y, 0.0));
    DVec2::new(v.x, v.y)
}

/// Vecteur du repère comp vers le repère parent d'un calque (partie linéaire seulement).
pub(super) fn to_parent(comp: &Composition, world: &[DMat4], layer: &Layer, v: DVec2) -> DVec2 {
    let parent = layer
        .parent
        .and_then(|p| comp.layer_index(p))
        .and_then(|i| world.get(i));
    match parent {
        Some(m) => {
            let r = m.inverse().transform_vector3(DVec3::new(v.x, v.y, 0.0));
            DVec2::new(r.x, r.y)
        }
        None => v,
    }
}

/// Fixe une propriété du transform à `t` (keyframe si animée, comme AE).
pub(super) fn set_transform(
    c: &mut Composition,
    i: usize,
    f: TransformField,
    t: f64,
    value: &[f64],
) {
    let tempo = c.tempo;
    if let Some(l) = c.layers.get_mut(i) {
        let local = l.local_time(t, tempo.as_ref());
        if let Some(p) = props::prop_mut(l, &PropId::Transform(f)) {
            p.set_components(local, value, tempo.as_ref());
        }
    }
}

pub(super) fn transform_value(c: &Composition, i: usize, f: TransformField, t: f64) -> Vec<f64> {
    let tempo = c.tempo;
    c.layers
        .get(i)
        .and_then(|l| {
            let local = l.local_time(t, tempo.as_ref());
            props::prop(l, &PropId::Transform(f)).map(|p| p.components_at(local, tempo.as_ref()))
        })
        .unwrap_or_default()
}

/// Matrice d'un groupe de formes à `local_t`.
fn group_matrix(g: &ShapeGroup, local_t: f64, tempo: Option<&kinetik_core::Tempo>) -> DMat4 {
    evaluate_transform(&g.transform, local_t, tempo).matrix()
}

/// Tracés éditables (premier niveau de groupe) : (groupe, élément, matrice calque→tracé).
fn editable_paths(
    layer: &Layer,
    local_t: f64,
    tempo: Option<&kinetik_core::Tempo>,
) -> Vec<(usize, usize, DMat4, Path)> {
    let LayerKind::Shape(s) = &layer.kind else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (gi, g) in s.groups.iter().enumerate() {
        let m = group_matrix(g, local_t, tempo);
        for (ii, item) in g.items.iter().enumerate() {
            if let ShapeItem::Path {
                path: Property::Static(p),
            } = item
            {
                out.push((gi, ii, m, p.clone()));
            }
        }
    }
    out
}

/// Hauteur de la barre du bas du panneau Composition (AE).
const FOOTER_H: f32 = 26.0;

pub fn ui(ui: &mut egui::Ui, s: &mut State) {
    let avail = ui.available_size();
    let (resp, painter) = ui.allocate_painter(
        Vec2::new(avail.x, (avail.y - FOOTER_H).max(40.0)),
        Sense::click_and_drag(),
    );
    image_area(ui, s, &resp, &painter);
    footer(ui, s);
}

/// Damier gris clair / gris moyen d'AE sous les zones transparentes.
fn checkerboard(painter: &egui::Painter, r: Rect) {
    painter.rect_filled(r, 0.0, Color32::from_gray(0xCC));
    let cell = 10.0;
    let clip = painter.with_clip_rect(r);
    let (nx, ny) = (
        (r.width() / cell).ceil() as i32,
        (r.height() / cell).ceil() as i32,
    );
    for j in 0..ny {
        for i in (j % 2..nx).step_by(2) {
            clip.rect_filled(
                Rect::from_min_size(
                    r.min + Vec2::new(i as f32 * cell, j as f32 * cell),
                    Vec2::splat(cell),
                ),
                0.0,
                Color32::from_gray(0x99),
            );
        }
    }
}

fn image_area(ui: &mut egui::Ui, s: &mut State, resp: &egui::Response, painter: &egui::Painter) {
    let resp = resp.clone();
    let rect = resp.rect;
    painter.rect_filled(rect, 0.0, Color32::from_rgb(0x2A, 0x2A, 0x2E));
    let Some(comp) = s.doc.comp().cloned() else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Aucune composition",
            egui::FontId::proportional(16.0),
            Color32::GRAY,
        );
        return;
    };
    let size = Vec2::new(comp.size.0 as f32, comp.size.1 as f32);
    let fit = ((rect.width() - 24.0) / size.x)
        .min((rect.height() - 24.0) / size.y)
        .max(0.01);
    let zoom = s.viewer.zoom.unwrap_or(fit);
    let view = View {
        origin: rect.center() + s.viewer.pan - size * zoom / 2.0,
        zoom,
    };
    let comp_rect = Rect::from_min_size(view.origin, size * zoom);
    s.view_zoom = zoom * ui.ctx().pixels_per_point();

    // Image (damier dessous si la comp a un fond transparent).
    if s.viewer.transparency_grid {
        checkerboard(painter, comp_rect.intersect(rect));
    }
    let tex = s.viewer_texture();
    match tex {
        Ok((id, _)) => {
            painter.image(
                id,
                comp_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        Err(e) => {
            painter.rect_filled(comp_rect, 0.0, Color32::BLACK);
            painter.text(
                comp_rect.center(),
                egui::Align2::CENTER_CENTER,
                e,
                egui::FontId::proportional(14.0),
                Color32::LIGHT_RED,
            );
        }
    }
    painter.rect_stroke(
        comp_rect,
        0.0,
        Stroke::new(1.0, Color32::from_gray(90)),
        StrokeKind::Outside,
    );
    if s.safe_zones {
        for (k, a) in [(0.9, 120), (0.8, 90)] {
            let r = Rect::from_center_size(comp_rect.center(), comp_rect.size() * k);
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, Color32::from_white_alpha(a)),
                StrokeKind::Middle,
            );
        }
        let c = comp_rect.center();
        let stroke = Stroke::new(1.0, Color32::from_white_alpha(110));
        painter.line_segment([c - Vec2::X * 12.0, c + Vec2::X * 12.0], stroke);
        painter.line_segment([c - Vec2::Y * 12.0, c + Vec2::Y * 12.0], stroke);
    }

    let t = s.frame_time(s.time);
    let tempo = comp.tempo;
    let world = world_matrices(&comp, t);
    let bounds = s.layer_bounds();

    // Contour des calques sélectionnés, point d'ancrage, poignées.
    let mut handles: Vec<(usize, Vec<Pos2>, Pos2)> = Vec::new();
    for &i in &s.doc.selection.layers {
        let (Some(layer), Some(m)) = (comp.layers.get(i), world.get(i)) else {
            continue;
        };
        let local = layer.local_time(t, tempo.as_ref());
        let anchor = evaluate_transform(&layer.transform, local, tempo.as_ref()).anchor;
        let anchor_s = view.to_screen(apply(m, DVec2::new(anchor.x, anchor.y)));
        let mut corners = Vec::new();
        if let Some(Some(b)) = bounds.get(i) {
            corners = [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)]
                .iter()
                .map(|&(x, y)| view.to_screen(apply(m, DVec2::new(x, y))))
                .collect();
            let mut pts = corners.clone();
            pts.push(corners[0]);
            painter.add(egui::Shape::line(pts, Stroke::new(1.0, ACCENT)));
            for c in &corners {
                painter.rect_filled(Rect::from_center_size(*c, Vec2::splat(7.0)), 0.0, ACCENT);
            }
        }
        painter.circle_stroke(anchor_s, 5.0, Stroke::new(1.5, ACCENT));
        painter.line_segment(
            [anchor_s - Vec2::X * 8.0, anchor_s + Vec2::X * 8.0],
            Stroke::new(1.0, ACCENT),
        );
        painter.line_segment(
            [anchor_s - Vec2::Y * 8.0, anchor_s + Vec2::Y * 8.0],
            Stroke::new(1.0, ACCENT),
        );
        handles.push((i, corners, anchor_s));

        // Plume : sommets des tracés.
        if s.tool == Tool::Pen {
            for (_, _, gm, path) in editable_paths(layer, local, tempo.as_ref()) {
                let mm = *m * gm;
                let pts: Vec<Pos2> = path
                    .vertices
                    .iter()
                    .map(|v| view.to_screen(apply(&mm, v.point)))
                    .collect();
                if pts.len() > 1 {
                    let mut line = pts.clone();
                    if path.closed {
                        line.push(pts[0]);
                    }
                    painter.add(egui::Shape::line(
                        line,
                        Stroke::new(1.0, Color32::from_rgb(90, 180, 255)),
                    ));
                }
                for p in pts {
                    painter.rect_filled(
                        Rect::from_center_size(p, Vec2::splat(8.0)),
                        1.0,
                        Color32::WHITE,
                    );
                    painter.rect_stroke(
                        Rect::from_center_size(p, Vec2::splat(8.0)),
                        1.0,
                        Stroke::new(1.0, Color32::from_rgb(90, 180, 255)),
                        StrokeKind::Middle,
                    );
                }
            }
        }
    }

    // Roto Brush : coups de l'image affichée, coup en cours, réglages.
    if let Some(i) = s.selected_layer()
        && let (Some(layer), Some(m)) = (comp.layers.get(i), world.get(i))
        && matches!(layer.kind, LayerKind::Footage(_))
        && (s.tool == Tool::Roto || !layer.roto.is_empty())
    {
        let local = layer.local_time(t, tempo.as_ref());
        let media_t = kinetik_anim::content_time(layer, local, tempo.as_ref());
        let px = (apply(m, DVec2::X) - apply(m, DVec2::ZERO)).length() as f32 * view.zoom;
        let draw = |pts: &[DVec2], fg: bool, radius: f64| {
            let color = if fg {
                Color32::from_rgba_unmultiplied(70, 220, 110, 150)
            } else {
                Color32::from_rgba_unmultiplied(240, 70, 80, 150)
            };
            let line: Vec<Pos2> = pts.iter().map(|&q| view.to_screen(apply(m, q))).collect();
            let width = (radius as f32 * 2.0 * px).max(2.0);
            if line.len() == 1 {
                painter.circle_filled(line[0], width / 2.0, color);
            } else {
                painter.add(egui::Shape::line(line, Stroke::new(width, color)));
            }
        };
        for st in layer
            .roto
            .iter()
            .filter(|st| (st.t - media_t).abs() < 1.0 / 48.0)
        {
            let pts: Vec<DVec2> = st.points.iter().map(|&(x, y)| DVec2::new(x, y)).collect();
            draw(&pts, st.foreground, st.radius);
        }
        if let Some(Drag::Roto {
            foreground, points, ..
        }) = &s.viewer.drag
        {
            draw(points, *foreground, s.viewer.roto_radius);
        }
        if s.tool == Tool::Roto {
            roto_bar(ui, s, rect, layer.roto.len(), i);
        }
    } else if s.tool == Tool::Roto {
        painter.text(
            rect.left_top() + Vec2::new(10.0, 10.0),
            egui::Align2::LEFT_TOP,
            "Roto Brush : sélectionnez un calque vidéo",
            egui::FontId::proportional(13.0),
            Color32::from_gray(220),
        );
    }

    // Zoom (molette, pincement), pan (main, bouton du milieu, Espace maintenu… ici H).
    if resp.hovered() {
        let (scroll, zoom_delta, pointer) = ui.input(|i| {
            (
                i.smooth_scroll_delta.y,
                i.zoom_delta(),
                i.pointer.hover_pos(),
            )
        });
        let factor = zoom_delta * (scroll / 400.0).exp();
        if (factor - 1.0).abs() > 1e-4
            && let Some(p) = pointer
        {
            let new_zoom = (zoom * factor).clamp(0.02, 32.0);
            // Le point sous le curseur reste fixe.
            let before = view.to_comp(p);
            s.viewer.zoom = Some(new_zoom);
            let origin_new = p - Vec2::new(before.x as f32, before.y as f32) * new_zoom;
            let origin_center = rect.center() - size * new_zoom / 2.0;
            s.viewer.pan = origin_new - origin_center;
        }
    }

    // Clip déposé depuis la bibliothèque sur le viewer : ajouté au temps courant.
    if resp.hovered()
        && ui.input(|i| i.pointer.any_released())
        && let Some(clip) = egui::DragAndDrop::take_payload::<super::library::DraggedClip>(ui.ctx())
    {
        let t = s.time;
        super::library::place(s, &clip.0, t);
    }
    // Clic droit : menu du calque sous le curseur, sinon de la composition.
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        match hit_layer(&comp, &world, &bounds, t, view.to_comp(p)) {
            Some(i) if !s.doc.selection.layers.contains(&i) => s.doc.selection.only_layer(i),
            Some(_) => {}
            None => s.doc.selection.clear(),
        }
    }
    resp.context_menu(|ui| match s.selected_layer() {
        Some(i) => super::context::layer_menu(ui, s, i),
        None => super::context::comp_menu(ui, s),
    });

    let pointer = resp.interact_pointer_pos();
    let middle = ui.input(|i| i.pointer.middle_down());
    if resp.drag_started() {
        let Some(p) = pointer else { return };
        let cp = view.to_comp(p);
        s.roto_alt = ui.input(|i| i.modifiers.alt);
        s.viewer.drag = if middle || s.tool == Tool::Hand {
            Some(Drag::Pan)
        } else {
            start_drag(s, &comp, &world, &bounds, &handles, view, p, cp)
        };
    }
    if resp.dragged() {
        let delta = resp.drag_delta();
        let p = pointer.unwrap_or_default();
        let cp = view.to_comp(p);
        update_drag(s, &comp, &world, view, delta, p, cp, t);
    }
    if resp.drag_stopped() {
        if let Some(Drag::Roto {
            layer,
            foreground,
            points,
        }) = s.viewer.drag.clone()
        {
            add_roto_stroke(s, layer, foreground, &points, t);
        }
        if let Some(Drag::NewShape { from, ellipse }) = s.viewer.drag.take()
            && let Some(p) = pointer
        {
            let to = view.to_comp(p);
            let (a, b) = (from.min(to), from.max(to));
            let size = (b - a).max(DVec2::splat(4.0));
            s.add_layer(
                if ellipse {
                    "Nouvelle ellipse"
                } else {
                    "Nouveau rectangle"
                },
                |c, _| {
                    let mut l = edit::shape_layer(c, ellipse);
                    if let LayerKind::Shape(sh) = &mut l.kind
                        && let Some(g) = sh.groups.first_mut()
                        && let Some(
                            ShapeItem::Rect { size: sz, .. } | ShapeItem::Ellipse { size: sz, .. },
                        ) = g.items.first_mut()
                    {
                        *sz = Property::Static(size);
                    }
                    l.transform.position = Property::Static((a + b) / 2.0);
                    l
                },
            );
        }
        s.viewer.drag = None;
        s.doc.end_gesture();
    }
    if resp.clicked()
        && let Some(p) = pointer
    {
        let shift = ui.input(|i| i.modifiers.shift);
        click(s, &comp, &world, &bounds, view.to_comp(p), shift);
    }
    if s.preview.is_some() {
        ui.ctx().request_repaint();
    }
}

/// Barre d'outils d'AE (en haut de la fenêtre) : sélection, main, rotation, ancrage, formes,
/// plume, texte.
pub fn tools_bar(ui: &mut egui::Ui, s: &mut State) {
    for (tool, label, tip) in [
        (Tool::Select, "⬉", "Outil Sélection (V)"),
        (Tool::Hand, "✋", "Outil Main (H)"),
        (Tool::Rotate, "⟲", "Outil Rotation (W)"),
        (
            Tool::Anchor,
            "⌖",
            "Outil Déplacer l'arrière-plan / point d'ancrage (Y)",
        ),
        (Tool::Rect, "◻", "Outil Rectangle (Q)"),
        (Tool::Ellipse, "○", "Outil Ellipse (Q)"),
        (Tool::Pen, "✒", "Outil Plume (G)"),
        (Tool::Roto, "🎨", "Outil Roto Brush (Alt+W)"),
        (Tool::Text, "T", "Outil Texte horizontal (Ctrl+T)"),
    ] {
        let b = egui::Button::selectable(s.tool == tool, egui::RichText::new(label).size(15.0))
            .min_size(Vec2::new(28.0, 24.0));
        if ui.add(b).on_hover_text(tip).clicked() {
            s.tool = tool;
        }
    }
}

/// Enregistre un coup de Roto Brush sur l'image du média affichée au temps de comp `t`.
fn add_roto_stroke(s: &mut State, i: usize, foreground: bool, points: &[DVec2], t: f64) {
    let radius = s.viewer.roto_radius;
    s.doc.edit("Coup de Roto Brush", |c| {
        let tempo = c.tempo;
        if let Some(l) = c.layers.get_mut(i) {
            let local = l.local_time(t, tempo.as_ref());
            let media_t = kinetik_anim::content_time(l, local, tempo.as_ref());
            l.roto.push(kinetik_core::RotoStroke {
                t: (media_t * 1e6).round() / 1e6,
                foreground,
                radius,
                points: points.iter().map(|p| (p.x, p.y)).collect(),
            });
        }
    });
}

/// Réglages du Roto Brush, en haut à gauche du viewer.
fn roto_bar(ui: &mut egui::Ui, s: &mut State, rect: Rect, strokes: usize, i: usize) {
    egui::Area::new(egui::Id::unique("roto-bar"))
        .fixed_pos(rect.left_top() + Vec2::new(8.0, 8.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Pinceau");
                    ui.add(
                        egui::Slider::new(&mut s.viewer.roto_radius, 2.0..=150.0)
                            .suffix(" px")
                            .logarithmic(true),
                    );
                    ui.label(
                        egui::RichText::new("vert : sujet · Alt : arrière-plan")
                            .small()
                            .weak(),
                    );
                });
                ui.horizontal(|ui| {
                    let busy = s.segment.is_some();
                    if ui
                        .add_enabled(
                            strokes > 0 && !busy,
                            egui::Button::new("Propager et détourer"),
                        )
                        .on_hover_text(
                            "Suit le sujet sur la suite du clip et ajoute une copie détourée",
                        )
                        .clicked()
                    {
                        super::segment::start_roto(s, i);
                    }
                    if ui
                        .add_enabled(strokes > 0, egui::Button::new("Effacer les coups"))
                        .clicked()
                    {
                        s.doc.edit("Effacer les coups de Roto Brush", |c| {
                            if let Some(l) = c.layers.get_mut(i) {
                                l.roto.clear();
                            }
                        });
                    }
                    ui.label(egui::RichText::new(format!("{strokes} coup(s)")).small());
                });
            });
        });
}

/// Libellés de zoom du viewer (AE).
const ZOOMS: [f32; 8] = [0.125, 0.25, 0.333, 0.5, 1.0, 2.0, 4.0, 8.0];

/// Barre du bas du panneau Composition (AE) : grossissement, résolution, grilles, temps.
fn footer(ui: &mut egui::Ui, s: &mut State) {
    use kinetik_render::Resolution;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let zoom_label = s.viewer.zoom.map_or_else(
            || {
                format!(
                    "Ajusté ({:.0} %)",
                    s.view_zoom / ui.ctx().pixels_per_point() * 100.0
                )
            },
            |z| format!("{:.1} %", z * 100.0).replace(".0 %", " %"),
        );
        egui::ComboBox::from_id_salt("zoom")
            .selected_text(zoom_label)
            .width(96.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(s.viewer.zoom.is_none(), "Ajuster (Maj+/)")
                    .clicked()
                {
                    s.viewer.fit();
                }
                for z in ZOOMS {
                    let text = format!("{:.1} %", z * 100.0).replace(".0 %", " %");
                    if ui
                        .selectable_label(s.viewer.zoom == Some(z), text)
                        .clicked()
                    {
                        s.viewer.zoom = Some(z);
                        s.viewer.pan = Vec2::ZERO;
                    }
                }
            })
            .response
            .on_hover_text("Grossissement (molette pour zoomer)");
        let effective = s.effective_resolution();
        let res_label = match s.resolution {
            None => format!("Auto ({})", effective.label()),
            Some(r) => r.label().to_owned(),
        };
        egui::ComboBox::from_id_salt("resolution")
            .selected_text(res_label)
            .width(104.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(s.resolution.is_none(), "Auto")
                    .on_hover_text("Suit le grossissement : à 50 %, rendu en Demie")
                    .clicked()
                {
                    s.resolution = None;
                }
                for r in Resolution::ALL {
                    let text = match r {
                        Resolution::Full => "Intégrale",
                        Resolution::Half => "Demie (1/2)",
                        Resolution::Third => "Tiers (1/3)",
                        Resolution::Quarter => "Quart (1/4)",
                    };
                    if ui.selectable_label(s.resolution == Some(r), text).clicked() {
                        s.resolution = Some(r);
                    }
                }
            })
            .response
            .on_hover_text(
                "Résolution de l'aperçu : moins de pixels à calculer, lecture plus fluide \
                 (l'export reste en pleine résolution)",
            );
        if let Some(c) = s.doc.comp() {
            let (w, h) = kinetik_render::scaled_size(c.size, effective.scale());
            ui.weak(format!("{w}×{h}"));
        }
        ui.separator();
        ui.toggle_value(&mut s.viewer.transparency_grid, "🏁")
            .on_hover_text("Grille de transparence");
        ui.toggle_value(&mut s.safe_zones, "⛶ Zones")
            .on_hover_text("Zones de sécurité (')");
        ui.separator();
        let fps = s.fps();
        ui.label(
            egui::RichText::new(crate::ruler::timecode(s.time, fps))
                .monospace()
                .color(super::theme::PLAYHEAD),
        );
        if let Some(r) = s.renderer.as_ref()
            && !r.missing_glyphs().is_empty()
        {
            let missing: String = r.missing_glyphs().iter().collect();
            ui.colored_label(Color32::LIGHT_RED, format!("Glyphes manquants : {missing}"));
        }
        if let Some(e) = s
            .renderer
            .as_ref()
            .and_then(|r| r.expression_errors().last())
        {
            ui.colored_label(Color32::LIGHT_RED, format!("Expression : {e}"))
                .on_hover_text("La valeur des keyframes est utilisée à la place.");
        }
        if let Some(e) = s.renderer.as_ref().and_then(|r| r.footage_errors().pop()) {
            ui.colored_label(Color32::LIGHT_RED, e);
        }
    });
}

/// Calque sous le point `cp` (le plus haut dans la pile).
pub(super) fn hit_layer(
    comp: &Composition,
    world: &[DMat4],
    bounds: &[Option<kinetik_render::kurbo::Rect>],
    t: f64,
    cp: DVec2,
) -> Option<usize> {
    let tempo = comp.tempo;
    (0..comp.layers.len()).find(|&i| {
        let l = &comp.layers[i];
        if !l.switches.visible
            || l.switches.locked
            || !l.is_active(t, tempo.as_ref(), comp.duration)
        {
            return false;
        }
        let (Some(Some(b)), Some(m)) = (bounds.get(i), world.get(i)) else {
            return false;
        };
        let p = apply(&m.inverse(), cp);
        p.x >= b.x0 && p.x <= b.x1 && p.y >= b.y0 && p.y <= b.y1
    })
}

#[allow(clippy::too_many_arguments, reason = "état de glisser du viewer")]
fn start_drag(
    s: &mut State,
    comp: &Composition,
    world: &[DMat4],
    bounds: &[Option<kinetik_render::kurbo::Rect>],
    handles: &[(usize, Vec<Pos2>, Pos2)],
    view: View,
    p: Pos2,
    cp: DVec2,
) -> Option<Drag> {
    let t = s.frame_time(s.time);
    match s.tool {
        Tool::Hand => Some(Drag::Pan),
        Tool::Rect | Tool::Ellipse => Some(Drag::NewShape {
            from: cp,
            ellipse: s.tool == Tool::Ellipse,
        }),
        Tool::Text => None,
        Tool::Roto => {
            let i = s.selected_layer()?;
            let layer = comp.layers.get(i)?;
            if !matches!(layer.kind, LayerKind::Footage(_)) {
                return None;
            }
            let m = world.get(i)?;
            Some(Drag::Roto {
                layer: i,
                // Alt : arrière-plan (comme AE).
                foreground: !s.roto_alt,
                points: vec![apply(&m.inverse(), cp)],
            })
        }
        Tool::Pen => {
            // Sommet sous le curseur ?
            for &i in &s.doc.selection.layers {
                let (Some(layer), Some(m)) = (comp.layers.get(i), world.get(i)) else {
                    continue;
                };
                let local = layer.local_time(t, comp.tempo.as_ref());
                for (g, item, gm, path) in editable_paths(layer, local, comp.tempo.as_ref()) {
                    let mm = *m * gm;
                    for (vi, v) in path.vertices.iter().enumerate() {
                        if view.to_screen(apply(&mm, v.point)).distance(p) < 8.0 {
                            return Some(Drag::Vertex {
                                layer: i,
                                group: g,
                                item,
                                vertex: vi,
                            });
                        }
                    }
                }
            }
            None
        }
        Tool::Select | Tool::Rotate | Tool::Anchor => {
            // Poignée d'angle : échelle.
            if s.tool == Tool::Select {
                for (i, corners, anchor) in handles {
                    if corners.iter().any(|c| c.distance(p) < 8.0) {
                        let start = transform_value(comp, *i, TransformField::Scale, t);
                        return Some(Drag::Scale {
                            layer: *i,
                            anchor: *anchor,
                            start_dist: anchor.distance(p).max(1.0),
                            start,
                        });
                    }
                }
            }
            let hit = hit_layer(comp, world, bounds, t, cp)
                .filter(|i| s.doc.selection.layers.contains(i))
                .or_else(|| hit_layer(comp, world, bounds, t, cp));
            let i = hit.or_else(|| s.selected_layer())?;
            if !s.doc.selection.layers.contains(&i) {
                s.doc.selection.only_layer(i);
            }
            match s.tool {
                Tool::Rotate => {
                    let anchor = handles.iter().find(|h| h.0 == i).map_or(p, |h| h.2);
                    Some(Drag::Rotate {
                        layer: i,
                        anchor,
                        last_angle: (p - anchor).angle(),
                    })
                }
                Tool::Anchor => Some(Drag::Anchor { layer: i, last: cp }),
                _ => Some(Drag::Move { layer: i, last: cp }),
            }
        }
    }
}

#[allow(clippy::too_many_arguments, reason = "état de glisser du viewer")]
fn update_drag(
    s: &mut State,
    comp: &Composition,
    world: &[DMat4],
    _view: View,
    delta: Vec2,
    p: Pos2,
    cp: DVec2,
    t: f64,
) {
    let Some(drag) = s.viewer.drag.clone() else {
        return;
    };
    match drag {
        Drag::Pan => s.viewer.pan += delta,
        Drag::NewShape { .. } => {}
        Drag::Roto {
            layer,
            foreground,
            mut points,
        } => {
            let Some(m) = world.get(layer) else { return };
            let q = apply(&m.inverse(), cp);
            if points.last().is_none_or(|l| l.distance(q) > 2.0) {
                points.push(q);
            }
            s.viewer.drag = Some(Drag::Roto {
                layer,
                foreground,
                points,
            });
        }
        Drag::Move { layer, last } => {
            let d = cp - last;
            let Some(l) = comp.layers.get(layer) else {
                return;
            };
            let dp = to_parent(comp, world, l, d);
            // Tous les calques sélectionnés bougent ensemble.
            let sel: Vec<usize> = s.doc.selection.layers.iter().copied().collect();
            s.doc.gesture("Déplacer", |c| {
                for i in sel {
                    let v = transform_value(c, i, TransformField::Position, t);
                    if v.len() == 2 {
                        set_transform(
                            c,
                            i,
                            TransformField::Position,
                            t,
                            &[v[0] + dp.x, v[1] + dp.y],
                        );
                    }
                }
            });
            s.viewer.drag = Some(Drag::Move { layer, last: cp });
        }
        Drag::Scale {
            layer,
            anchor,
            start_dist,
            start,
        } => {
            let k = f64::from(anchor.distance(p) / start_dist);
            if start.len() == 2 {
                s.doc.gesture("Échelle", |c| {
                    set_transform(
                        c,
                        layer,
                        TransformField::Scale,
                        t,
                        &[start[0] * k, start[1] * k],
                    );
                });
            }
        }
        Drag::Rotate {
            layer,
            anchor,
            last_angle,
        } => {
            let a = (p - anchor).angle();
            let mut d = a - last_angle;
            if d > std::f32::consts::PI {
                d -= std::f32::consts::TAU;
            } else if d < -std::f32::consts::PI {
                d += std::f32::consts::TAU;
            }
            s.doc.gesture("Rotation", |c| {
                let v = transform_value(c, layer, TransformField::Rotation, t);
                if let Some(r) = v.first() {
                    set_transform(
                        c,
                        layer,
                        TransformField::Rotation,
                        t,
                        &[r + f64::from(d).to_degrees()],
                    );
                }
            });
            s.viewer.drag = Some(Drag::Rotate {
                layer,
                anchor,
                last_angle: a,
            });
        }
        Drag::Anchor { layer, last } => {
            // Pan-behind (AE) : le point d'ancrage bouge, le calque reste en place.
            let (Some(l), Some(m)) = (comp.layers.get(layer), world.get(layer)) else {
                return;
            };
            let d = cp - last;
            let dl = m.inverse().transform_vector3(DVec3::new(d.x, d.y, 0.0));
            let dp = to_parent(comp, world, l, d);
            s.doc.gesture("Point d'ancrage", |c| {
                let a = transform_value(c, layer, TransformField::Anchor, t);
                let pos = transform_value(c, layer, TransformField::Position, t);
                if a.len() == 2 && pos.len() == 2 {
                    set_transform(
                        c,
                        layer,
                        TransformField::Anchor,
                        t,
                        &[a[0] + dl.x, a[1] + dl.y],
                    );
                    set_transform(
                        c,
                        layer,
                        TransformField::Position,
                        t,
                        &[pos[0] + dp.x, pos[1] + dp.y],
                    );
                }
            });
            s.viewer.drag = Some(Drag::Anchor { layer, last: cp });
        }
        Drag::Vertex {
            layer,
            group,
            item,
            vertex,
        } => {
            let (Some(l), Some(m)) = (comp.layers.get(layer), world.get(layer)) else {
                return;
            };
            let local = l.local_time(t, comp.tempo.as_ref());
            let LayerKind::Shape(sh) = &l.kind else {
                return;
            };
            let Some(g) = sh.groups.get(group) else {
                return;
            };
            let mm = *m * group_matrix(g, local, comp.tempo.as_ref());
            let target = apply(&mm.inverse(), cp);
            s.doc.gesture("Déplacer un sommet", |c| {
                if let Some(LayerKind::Shape(sh)) = c.layers.get_mut(layer).map(|l| &mut l.kind)
                    && let Some(ShapeItem::Path {
                        path: Property::Static(path),
                    }) = sh.groups.get_mut(group).and_then(|g| g.items.get_mut(item))
                    && let Some(v) = path.vertices.get_mut(vertex)
                {
                    v.point = target;
                }
            });
        }
    }
}

fn click(
    s: &mut State,
    comp: &Composition,
    world: &[DMat4],
    bounds: &[Option<kinetik_render::kurbo::Rect>],
    cp: DVec2,
    shift: bool,
) {
    let t = s.frame_time(s.time);
    match s.tool {
        Tool::Text => {
            s.add_layer("Nouveau texte", |c, _| {
                let mut l = edit::text_layer(c, "TEXTE");
                l.transform.position = Property::Static(cp);
                l
            });
            s.focus_text = true;
        }
        Tool::Pen => pen_click(s, comp, world, cp, t),
        Tool::Select | Tool::Rotate | Tool::Anchor => match hit_layer(comp, world, bounds, t, cp) {
            Some(i) if shift => {
                if !s.doc.selection.layers.remove(&i) {
                    s.doc.selection.layers.insert(i);
                }
            }
            Some(i) => s.doc.selection.only_layer(i),
            None if !shift => s.doc.selection.clear(),
            None => {}
        },
        _ => {}
    }
}

/// Plume : ajoute un sommet au tracé du calque de forme sélectionné, ou crée un calque.
fn pen_click(s: &mut State, comp: &Composition, world: &[DMat4], cp: DVec2, t: f64) {
    let target = s.selected_layer().and_then(|i| {
        let l = comp.layers.get(i)?;
        let local = l.local_time(t, comp.tempo.as_ref());
        let (g, item, gm, _) = editable_paths(l, local, comp.tempo.as_ref())
            .into_iter()
            .next()?;
        Some((i, g, item, *world.get(i)? * gm))
    });
    match target {
        Some((i, g, item, m)) => {
            let p = apply(&m.inverse(), cp);
            s.doc.edit("Ajouter un sommet", |c| {
                if let Some(LayerKind::Shape(sh)) = c.layers.get_mut(i).map(|l| &mut l.kind)
                    && let Some(ShapeItem::Path {
                        path: Property::Static(path),
                    }) = sh.groups.get_mut(g).and_then(|g| g.items.get_mut(item))
                {
                    path.vertices.push(Vertex::corner(p));
                }
            });
        }
        None => {
            s.add_layer("Nouveau tracé", |_, _| {
                let mut stroke = ShapeItem::stroke(Color::from_srgb8(0xFF, 0x73, 0x00, 255), 24.0);
                if let ShapeItem::Stroke { cap, join, .. } = &mut stroke {
                    *cap = kinetik_core::LineCap::Round;
                    *join = kinetik_core::LineJoin::Round;
                }
                Layer::new(
                    "Tracé",
                    LayerKind::Shape(ShapeLayer {
                        groups: vec![ShapeGroup::new(vec![
                            ShapeItem::Path {
                                path: Property::Static(Path::new(vec![Vertex::corner(cp)], false)),
                            },
                            stroke,
                        ])],
                    }),
                )
            });
        }
    }
}
