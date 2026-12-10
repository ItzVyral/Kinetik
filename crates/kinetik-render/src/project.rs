//! Calques 3D (`docs/after-effects/05-3d-camera.md`) : projection perspective du **contenu
//! vectoriel** du calque, sans passer par une texture (netteté à toute échelle, même sur un sol
//! vu en rasant).
//!
//! Le calque se dessine dans son plan (z = 0 de son repère) sur un [`Projected`] : chaque tracé
//! est aplati à une tolérance d'écran, découpé dans le repère caméra par le plan proche et par
//! les bords du cadre élargi (algorithme de Sutherland–Hodgman), puis projeté
//! (`centre + zoom · (x, y) / z`). Les traits deviennent des contours remplis avant projection
//! (largeur raccourcie par la perspective). Une perspective transforme les droites en droites,
//! pas les dégradés : un pinceau non uni suit l'approximation affine locale de la projection,
//! sur des tuiles assez petites pour que l'écart reste sous le demi-pixel.
//!
//! Ordre des calques 3D : tests de plans de Newell (un calque entièrement derrière le plan d'un
//! autre, vu de la caméra, passe avant), puis profondeur du centre ; les calques coplanaires
//! gardent l'ordre de la pile.

use crate::canvas::Canvas;
use crate::scene::{Offscreen, PaintJob};
use glam::{DMat3, DMat4, DVec2, DVec3};
use kinetik_anim::CameraView;
use vello::kurbo::{self, Affine, BezPath, PathEl, Point, Rect, Shape, Stroke};
use vello::peniko::{BlendMode, Brush, BrushRef, Compose, Fill, ImageBrush, ImageData, Mix};

/// Plan proche (repère caméra, px) : rien n'est dessiné plus près.
const NEAR: f64 = 1.0;
/// Tolérance d'aplatissement à l'écran (px).
const SCREEN_TOLERANCE: f64 = 0.05;
/// Écart maximal toléré entre la projection et son approximation affine pour un pinceau (px).
const BRUSH_TOLERANCE: f64 = 0.5;
/// Subdivisions maximales (par axe, en puissances de 2) pour un pinceau.
const MAX_BRUSH_DEPTH: u32 = 5;

/// Projection d'un plan : repère du plan → repère caméra → écran (repère de la comp 3D).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Projection {
    /// Plan (z = 0) → repère caméra.
    pub to_camera: DMat4,
    pub zoom: f64,
    pub center: DVec2,
    /// Rectangle de la comp 3D.
    pub bounds: Rect,
    /// Zone de la comp au-delà de laquelle tout est découpé (évite les coordonnées immenses
    /// près de l'horizon) : la comp élargie de sa taille de chaque côté.
    pub frame: Rect,
}

impl Projection {
    pub fn new(cam: &CameraView, layer_world: DMat4, bounds: Rect) -> Self {
        Self {
            to_camera: cam.view * layer_world,
            zoom: cam.zoom,
            center: cam.center,
            bounds,
            frame: bounds.inflate(bounds.width(), bounds.height()),
        }
    }

    /// Homographie plan → comp (coordonnées homogènes).
    fn homography(&self) -> DMat3 {
        let m = self.to_camera;
        let k = DMat3::from_cols(
            DVec3::new(self.zoom, 0.0, 0.0),
            DVec3::new(0.0, self.zoom, 0.0),
            DVec3::new(self.center.x, self.center.y, 1.0),
        );
        k * DMat3::from_cols(
            m.x_axis.truncate(),
            m.y_axis.truncate(),
            m.w_axis.truncate(),
        )
    }

    pub fn camera_point(&self, p: Point) -> DVec3 {
        self.to_camera.transform_point3(DVec3::new(p.x, p.y, 0.0))
    }

    fn screen(&self, q: DVec3) -> Point {
        let s = self.center + q.truncate() * (self.zoom / q.z);
        Point::new(s.x, s.y)
    }

