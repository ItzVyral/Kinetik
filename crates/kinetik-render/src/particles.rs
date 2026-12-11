//! Particules (`docs/engine/particules.md`) : simulation déterministe et dessin.
//!
//! Le rendu reste une fonction pure du temps (CLAUDE.md) : à chaque image, les naissances
//! encore vivantes sont recalculées depuis le début du calque (émission continue intégrée à pas
//! fixe, rafales sur les temps ou les frappes), et chaque particule est intégrée depuis sa
//! naissance à pas fixe de 1/120 s. Ses tirages (durée de vie, vitesse, direction, taille,
//! couleur, rotation) viennent d'un hachage de la graine du calque et de son numéro : la même
//! image donne toujours les mêmes particules, quel que soit l'ordre de rendu.

use crate::canvas::Canvas;
use glam::DVec2;
use kinetik_core::{Bursts, Color, Emitter, ParticleLayer, ParticleShape};
use vello::kurbo::{Affine, BezPath, Cap, Circle, Ellipse, PathEl, Point, Shape, Stroke};
use vello::peniko::{BlendMode, BrushRef, Fill, ImageData};

/// Pas de la simulation (s).
pub const DT: f64 = 1.0 / 120.0;
/// Particules vivantes dessinées au plus.
pub const MAX_ALIVE: usize = 5000;
/// Les contours d'un calque émetteur sont relevés tous les dixièmes de seconde.
const EMITTER_STEP: f64 = 0.1;

/// Nombre pseudo-aléatoire dans [0, 1) tiré de `(seed, id, k)`.
pub fn rand(seed: u32, id: u32, k: u32) -> f64 {
    let mut h =
        seed.wrapping_mul(0x9E37_79B9) ^ id.wrapping_mul(0x85EB_CA6B) ^ k.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    f64::from(h) / 4_294_967_296.0
}

/// Naissance : instant (temps du calque, s) et numéro de la particule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Birth {
    pub t: f64,
    pub id: u32,
}

/// Naissances encore vivantes à `t` (temps du calque). `rate(u)` : débit au temps `u` ;
/// `bursts` : instants des rafales (temps du calque) déjà calculés.
pub fn births(p: &ParticleLayer, t: f64, rate: impl Fn(f64) -> f64, bursts: &[f64]) -> Vec<Birth> {
    let max_life = p.lifetime * (1.0 + p.lifetime_var.clamp(0.0, 1.0));
    let from = t - max_life;
    let mut out = Vec::new();
    // Émission continue : cumul du débit à pas fixe depuis le début du calque.
    if t > 0.0 {
        let mut acc = 0.0f64;
        let mut u = 0.0f64;
        let mut n = 0u32;
        while u < t {
            let step = DT.min(t - u);
            let r = rate(u).max(0.0);
            let next = acc + r * step;
            while f64::from(n) + 1.0 <= next {
                n += 1;
                // Instant exact du passage du cumul par n.
                let te = u + (f64::from(n) - acc) / r.max(1e-12);
                if te >= from && te <= t {
                    out.push(Birth { t: te, id: n });
                }
            }
            acc = next;
            u += step;
        }
    }
    if let Some(count) = match p.bursts {
        Bursts::None => None,
        Bursts::Beats { count, .. } | Bursts::Hits { count, .. } => Some(count),
    } {
        for (b, &te) in bursts.iter().enumerate() {
            if te >= from && te <= t {
                for i in 0..count.min(2000) {
                    out.push(Birth {
                        t: te,
                        id: 0x4000_0000 + (b as u32) * 2048 + i,
                    });
                }
            }
        }
    }
    out
}

/// État d'une particule à un instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub pos: DVec2,
    pub vel: DVec2,
    /// Âge relatif (0 à la naissance, 1 à la mort).
    pub age: f64,
    /// Temps écoulé depuis la naissance (s).
    pub elapsed: f64,
    pub size: f64,
    /// Rotation (degrés).
    pub rotation: f64,
    pub color: Color,
    pub opacity: f64,
    /// Phase du voletage (pétales).
    pub phase: f64,
    pub id: u32,
}

