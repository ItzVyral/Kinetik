//! Actions d'édition sur une composition (sans interface) : création de calques, presets,
//! Easy Ease, découpe et déplacement de calques. Toutes testables.
//!
//! Avec un tempo, les temps écrits le sont en beats (source de vérité, CLAUDE.md).

use crate::props::{Animated, PropId};
use glam::DVec2;
use kinetik_core::{
    Color, Composition, Ease, Keyframe, Layer, LayerKind, LineCap, LineJoin, Path, Project,
    Property, ShapeGroup, ShapeItem, ShapeLayer, SolidLayer, Tempo, TextAlign, TextAnimator,
    TextLayer, TextPreset, Transform,
};

fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// Écrit un temps de comp absolu (in, out, start) : en beats si un tempo existe.
pub fn set_comp_time(
    secs: &mut Option<f64>,
    beats: &mut Option<f64>,
    t: f64,
    tempo: Option<&Tempo>,
) {
    match tempo {
        Some(tempo) => {
            *beats = Some(round6(tempo.secs_to_beats(t)));
            *secs = None;
        }
        None => {
            *secs = Some(round6(t));
            *beats = None;
        }
    }
}

/// Ajoute la musique `path` aux médias et l'attache à la composition (début du fichier, sans
/// fondu) ; renvoie l'identifiant du média.
pub fn attach_music(project: &mut Project, comp_id: &str, path: &std::path::Path) -> String {
    let name = path
        .file_stem()
        .map_or_else(|| "musique".into(), |s| s.to_string_lossy().into_owned());
    let id: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    project.assets.insert(
        id.clone(),
        kinetik_core::Asset {
            path: path.to_string_lossy().into_owned(),
            sha256: None,
        },
    );
    if let Some(c) = project.comps.get_mut(comp_id) {
        c.audio = Some(kinetik_core::CompAudio {
            asset: id.clone(),
            start_in_file: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
        });
    }
    id
}

/// Insère un calque en haut de la pile (comme AE) avec un identifiant neuf ; renvoie son indice.
pub fn insert_layer(comp: &mut Composition, mut layer: Layer) -> usize {
    if layer.id.is_none() {
        layer.id = Some(comp.next_layer_id());
    }
    comp.layers.insert(0, layer);
    0
}

/// Calque texte centré dans la comp (police livrée par défaut : Inter).
pub fn text_layer(comp: &Composition, text: &str) -> Layer {
    let mut t = TextLayer::new(text, "Inter", 160.0);
    t.weight = 800.0;
    t.align = TextAlign::Center;
    t.fill = Some(Property::Static(Color::from_srgb8(0x11, 0x11, 0x13, 255)));
    let (w, h) = (f64::from(comp.size.0), f64::from(comp.size.1));
    Layer::new(text, LayerKind::Text(Box::new(t)))
        .with_transform(Transform::at(DVec2::new(w / 2.0, h / 2.0 + 55.0)))
}

/// Zigzag orange qui se dessine (Trim Paths de 0 à 100 % en 2 temps à partir de `t`).
pub fn zigzag_layer(comp: &Composition, t: f64) -> Layer {
    let (w, h) = (f64::from(comp.size.0), f64::from(comp.size.1));
    // Points autour de l'origine du calque, placé au centre de la comp (comme un calque de forme d'AE).
    let points = (0..6).map(|i| {
        let x = w * (0.125 * f64::from(i) - 0.3125);
        let y = h * if i % 2 == 0 { 0.1111 } else { -0.1111 };
        DVec2::new(x, y)
    });
    let tempo = comp.tempo.as_ref();
    let beat = tempo.map_or(0.5, Tempo::beat_duration);
    let mut k0 = Keyframe::at(t, 0.0).ease_out(Ease::Named(kinetik_core::EasingFn::OutExpo));
    let mut k1 = Keyframe::at(t + 2.0 * beat, 100.0);
    crate::props::set_key_time(&mut k0, t, tempo);
    crate::props::set_key_time(&mut k1, t + 2.0 * beat, tempo);
    let mut stroke = ShapeItem::stroke(Color::from_hex("#FF7300").unwrap_or(Color::BLACK), 56.0);
    if let ShapeItem::Stroke { cap, join, .. } = &mut stroke {
        *cap = LineCap::Round;
        *join = LineJoin::Round;
    }
    let mut group = ShapeGroup::new(vec![
        ShapeItem::Path {
            path: Property::Static(Path::polyline(points, false)),
        },
        ShapeItem::TrimPaths {
            start: Property::Static(0.0),
            end: Property::Animated(vec![k0, k1]),
            offset: Property::Static(0.0),
            mode: Default::default(),
        },
        stroke,
    ]);
    group.name = Some("trait".into());
    Layer::new(
        "zigzag",
        LayerKind::Shape(ShapeLayer {
            groups: vec![group],
        }),
    )
    .with_transform(Transform::at(DVec2::new(w / 2.0, h / 2.0)))
}