    /// Plans de découpe `n · q ≥ d` du repère caméra.
    fn planes(&self) -> [(DVec3, f64); 5] {
        let (c, z, f) = (self.center, self.zoom, self.frame);
        [
            (DVec3::Z, NEAR),
            (DVec3::new(z, 0.0, c.x - f.x0), 0.0),
            (DVec3::new(-z, 0.0, f.x1 - c.x), 0.0),
            (DVec3::new(0.0, z, c.y - f.y0), 0.0),
            (DVec3::new(0.0, -z, f.y1 - c.y), 0.0),
        ]
    }

    /// Polygone du plan découpé et projeté (vide s'il est entièrement hors champ).
    fn project_polygon(&self, pts: &[Point]) -> Vec<Point> {
        let mut poly: Vec<DVec3> = pts.iter().map(|p| self.camera_point(*p)).collect();
        for (n, d) in self.planes() {
            poly = clip(&poly, n, d);
            if poly.is_empty() {
                return Vec::new();
            }
        }
        poly.iter().map(|q| self.screen(*q)).collect()
    }

    /// Grossissement maximal (px d'écran par unité du plan) sur une boîte du plan.
    fn max_scale(&self, b: Rect) -> f64 {
        let k = self
            .to_camera
            .x_axis
            .truncate()
            .length()
            .max(self.to_camera.y_axis.truncate().length());
        corners(b)
            .iter()
            .map(|p| self.zoom * k / self.camera_point(*p).z.max(NEAR))
            .fold(0.0, f64::max)
    }

    /// Chemin du plan projeté (sous-chemins fermés, comme pour un remplissage).
    pub fn project_path(&self, path: &BezPath) -> BezPath {
        let b = path.bounding_box();
        let tol = (SCREEN_TOLERANCE / self.max_scale(b).max(1e-9)).max(1e-6);
        let mut out = BezPath::new();
        let mut sub: Vec<Point> = Vec::new();
        let flush = |sub: &mut Vec<Point>, out: &mut BezPath| {
            if sub.len() >= 3 {
                let poly = self.project_polygon(sub);
                if poly.len() >= 3 {
                    out.move_to(poly[0]);
                    for p in &poly[1..] {
                        out.line_to(*p);
                    }
                    out.close_path();
                }
            }
            sub.clear();
        };
        kurbo::flatten(path.iter(), tol, |el| match el {
            PathEl::MoveTo(p) => {
                flush(&mut sub, &mut out);
                sub.push(p);
            }
            PathEl::LineTo(p) => sub.push(p),
            PathEl::ClosePath => flush(&mut sub, &mut out),
            _ => {}
        });
        flush(&mut sub, &mut out);
        out
    }

    /// Approximation affine (plan → écran) autour de `c`, si `c` est devant la caméra.
    fn local_affine(&self, c: Point) -> Option<Affine> {
        let q = self.camera_point(c);
        if q.z < NEAR {
            return None;
        }
        let s0 = self.screen(q);
        let d = |dq: DVec3| {
            DVec2::new(dq.x * q.z - q.x * dq.z, dq.y * q.z - q.y * dq.z) * (self.zoom / (q.z * q.z))
        };
        let du = d(self.to_camera.x_axis.truncate());
        let dv = d(self.to_camera.y_axis.truncate());
        let (a, b, cc, dd) = (du.x, du.y, dv.x, dv.y);
        Some(Affine::new([
            a,
            b,
            cc,
            dd,
            s0.x - (a * c.x + cc * c.y),
            s0.y - (b * c.x + dd * c.y),
        ]))
    }

    /// Écart maximal (px) entre la projection et l'affine locale aux coins visibles de `b`.
    fn affine_error(&self, a: Affine, b: Rect) -> f64 {
        corners(b)
            .iter()
            .filter_map(|p| {
                let q = self.camera_point(*p);
                (q.z >= NEAR).then(|| (self.screen(q) - a * *p).hypot())
            })
            .fold(0.0, f64::max)
    }

    /// Boîte à l'écran (repère de la comp) d'un rectangle du plan, découpé au cadre.
    pub fn rect_bbox(&self, r: Rect) -> Option<Rect> {
        let poly = self.project_polygon(&corners(r));
        let first = poly.first()?;
        Some(
            poly.iter()
                .fold(Rect::from_points(*first, *first), |acc, p| acc.union_pt(*p)),
        )
    }