/// Force de turbulence au point `x` à l'instant `t` : rotationnel d'un potentiel lisse
/// (tourbillons sans source ni puits), amplitude `amount`, tourbillons de `scale` px.
fn turbulence(x: DVec2, t: f64, amount: f64, scale: f64, seed: u32) -> DVec2 {
    if amount == 0.0 {
        return DVec2::ZERO;
    }
    let k = 1.0 / scale.max(1.0);
    let s = f64::from(seed % 1000) * 0.731;
    // ψ = sin(a)·cos(b) + ½ sin(c)·cos(d) ; force = (∂ψ/∂y, −∂ψ/∂x).
    let (a, b) = (
        x.x * k * 1.7 + t * 0.9 + s,
        x.y * k * 1.3 - t * 0.6 + 2.0 * s,
    );
    let (c, d) = (x.x * k * 3.1 - t * 1.3 + 0.5 * s, x.y * k * 2.9 + t * 1.1);
    let dpsi_dx = 1.7 * k * a.cos() * b.cos() + 0.5 * 3.1 * k * c.cos() * d.cos();
    let dpsi_dy = -1.3 * k * a.sin() * b.sin() - 0.5 * 2.9 * k * c.sin() * d.sin();
    DVec2::new(dpsi_dy, -dpsi_dx) * amount / k
}

/// Accélération d'une particule en `x` avec la vitesse `v`.
fn accel(p: &ParticleLayer, x: DVec2, v: DVec2, t: f64) -> DVec2 {
    let mut a = p.gravity - v * p.drag.max(0.0)
        + turbulence(x, t, p.turbulence, p.turbulence_scale, p.seed);
    if let Some((at, strength)) = p.attractor {
        let d = at - x;
        a += d / (d.length() + 20.0) * strength;
    }
    a
}

/// Particule `b` à l'instant `t` ; `spawn` : point de naissance tiré de `r ∈ [0, 1)²`.
pub fn simulate(p: &ParticleLayer, b: Birth, t: f64, spawn: DVec2) -> Option<Particle> {
    let r = |k| rand(p.seed, b.id, k);
    let var = |v: f64, k| 1.0 + v.clamp(0.0, 1.0) * (2.0 * r(k) - 1.0);
    let life = (p.lifetime * var(p.lifetime_var, 1)).max(0.05);
    let elapsed = t - b.t;
    if !(0.0..life).contains(&elapsed) {
        return None;
    }
    let speed = p.speed * var(p.speed_var, 2);
    // 0° = vers le haut, sens horaire (AE).
    let angle = (p.direction + p.spread * (r(3) - 0.5)).to_radians();
    let mut v = DVec2::new(angle.sin(), -angle.cos()) * speed;
    let mut x = spawn;
    let steps = (elapsed / DT).floor() as u32;
    let mut u = b.t;
    for _ in 0..steps {
        v += accel(p, x, v, u) * DT;
        x += v * DT;
        u += DT;
    }
    let rest = elapsed - f64::from(steps) * DT;
    if rest > 0.0 {
        v += accel(p, x, v, u) * rest;
        x += v * rest;
    }
    let age = elapsed / life;
    let size = p.size * var(p.size_var, 4) * if p.shrink { (1.0 - age).sqrt() } else { 1.0 };
    let color = if p.colors.is_empty() {
        Color::WHITE
    } else {
        p.colors[((r(5) * p.colors.len() as f64) as usize).min(p.colors.len() - 1)]
    };
    // Apparition sur 5 % de la vie, extinction sur les 25 derniers.
    let opacity = (age / 0.05).min(1.0) * ((1.0 - age) / 0.25).min(1.0);
    let rotation = 360.0 * r(6) + p.spin * (2.0 * r(7) - 1.0) * elapsed;
    Some(Particle {
        pos: x,
        vel: v,
        age,
        elapsed,
        size,
        rotation,
        color,
        opacity: opacity.clamp(0.0, 1.0),
        phase: r(8) * std::f64::consts::TAU,
        id: b.id,
    })
}