/// Calque de forme : rectangle ou ellipse centré, fond orange.
pub fn shape_layer(comp: &Composition, ellipse: bool) -> Layer {
    let (w, h) = (f64::from(comp.size.0), f64::from(comp.size.1));
    let size = DVec2::splat(h * 0.3);
    let generator = if ellipse {
        ShapeItem::ellipse(size, DVec2::ZERO)
    } else {
        ShapeItem::rect(size, DVec2::ZERO, 0.0)
    };
    let fill = ShapeItem::fill(Color::from_hex("#FF7300").unwrap_or(Color::BLACK));
    Layer::new(
        if ellipse { "Ellipse" } else { "Rectangle" },
        LayerKind::Shape(ShapeLayer {
            groups: vec![ShapeGroup::new(vec![generator, fill])],
        }),
    )
    .with_transform(Transform::at(DVec2::new(w / 2.0, h / 2.0)))
}

/// Solide de la taille de la comp (Ctrl+Y).
pub fn solid_layer(color: Color) -> Layer {
    Layer::new("Solide", LayerKind::Solid(SolidLayer { color, size: None }))
}

/// Nul (objet de parentage).
pub fn null_layer(comp: &Composition) -> Layer {
    let (w, h) = (f64::from(comp.size.0), f64::from(comp.size.1));
    Layer::new("Nul", LayerKind::Null).with_transform(Transform::at(DVec2::new(w / 2.0, h / 2.0)))
}

/// Presets de texte disponibles : (nom affiché, identifiant RON).
pub const PRESETS: [(&str, &str); 11] = [
    ("Rise", "Rise"),
    ("Pop", "Pop"),
    ("Slide", "Slide"),
    ("Glitch", "Glitch"),
    ("Typewriter", "Typewriter"),
    ("Decode", "Decode"),
    ("Color flicker", "ColorFlicker"),
    ("Fill wipe", "FillWipe"),
    ("Block reveal", "BlockReveal"),
    ("Wave", "Wave"),
    ("Kinetic hit", "KineticHit"),
];

/// Preset `ident` démarrant au temps local `start` (en beats si un tempo existe).
pub fn preset(ident: &str, start: f64, tempo: Option<&Tempo>) -> Option<TextPreset> {
    let start = match tempo {
        Some(tempo) => format!(
            "start_beats: Some({:?})",
            round6(tempo.duration_to_beats(start))
        ),
        None => format!("start: Some({:?})", round6(start)),
    };
    ron::from_str(&format!("{ident}({start})")).ok()
}

/// Applique un preset à un calque texte (remplace un preset du même type) ; `false` si le
/// calque n'est pas un texte.
pub fn apply_preset(layer: &mut Layer, preset: TextPreset) -> bool {
    let LayerKind::Text(text) = &mut layer.kind else {
        return false;
    };
    let name = preset.name();
    text.animators
        .retain(|a| !matches!(a, TextAnimator::Preset(p) if p.name() == name));
    text.animators.push(TextAnimator::Preset(preset));
    true
}

/// Variante d'Easy Ease (F9, Shift+F9, Ctrl+Shift+F9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EaseKind {
    Both,
    In,
    Out,
}

/// Easy Ease d'AE sur la keyframe `i` : vitesse 0, influence 33,33 %.
pub fn easy_ease(prop: &mut dyn Animated, i: usize, kind: EaseKind) {
    let e = Some(Ease::easy_ease());
    match kind {
        EaseKind::Both => prop.set_eases(i, e, e),
        EaseKind::In => prop.set_eases(i, e, None),
        EaseKind::Out => prop.set_eases(i, None, e),
    }
}

/// Alt+[ : le calque commence au temps courant.
pub fn trim_in(layer: &mut Layer, t: f64, tempo: Option<&Tempo>) {
    set_comp_time(&mut layer.in_point, &mut layer.in_beats, t, tempo);
}

/// Alt+] : le calque finit au temps courant (image courante incluse).
pub fn trim_out(layer: &mut Layer, t: f64, tempo: Option<&Tempo>) {
    set_comp_time(&mut layer.out_point, &mut layer.out_beats, t, tempo);
}