    /// Grossissement au centre d'un rectangle du plan (flou des calques 3D).
    pub fn scale_at(&self, r: Rect) -> f64 {
        self.local_affine(r.center()).map_or(1.0, |a| {
            let c = a.as_coeffs();
            (c[0] * c[3] - c[1] * c[2]).abs().sqrt()
        })
    }
}

fn corners(b: Rect) -> [Point; 4] {
    [
        Point::new(b.x0, b.y0),
        Point::new(b.x1, b.y0),
        Point::new(b.x1, b.y1),
        Point::new(b.x0, b.y1),
    ]
}

/// Sutherland–Hodgman : partie du polygone où `n · q ≥ d`.
fn clip(poly: &[DVec3], n: DVec3, d: f64) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    let Some(&last) = poly.last() else {
        return out;
    };
    let mut prev = last;
    let mut prev_in = n.dot(prev) >= d;
    for &cur in poly {
        let cur_in = n.dot(cur) >= d;
        if cur_in != prev_in {
            let (a, b) = (n.dot(prev) - d, n.dot(cur) - d);
            out.push(prev + (cur - prev) * (a / (a - b)));
        }
        if cur_in {
            out.push(cur);
        }
        prev = cur;
        prev_in = cur_in;
    }
    out
}

/// Surface de dessin d'un calque 3D : reçoit le dessin dans le plan du calque, le projette et
/// le transmet à `inner` (repère de la comp 3D → `inner` par `base`).
pub(crate) struct Projected<'a> {
    pub inner: &'a mut dyn Canvas,
    pub proj: Projection,
    pub base: Affine,
    /// Remplissages en perspective à calculer sur le GPU avant la scène.
    pub jobs: &'a mut Vec<Offscreen>,
}

/// Plus grande zone (px²) peinte par pixel ; au-delà, le pinceau est approché par tuiles.
const MAX_PAINT_AREA: f64 = 4096.0 * 4096.0;

fn affine3(a: Affine) -> DMat3 {
    let c = a.as_coeffs();
    DMat3::from_cols(
        DVec3::new(c[0], c[1], 0.0),
        DVec3::new(c[2], c[3], 0.0),
        DVec3::new(c[4], c[5], 1.0),
    )
}

/// Dégradé exprimable par `paint.wgsl` (linéaire, radial simple ; sRGB, alpha prémultiplié).
/// (Matrice à remplir par l'appelant.)
fn gradient_job(brush: &Brush) -> Option<PaintJob> {
    use vello::peniko::color::{ColorSpaceTag, Srgb};
    use vello::peniko::{Extend, GradientKind, InterpolationAlphaSpace};
    let Brush::Gradient(g) = brush else {
        return None;
    };
    if g.interpolation_cs != ColorSpaceTag::Srgb
        || g.interpolation_alpha_space != InterpolationAlphaSpace::Premultiplied
    {
        return None;
    }
    let (kind, a) = match &g.kind {
        GradientKind::Linear(l) => (
            0,
            [
                l.start.x as f32,
                l.start.y as f32,
                l.end.x as f32,
                l.end.y as f32,
            ],
        ),
        GradientKind::Radial(r) if r.start_radius == 0.0 && r.start_center == r.end_center => (
            1,
            [
                r.end_center.x as f32,
                r.end_center.y as f32,
                r.end_radius,
                0.0,
            ],
        ),
        _ => return None,
    };
    let extend = match g.extend {
        Extend::Pad => 0,
        Extend::Repeat => 1,
        Extend::Reflect => 2,
    };
    let stops = g
        .stops
        .iter()
        .map(|s| {
            let [r, gg, b, al] = s.color.to_alpha_color::<Srgb>().components;
            (s.offset, [r * al, gg * al, b * al, al])
        })
        .collect();
    Some(PaintJob {
        matrix: [[0.0; 3]; 3],
        kind,
        extend,
        a,
        stops,
    })
}