/// Contours relevés en dessinant un calque (enregistreur de tracés) : polylignes en px de
/// sortie, avec leurs longueurs cumulées pour tirer un point au hasard.
#[derive(Debug, Default)]
pub struct Outline {
    points: Vec<DVec2>,
    /// Longueur cumulée jusqu'au point `i` ; `NaN` marque le début d'une nouvelle polyligne.
    cumulative: Vec<f64>,
    total: f64,
}

impl Outline {
    fn add(&mut self, transform: Affine, path: &BezPath) {
        let mut last: Option<DVec2> = None;
        let mut start: Option<DVec2> = None;
        let mut push = |o: &mut Self, p: Point, new: bool| {
            let q = DVec2::new(p.x, p.y);
            if new {
                o.points.push(q);
                o.cumulative.push(f64::NAN);
            } else if let Some(prev) = last {
                o.total += prev.distance(q);
                o.points.push(q);
                o.cumulative.push(o.total);
            }
            last = Some(q);
        };
        vello::kurbo::flatten(transform * path.clone(), 0.5, |el| match el {
            PathEl::MoveTo(p) => {
                push(self, p, true);
                start = Some(DVec2::new(p.x, p.y));
            }
            PathEl::LineTo(p) => push(self, p, false),
            PathEl::ClosePath => {
                if let Some(s) = start {
                    push(self, Point::new(s.x, s.y), false);
                }
            }
            _ => {}
        });
    }

    /// Point des contours à la fraction `f` ∈ [0, 1) de leur longueur totale.
    pub fn sample(&self, f: f64) -> Option<DVec2> {
        if self.total <= 0.0 {
            return self.points.first().copied();
        }
        let target = f.clamp(0.0, 1.0) * self.total;
        let i = self
            .cumulative
            .iter()
            .position(|&c| !c.is_nan() && c >= target)?;
        let (a, b) = (self.points[i - 1], self.points[i]);
        let ca = if self.cumulative[i - 1].is_nan() {
            // Début de polyligne : sa longueur cumulée est celle du point d'avant.
            self.cumulative[..i - 1]
                .iter()
                .rev()
                .find(|c| !c.is_nan())
                .copied()
                .unwrap_or(0.0)
        } else {
            self.cumulative[i - 1]
        };
        let seg = self.cumulative[i] - ca;
        let k = if seg > 0.0 { (target - ca) / seg } else { 0.0 };
        Some(a.lerp(b, k.clamp(0.0, 1.0)))
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
}

impl Canvas for Outline {
    fn fill_path(
        &mut self,
        _rule: Fill,
        transform: Affine,
        _brush: BrushRef<'_>,
        _brush_transform: Option<Affine>,
        path: &BezPath,
    ) {
        self.add(transform, path);
    }

    fn stroke_path(
        &mut self,
        _style: &Stroke,
        transform: Affine,
        _brush: BrushRef<'_>,
        _brush_transform: Option<Affine>,
        path: &BezPath,
    ) {
        self.add(transform, path);
    }

    fn push_layer_path(&mut self, _: BlendMode, _: f32, _: Affine, _: &BezPath) {}
    fn push_clip_path(&mut self, _: Affine, _: &BezPath) {}
    fn pop_layer(&mut self) {}