/// Décale tout le calque (in, out, start) de `dt` secondes.
pub fn shift_layer(layer: &mut Layer, dt: f64, tempo: Option<&Tempo>, comp_duration: f64) {
    let (i, o, s) = (
        layer.in_time(tempo),
        layer.out_time(tempo, comp_duration),
        layer.start_time(tempo),
    );
    let out_set = layer.out_point.is_some() || layer.out_beats.is_some();
    set_comp_time(&mut layer.in_point, &mut layer.in_beats, i + dt, tempo);
    set_comp_time(&mut layer.start, &mut layer.start_beats, s + dt, tempo);
    // Un calque sans out explicite garde sa durée.
    if out_set || dt < 0.0 {
        set_comp_time(&mut layer.out_point, &mut layer.out_beats, o + dt, tempo);
    }
}

/// [ : déplace le calque pour qu'il commence au temps courant.
pub fn move_in_to(layer: &mut Layer, t: f64, tempo: Option<&Tempo>, comp_duration: f64) {
    let dt = t - layer.in_time(tempo);
    shift_layer(layer, dt, tempo, comp_duration);
}

/// ] : déplace le calque pour qu'il finisse au temps courant.
pub fn move_out_to(layer: &mut Layer, t: f64, tempo: Option<&Tempo>, comp_duration: f64) {
    let o = layer.out_time(tempo, comp_duration);
    let dt = t - o;
    let out_set = layer.out_point.is_some() || layer.out_beats.is_some();
    if !out_set {
        set_comp_time(&mut layer.out_point, &mut layer.out_beats, o, tempo);
    }
    shift_layer(layer, dt, tempo, comp_duration);
}

/// Ctrl+Shift+D : coupe le calque `i` à `t` ; la seconde partie est placée au-dessus (AE).
/// Renvoie l'indice de la nouvelle partie.
pub fn split_layer(comp: &mut Composition, i: usize, t: f64) -> Option<usize> {
    let tempo = comp.tempo;
    let tempo = tempo.as_ref();
    let layer = comp.layers.get_mut(i)?;
    if t <= layer.in_time(tempo) || t >= layer.out_time(tempo, comp.duration) {
        return None;
    }
    let mut second = layer.clone();
    trim_out(layer, t, tempo);
    trim_in(&mut second, t, tempo);
    second.id = Some(comp.next_layer_id());
    second.parent = comp.layers[i].parent;
    comp.layers.insert(i, second);
    Some(i)
}

/// Ctrl+D : duplique le calque `i` au-dessus de lui ; renvoie l'indice de la copie.
pub fn duplicate_layer(comp: &mut Composition, i: usize) -> Option<usize> {
    let mut copy = comp.layers.get(i)?.clone();
    copy.id = Some(comp.next_layer_id());
    copy.name = format!("{} 2", copy.name);
    comp.layers.insert(i, copy);
    Some(i)
}

/// Supprime les calques d'indices `indices` ; les enfants d'un calque supprimé perdent leur
/// parent (AE).
pub fn delete_layers(comp: &mut Composition, indices: &[usize]) {
    let mut sorted = indices.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let removed: Vec<_> = sorted
        .iter()
        .filter_map(|&i| comp.layers.get(i).and_then(|l| l.id))
        .collect();
    for &i in sorted.iter().rev() {
        if i < comp.layers.len() {
            comp.layers.remove(i);
        }
    }
    for l in &mut comp.layers {
        if l.parent.is_some_and(|p| removed.contains(&p)) {
            l.parent = None;
        }
    }
}

/// Temps locaux de toutes les keyframes d'un calque, convertis en temps de comp (J / K).
pub fn layer_key_times(layer: &Layer, tempo: Option<&Tempo>) -> Vec<f64> {
    let mut times: Vec<f64> = crate::props::prop_ids(layer)
        .iter()
        .filter_map(|id| crate::props::prop(layer, id))
        .flat_map(|p| p.key_times(tempo))
        .map(|t| layer.comp_time(t, tempo))
        .collect();
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    times
}

/// Keyframe précédente (J) ou suivante (K) parmi `times`.
pub fn adjacent_key(times: &[f64], t: f64, forward: bool) -> Option<f64> {
    const EPS: f64 = 1e-6;
    if forward {
        times.iter().copied().find(|&k| k > t + EPS)
    } else {
        times.iter().rev().copied().find(|&k| k < t - EPS)
    }
}