impl Projected<'_> {
    /// Remplissage exact par pixel : couverture de `projected` rendue hors écran, dégradé évalué
    /// sur le GPU en remontant au plan. `None` si le pinceau ou la zone ne s'y prêtent pas.
    fn paint_job(
        &mut self,
        rule: Fill,
        brush: &Brush,
        brush_to_plane: Affine,
        projected: &BezPath,
    ) -> Option<()> {
        if self.inner.is_projective() {
            return None;
        }
        let job = gradient_job(brush)?;
        let device = (self.base * projected.clone()).bounding_box();
        let limit = self.base.transform_rect_bbox(self.proj.bounds);
        let zone = device.inflate(1.0, 1.0).intersect(limit);
        if zone.width() < 1.0 || zone.height() < 1.0 || zone.area() > MAX_PAINT_AREA {
            return (zone.width() < 1.0 || zone.height() < 1.0).then_some(());
        }
        let (x0, y0) = (zone.x0.floor(), zone.y0.floor());
        let (width, height) = ((zone.x1.ceil() - x0) as u32, (zone.y1.ceil() - y0) as u32);
        let shift = Affine::translate((-x0, -y0));
        let mut coverage = vello::Scene::new();
        coverage.fill(
            rule,
            shift * self.base,
            vello::peniko::Color::WHITE,
            None,
            projected,
        );
        // Pixel de la zone → appareil → comp → plan → pinceau.
        let to_comp = affine3(self.base.inverse()) * affine3(Affine::translate((x0, y0)));
        let m = affine3(brush_to_plane.inverse()) * self.proj.homography().inverse() * to_comp;
        let row = |i: usize| [m.x_axis[i] as f32, m.y_axis[i] as f32, m.z_axis[i] as f32];
        let image = Offscreen::placeholder(width, height);
        self.inner.draw_image(&image, Affine::translate((x0, y0)));
        self.jobs.push(Offscreen {
            scene: coverage,
            x: x0 as i32,
            y: y0 as i32,
            width,
            height,
            sigma: (0.0, 0.0),
            image,
            luma: None,
            blend: None,
            passes: Vec::new(),
            paint: Some(PaintJob {
                matrix: [row(0), row(1), row(2)],
                ..job
            }),
        });
        Some(())
    }

    /// Tuiles d'une boîte du plan, chacune avec l'affine locale qui y approche la projection à
    /// moins de [`BRUSH_TOLERANCE`] près.
    fn tiles(&self, b: Rect, depth: u32, out: &mut Vec<(Rect, Affine)>) {
        let Some(a) = self.proj.local_affine(b.center()).or_else(|| {
            corners(b)
                .into_iter()
                .find_map(|p| self.proj.local_affine(p))
        }) else {
            return;
        };
        if depth < MAX_BRUSH_DEPTH && self.proj.affine_error(a, b) > BRUSH_TOLERANCE {
            let (cx, cy) = (b.center().x, b.center().y);
            for t in [
                Rect::new(b.x0, b.y0, cx, cy),
                Rect::new(cx, b.y0, b.x1, cy),
                Rect::new(b.x0, cy, cx, b.y1),
                Rect::new(cx, cy, b.x1, b.y1),
            ] {
                if self.proj.rect_bbox(t).is_some() {
                    self.tiles(t, depth + 1, out);
                }
            }
        } else {
            out.push((b, a));
        }
    }

    /// Remplit `projected` avec un pinceau non uni (espace du pinceau → plan :
    /// `brush_to_plane`). Plusieurs tuiles : dans une couche isolée, chaque tuile déborde d'un
    /// pixel sur ses voisines ; sa zone est d'abord effacée (`DestOut`, sans effet ailleurs),
    /// puis redessinée. Dans un recouvrement, le résultat est un fondu entre deux tuiles de
    /// même couleur : ni joint d'anticrénelage, ni double opacité.
    fn fill_brush(
        &mut self,
        rule: Fill,
        brush: &Brush,
        brush_to_plane: Affine,
        projected: &BezPath,
        b: Rect,
    ) {
        let mut tiles = Vec::new();
        self.tiles(b, 0, &mut tiles);
        if let [(_, a)] = tiles.as_slice() {
            let bt = *a * brush_to_plane;
            self.inner
                .fill_path(rule, self.base, brush.into(), Some(bt), projected);
            return;
        }
        let area = projected.bounding_box().inflate(2.0, 2.0).to_path(0.0);
        self.inner
            .push_layer_path(BlendMode::default(), 1.0, self.base, &area);
        let erase = BlendMode::new(Mix::Normal, Compose::DestOut);
        let white = Brush::Solid(vello::peniko::Color::WHITE);
        for (t, a) in tiles {
            let px = 1.0 / self.proj.scale_at(t).max(1e-9);
            let clip = self.proj.project_path(&t.inflate(px, px).to_path(0.0));
            if clip.is_empty() {
                continue;
            }
            self.inner.push_layer_path(erase, 1.0, self.base, &area);
            self.inner
                .fill_path(Fill::NonZero, self.base, (&white).into(), None, &clip);
            self.inner.pop_layer();
            self.inner.push_clip_path(self.base, &clip);
            self.inner.fill_path(
                rule,
                self.base,
                brush.into(),
                Some(a * brush_to_plane),
                projected,
            );
            self.inner.pop_layer();
        }
        self.inner.pop_layer();
    }
}