    fn draw_image(&mut self, image: &ImageData, transform: Affine) {
        let r = vello::kurbo::Rect::new(0.0, 0.0, f64::from(image.width), f64::from(image.height));
        self.add(transform, &r.to_path(0.1));
    }
}

/// Point de naissance de la particule `b` (repère du calque de particules). `outline(t)` :
/// contours du calque émetteur relevés à l'instant `t` (arrondi au dixième de seconde).
pub fn spawn_point(
    p: &ParticleLayer,
    b: Birth,
    outline: &mut dyn FnMut(f64) -> Option<std::rc::Rc<Outline>>,
) -> Option<DVec2> {
    let r = |k| rand(p.seed, b.id, k);
    match &p.emitter {
        Emitter::Point(x) => Some(*x),
        Emitter::Rect { center, size } => {
            Some(*center + DVec2::new(r(10) - 0.5, r(11) - 0.5) * *size)
        }
        Emitter::Layer(_) => {
            let q = (b.t / EMITTER_STEP).round() * EMITTER_STEP;
            outline(q)?.sample(r(10))
        }
    }
}

/// Cœur unité (pointe en bas), centré, de largeur 1.
fn heart() -> BezPath {
    let mut h = BezPath::new();
    h.move_to((0.0, 0.35));
    h.curve_to((-0.1, 0.25), (-0.5, 0.05), (-0.5, -0.17));
    h.curve_to((-0.5, -0.38), (-0.22, -0.47), (0.0, -0.27));
    h.curve_to((0.22, -0.47), (0.5, -0.38), (0.5, -0.17));
    h.curve_to((0.5, 0.05), (0.1, 0.25), (0.0, 0.35));
    h.close_path();
    h
}

fn star() -> BezPath {
    let mut s = BezPath::new();
    for k in 0..10 {
        let a = std::f64::consts::PI * f64::from(k) / 5.0 - std::f64::consts::FRAC_PI_2;
        let r = if k % 2 == 0 { 0.5 } else { 0.21 };
        let pt = (a.cos() * r, a.sin() * r);
        if k == 0 {
            s.move_to(pt);
        } else {
            s.line_to(pt);
        }
    }
    s.close_path();
    s
}

/// Dessine une particule dans le repère `affine`.
pub(crate) fn draw(scene: &mut dyn Canvas, p: &ParticleLayer, q: &Particle, affine: Affine) {
    if q.opacity <= 0.0 || q.size <= 0.0 {
        return;
    }
    let [r, g, b, a] = q.color.to_srgb();
    let brush = vello::peniko::Color::new([r, g, b, a * q.opacity as f32]);
    let at = affine * Affine::translate((q.pos.x, q.pos.y));
    let rot = Affine::rotate(q.rotation.to_radians());
    match p.shape {
        ParticleShape::Spark => {
            // Traînée le long de la vitesse (30 ms de trajet), d'au moins la taille.
            let speed = q.vel.length();
            let dir = if speed > 1e-6 {
                q.vel / speed
            } else {
                DVec2::Y
            };
            let len = (speed * 0.03).max(q.size);
            let tail = -dir * len;
            let mut line = BezPath::new();
            line.move_to((0.0, 0.0));
            line.line_to((tail.x, tail.y));
            let stroke = Stroke::new((q.size * 0.25).max(0.5)).with_caps(Cap::Round);
            scene.stroke(&stroke, at, brush, None, &line);
        }
        ParticleShape::Petal => {
            // Voletage : rotation qui balance et retournement (échelle horizontale).
            let flutter = (q.elapsed * 4.0 + q.phase).sin() * 35.0;
            let flip = (q.elapsed * 5.0 + q.phase).cos().abs().max(0.15);
            let t = at
                * Affine::rotate((q.rotation + flutter).to_radians())
                * Affine::scale_non_uniform(flip, 1.0);
            let e = Ellipse::new((0.0, 0.0), (q.size * 0.32, q.size * 0.55), 0.0);
            scene.fill(Fill::NonZero, t, brush, None, &e);
        }
        ParticleShape::Heart => {
            scene.fill(
                Fill::NonZero,
                at * rot * Affine::scale(q.size),
                brush,
                None,
                &heart(),
            );
        }
        ParticleShape::Star => {
            scene.fill(
                Fill::NonZero,
                at * rot * Affine::scale(q.size),
                brush,
                None,
                &star(),
            );
        }
        ParticleShape::Shard => {
            let rr = |k| rand(p.seed, q.id, k);
            let mut tri = BezPath::new();
            for k in 0..3u32 {
                let ang = f64::from(k) * 2.1 + rr(20 + k) * 0.8;
                let rad = 0.5 + 0.5 * rr(30 + k);
                let pt = (ang.cos() * rad, ang.sin() * rad * 0.6);
                if k == 0 {
                    tri.move_to(pt);
                } else {
                    tri.line_to(pt);
                }
            }
            tri.close_path();
            scene.fill(
                Fill::NonZero,
                at * rot * Affine::scale(q.size),
                brush,
                None,
                &tri,
            );
        }
        ParticleShape::Dot => {
            scene.fill(
                Fill::NonZero,
                at,
                brush,
                None,
                &Circle::new((0.0, 0.0), q.size / 2.0),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    fn continuous_emission_is_regular_and_deterministic() {
        let p = ParticleLayer {
            lifetime: 1.0,
            lifetime_var: 0.0,
            ..ParticleLayer::default()
        };
        // 10 par seconde : naissances à 0,1 · n, vivantes sur 1 s.
        let b = births(&p, 2.05, |_| 10.0, &[]);
        assert_eq!(b.len(), 10);
        assert!((b[0].t - 1.1).abs() < 1e-9, "{}", b[0].t);
        assert!((b[9].t - 2.0).abs() < 1e-9);
        // Même image, mêmes naissances (rendu pur).
        assert_eq!(b, births(&p, 2.05, |_| 10.0, &[]));
    }

    #[test]
    fn bursts_spawn_at_once_and_die_after_their_lifetime() {
        let p = ParticleLayer {
            rate: kinetik_core::Property::Static(0.0),
            bursts: Bursts::Beats {
                every: 1.0,
                count: 30,
            },
            lifetime: 0.5,
            lifetime_var: 0.0,
            ..ParticleLayer::default()
        };
        let times = [0.0, 0.5, 1.0];
        let b = births(&p, 0.7, |_| 0.0, &times);
        assert_eq!(b.len(), 30);
        assert!(b.iter().all(|x| x.t == 0.5));
        assert!(
            b.iter()
                .all(|x| simulate(&p, *x, 1.01, DVec2::ZERO).is_none())
        );
    }

    #[test]
    fn particles_follow_ballistic_motion_without_forces() {
        let p = ParticleLayer {
            speed: 100.0,
            speed_var: 0.0,
            spread: 0.0,
            direction: 90.0,
            drag: 0.0,
            gravity: DVec2::new(0.0, 200.0),
            lifetime: 5.0,
            lifetime_var: 0.0,
            ..ParticleLayer::default()
        };
        let q = simulate(&p, Birth { t: 0.0, id: 1 }, 1.0, DVec2::ZERO).unwrap();
        // x = v·t ; y = ½ g t² (Euler semi-implicite à 1/120 s : à 1 px près).
        assert!((q.pos.x - 100.0).abs() < 1e-6, "{}", q.pos.x);
        assert!((q.pos.y - 100.0).abs() < 1.0, "{}", q.pos.y);
        assert!((q.age - 0.2).abs() < 1e-9);
    }

    #[test]
    fn drag_slows_particles_down() {
        let p = ParticleLayer {
            speed: 100.0,
            speed_var: 0.0,
            spread: 0.0,
            drag: 2.0,
            lifetime: 5.0,
            lifetime_var: 0.0,
            ..ParticleLayer::default()
        };
        let q = simulate(&p, Birth { t: 0.0, id: 1 }, 1.0, DVec2::ZERO).unwrap();
        assert!((q.vel.length() - 100.0 * (-2.0f64).exp()).abs() < 2.0);
    }

    #[test]
    fn outlines_are_sampled_by_length() {
        let mut o = Outline::default();
        let mut sq = BezPath::new();
        sq.move_to((0.0, 0.0));
        sq.line_to((10.0, 0.0));
        sq.line_to((10.0, 10.0));
        sq.line_to((0.0, 10.0));
        sq.close_path();
        o.add(Affine::translate((5.0, 5.0)), &sq);
        assert!((o.total - 40.0).abs() < 1e-9);
        let m = o.sample(0.375).unwrap();
        assert!((m - DVec2::new(15.0, 10.0)).length() < 1e-9, "{m}");
    }
}