/// Propriétés animées d'un calque (U).
pub fn animated_props(layer: &Layer) -> Vec<PropId> {
    crate::props::prop_ids(layer)
        .into_iter()
        .filter(|id| crate::props::prop(layer, id).is_some_and(|p| p.is_animated()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::{ShapeField, TransformField, prop_mut};
    use kinetik_core::FrameRate;

    fn comp() -> Composition {
        Composition::new("c", (1920, 1080), FrameRate::FPS_30, 10.0)
    }

    #[test]
    fn layers_are_inserted_on_top_with_fresh_ids() {
        let mut c = comp();
        insert_layer(&mut c, solid_layer(Color::BLACK));
        let t = text_layer(&c, "NIGHT");
        insert_layer(&mut c, t);
        assert_eq!(c.layers[0].name, "NIGHT");
        assert_ne!(c.layers[0].id, c.layers[1].id);
        assert!(matches!(c.layers[0].kind, LayerKind::Text(_)));
    }

    #[test]
    fn presets_parse_and_replace() {
        let tempo = Tempo::new(117.0, 0.186, 4);
        let p = preset("Rise", 60.0 / 117.0, Some(&tempo)).unwrap();
        assert_eq!(p.timing().start_beats, Some(1.0));
        for (_, ident) in PRESETS {
            assert!(preset(ident, 0.0, None).is_some(), "{ident}");
        }
        let c = comp();
        let mut l = text_layer(&c, "A");
        assert!(apply_preset(&mut l, p.clone()));
        assert!(apply_preset(&mut l, p));
        let LayerKind::Text(t) = &l.kind else {
            panic!()
        };
        assert_eq!(t.animators.len(), 1);
        assert!(!apply_preset(
            &mut solid_layer(Color::BLACK),
            preset("Pop", 0.0, None).unwrap()
        ));
    }

    #[test]
    fn zigzag_draws_on_the_beat() {
        let mut c = comp();
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        let mut l = zigzag_layer(&c, 1.0);
        let end = PropId::Shape {
            path: vec![0, 1],
            field: ShapeField::End,
        };
        let p = prop_mut(&mut l, &end).unwrap();
        assert_eq!(p.key_times(c.tempo.as_ref()), vec![1.0, 2.0]);
        assert_eq!(p.components_at(2.0, c.tempo.as_ref()), vec![100.0]);
        easy_ease(p, 1, EaseKind::In);
        assert_eq!(p.key_eases(1).unwrap().0, Ease::easy_ease());
    }

    #[test]
    fn trim_move_split() {
        let mut c = comp();
        insert_layer(&mut c, solid_layer(Color::BLACK));
        let l = &mut c.layers[0];
        trim_in(l, 2.0, None);
        trim_out(l, 5.0, None);
        move_in_to(l, 3.0, None, 10.0);
        assert_eq!(
            (l.in_time(None), l.out_time(None, 10.0), l.start_time(None)),
            (3.0, 6.0, 1.0)
        );
        move_out_to(l, 8.0, None, 10.0);
        assert_eq!((l.in_time(None), l.out_time(None, 10.0)), (5.0, 8.0));
        assert_eq!(split_layer(&mut c, 0, 6.5), Some(0));
        assert_eq!(c.layers.len(), 2);
        assert_eq!(
            (c.layers[0].in_time(None), c.layers[0].out_time(None, 10.0)),
            (6.5, 8.0)
        );
        assert_eq!(
            (c.layers[1].in_time(None), c.layers[1].out_time(None, 10.0)),
            (5.0, 6.5)
        );
        assert_eq!(split_layer(&mut c, 0, 9.0), None);
        // Avec un tempo : écrit en beats.
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        trim_in(&mut c.layers[0], 7.0, c.tempo.as_ref());
        assert_eq!(
            (c.layers[0].in_point, c.layers[0].in_beats),
            (None, Some(14.0))
        );
    }

    #[test]
    fn duplicate_delete_and_key_navigation() {
        let mut c = comp();
        let n = null_layer(&c);
        insert_layer(&mut c, n);
        let parent = c.layers[0].id;
        let mut child = solid_layer(Color::BLACK);
        child.parent = parent;
        insert_layer(&mut c, child);
        assert_eq!(duplicate_layer(&mut c, 0), Some(0));
        assert_eq!(c.layers[0].parent, parent);
        delete_layers(&mut c, &[2]);
        assert!(c.layers.iter().all(|l| l.parent.is_none()));

        let mut l = c.layers[0].clone();
        l.start = Some(1.0);
        let pos = prop_mut(&mut l, &PropId::Transform(TransformField::Position)).unwrap();
        pos.add_key(0.0, None);
        pos.add_key(2.0, None);
        let times = layer_key_times(&l, None);
        assert_eq!(times, vec![1.0, 3.0]);
        assert_eq!(adjacent_key(&times, 1.0, true), Some(3.0));
        assert_eq!(adjacent_key(&times, 1.0, false), None);
        assert_eq!(
            animated_props(&l),
            vec![PropId::Transform(TransformField::Position)]
        );
    }
}