impl Canvas for Projected<'_> {
    fn fill_path(
        &mut self,
        rule: Fill,
        transform: Affine,
        brush: BrushRef<'_>,
        brush_transform: Option<Affine>,
        path: &BezPath,
    ) {
        let plane = transform * path.clone();
        let projected = self.proj.project_path(&plane);
        if projected.is_empty() {
            return;
        }
        match brush {
            BrushRef::Solid(c) => {
                self.inner
                    .fill_path(rule, self.base, BrushRef::Solid(c), None, &projected)
            }
            other => {
                let brush_to_plane = transform * brush_transform.unwrap_or(Affine::IDENTITY);
                let owned = other.to_owned();
                if self
                    .paint_job(rule, &owned, brush_to_plane, &projected)
                    .is_none()
                {
                    let b = plane.bounding_box();
                    self.fill_brush(rule, &owned, brush_to_plane, &projected, b);
                }
            }
        }
    }

    fn stroke_path(
        &mut self,
        style: &Stroke,
        transform: Affine,
        brush: BrushRef<'_>,
        brush_transform: Option<Affine>,
        path: &BezPath,
    ) {
        // Contour du trait dans l'espace du chemin, puis rempli et projeté.
        let scale = self
            .proj
            .max_scale((transform * path.clone()).bounding_box());
        let c = transform.as_coeffs();
        let k = (c[0] * c[3] - c[1] * c[2]).abs().sqrt().max(1e-9);
        let tol = (SCREEN_TOLERANCE / (scale * k).max(1e-9)).max(1e-6);
        let outline = kurbo::stroke(path.iter(), style, &kurbo::StrokeOpts::default(), tol);
        self.fill_path(Fill::NonZero, transform, brush, brush_transform, &outline);
    }

    fn push_layer_path(&mut self, blend: BlendMode, alpha: f32, transform: Affine, clip: &BezPath) {
        let projected = self.proj.project_path(&(transform * clip.clone()));
        self.inner
            .push_layer_path(blend, alpha, self.base, &projected);
    }

    fn push_clip_path(&mut self, transform: Affine, clip: &BezPath) {
        let projected = self.proj.project_path(&(transform * clip.clone()));
        self.inner.push_clip_path(self.base, &projected);
    }

    fn pop_layer(&mut self) {
        self.inner.pop_layer();
    }

    fn draw_image(&mut self, image: &ImageData, transform: Affine) {
        let rect = Rect::new(0.0, 0.0, f64::from(image.width), f64::from(image.height));
        let brush = Brush::Image(ImageBrush::new(image.clone()));
        self.fill_path(
            Fill::NonZero,
            transform,
            (&brush).into(),
            None,
            &rect.to_path(0.0),
        );
    }

    fn is_projective(&self) -> bool {
        true
    }
}

/// Plan d'un calque 3D pour le tri : coins de sa boîte dans le repère caméra.
#[derive(Debug, Clone)]
pub(crate) struct Plane {
    pub corners: [DVec3; 4],
}

impl Plane {
    pub fn new(proj: &Projection, b: Rect) -> Self {
        let c = corners(b);
        Self {
            corners: [
                proj.camera_point(c[0]),
                proj.camera_point(c[1]),
                proj.camera_point(c[2]),
                proj.camera_point(c[3]),
            ],
        }
    }

    fn centroid(&self) -> DVec3 {
        self.corners.iter().copied().sum::<DVec3>() / 4.0
    }

    /// Normale et point du plan.
    fn equation(&self) -> Option<(DVec3, DVec3)> {
        let [a, b, _, d] = self.corners;
        let n = (b - a).cross(d - a);
        (n.length_squared() > 1e-18).then(|| (n.normalize(), a))
    }

    /// Côtés des coins de `other` par rapport à ce plan, la caméra (origine) comptant comme
    /// « devant » : `Some(true)` tous devant, `Some(false)` tous derrière, `None` sinon ou
    /// coplanaires.
    fn side_of(&self, other: &Plane) -> Option<bool> {
        let (n, p) = self.equation()?;
        let cam = n.dot(-p);
        if cam.abs() < 1e-9 {
            return None;
        }
        let eps = 1e-6 * (1.0 + p.length());
        let mut front = 0;
        let mut back = 0;
        for c in &other.corners {
            let s = n.dot(*c - p) * cam.signum();
            if s > eps {
                front += 1;
            } else if s < -eps {
                back += 1;
            }
        }
        match (front, back) {
            (0, 0) => None,
            (_, 0) => Some(true),
            (0, _) => Some(false),
            _ => None,
        }
    }
}

/// Faut-il dessiner `a` avant `b` ? `None` : indécis (plans qui se coupent ou coplanaires).
fn before(a: &Plane, b: &Plane) -> Option<bool> {
    match (b.side_of(a), a.side_of(b)) {
        (Some(false), _) | (_, Some(true)) => Some(true),
        (Some(true), _) | (_, Some(false)) => Some(false),
        _ => None,
    }
}

/// Ordre de dessin (indices) de calques 3D donnés de bas en haut de la pile, avec leurs boîtes
/// à l'écran (pour ne comparer que les calques qui se recouvrent).
pub(crate) fn depth_order(planes: &[Plane], screen: &[Option<Rect>]) -> Vec<usize> {
    let n = planes.len();
    let depth: Vec<f64> = planes.iter().map(|p| p.centroid().length()).collect();
    // after[i] : calques à dessiner après i.
    let mut after = vec![Vec::new(); n];
    let mut indegree = vec![0usize; n];
    for i in 0..n {
        for j in i + 1..n {
            let overlap = match (screen[i], screen[j]) {
                (Some(a), Some(b)) => a.intersect(b).area() > 0.0,
                _ => false,
            };
            if !overlap {
                continue;
            }
            let i_first = before(&planes[i], &planes[j]).unwrap_or_else(|| {
                let coplanar = planes[i].equation().zip(planes[j].equation()).is_some_and(
                    |((na, pa), (nb, _))| {
                        na.cross(nb).length() < 1e-6
                            && na.dot(planes[j].corners[0] - pa).abs() < 1e-3
                    },
                );
                // Coplanaires : ordre de la pile ; sinon le plus lointain d'abord.
                coplanar || depth[i] >= depth[j]
            });
            let (first, second) = if i_first { (i, j) } else { (j, i) };
            after[first].push(second);
            indegree[second] += 1;
        }
    }
    // Kahn : parmi les calques disponibles, le plus lointain, puis le plus bas dans la pile ;
    // un cycle est rompu par le plus lointain des restants.
    let mut done = vec![false; n];
    let mut order = Vec::with_capacity(n);
    while order.len() < n {
        let pick = |only_free: bool| {
            (0..n)
                .filter(|&i| !done[i] && (!only_free || indegree[i] == 0))
                .max_by(|&a, &b| depth[a].total_cmp(&depth[b]).then(b.cmp(&a)))
        };
        let Some(i) = pick(true).or_else(|| pick(false)) else {
            break;
        };
        done[i] = true;
        order.push(i);
        for &j in &after[i] {
            indegree[j] = indegree[j].saturating_sub(1);
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> CameraView {
        CameraView {
            view: DMat4::from_translation(DVec3::new(-500.0, -500.0, 1000.0)),
            zoom: 1000.0,
            center: DVec2::new(500.0, 500.0),
        }
    }

    fn frame() -> Rect {
        Rect::new(0.0, 0.0, 1000.0, 1000.0)
    }

    #[test]
    fn plane_facing_the_camera_projects_like_a_scale() {
        // Plan à z = 1000 (deux fois plus loin que l'écran) : moitié de taille, centré.
        let p = Projection::new(
            &cam(),
            DMat4::from_translation(DVec3::new(0.0, 0.0, 1000.0)),
            frame(),
        );
        let r = p.rect_bbox(Rect::new(0.0, 0.0, 1000.0, 1000.0)).unwrap();
        assert!(
            (r.x0 - 250.0).abs() < 1e-9 && (r.x1 - 750.0).abs() < 1e-9,
            "{r:?}"
        );
        assert!((p.scale_at(Rect::new(0.0, 0.0, 1000.0, 1000.0)) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn floor_is_clipped_by_the_near_plane_and_the_frame() {
        // Sol (rotation X de 90°) sous la caméra, qui s'étend derrière elle.
        let floor = DMat4::from_translation(DVec3::new(0.0, 600.0, 0.0))
            * DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2);
        let p = Projection::new(&cam(), floor, frame());
        let path = p.project_path(&Rect::new(-1e5, -1e5, 1e5, 1e5).to_path(0.0));
        let b = path.bounding_box();
        assert!(!path.is_empty());
        // Rien au-delà du cadre, rien au-dessus de l'horizon (y = 500).
        assert!(
            b.x0 >= -1000.0 - 1e-6 && b.x1 <= 2000.0 + 1e-6 && b.y1 <= 2000.0 + 1e-6,
            "{b:?}"
        );
        assert!(b.y0 >= 500.0 - 1e-6, "{b:?}");
    }

    #[test]
    fn newell_puts_the_floor_under_a_card_standing_on_it() {
        let c = cam();
        let floor = Plane::new(
            &Projection::new(
                &c,
                DMat4::from_translation(DVec3::new(0.0, 600.0, 0.0))
                    * DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2),
                frame(),
            ),
            Rect::new(-1e4, -1e4, 1e4, 1e4),
        );
        // Carte debout au-dessus du sol, au fond (z = 3000) : son centre est plus loin que
        // celui du sol, mais elle reste devant lui.
        let card = Plane::new(
            &Projection::new(
                &c,
                DMat4::from_translation(DVec3::new(300.0, 300.0, 3000.0)),
                frame(),
            ),
            Rect::new(0.0, 0.0, 400.0, 250.0),
        );
        let all = Some(Rect::new(0.0, 0.0, 1000.0, 1000.0));
        assert_eq!(
            depth_order(&[card.clone(), floor.clone()], &[all, all]),
            vec![1, 0]
        );
        assert_eq!(depth_order(&[floor, card], &[all, all]), vec![0, 1]);
    }

    #[test]
    fn coplanar_layers_keep_the_stack_order() {
        let p = Projection::new(&cam(), DMat4::IDENTITY, frame());
        let a = Plane::new(&p, Rect::new(0.0, 0.0, 100.0, 100.0));
        let b = Plane::new(&p, Rect::new(50.0, 50.0, 150.0, 150.0));
        let all = Some(Rect::new(0.0, 0.0, 1000.0, 1000.0));
        assert_eq!(
            depth_order(&[a.clone(), b.clone()], &[all, all]),
            vec![0, 1]
        );
        assert_eq!(depth_order(&[b, a], &[all, all]), vec![0, 1]);
    }

    #[test]
    fn clip_keeps_the_inner_part() {
        let sq = [
            DVec3::new(-1.0, 0.0, -1.0),
            DVec3::new(1.0, 0.0, -1.0),
            DVec3::new(1.0, 0.0, 1.0),
            DVec3::new(-1.0, 0.0, 1.0),
        ];
        let out = clip(&sq, DVec3::Z, 0.0);
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(|q| q.z >= -1e-12));
    }
}
