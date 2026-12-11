//! Actions d'édition sur une composition (sans interface) : création de calques, presets,
//! Easy Ease, découpe et déplacement de calques. Toutes testables.
//!
//! Avec un tempo, les temps écrits le sont en beats (source de vérité, CLAUDE.md).

use crate::props::{Animated, PropId};
use glam::DVec2;
use kinetik_core::{
    Color, Composition, Ease, EasingFn, Keyframe, Layer, LayerKind, LineCap, LineJoin, Path,
    Project, Property, ShapeGroup, ShapeItem, ShapeLayer, SolidLayer, Tempo, TextAlign,
    TextAnimator, TextLayer, TextPreset, Transform,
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
            size: None,
            ..Default::default()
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

/// Ajoute un média audio (piste séparée…) sans l'attacher ; renvoie son identifiant (celui
/// d'un média déjà présent au même chemin s'il existe).
pub fn add_audio(
    project: &mut Project,
    path: &std::path::Path,
    project_dir: Option<&std::path::Path>,
) -> String {
    let stored = asset_path(path, project_dir);
    if let Some((id, _)) = project.assets.iter().find(|(_, a)| a.path == stored) {
        return id.clone();
    }
    let id = asset_id(project, path);
    project.assets.insert(
        id.clone(),
        kinetik_core::Asset {
            path: stored,
            ..Default::default()
        },
    );
    id
}

/// Identifiant d'asset libre tiré du nom du fichier (`clip`, `clip_2`…).
pub fn asset_id(project: &Project, path: &std::path::Path) -> String {
    let stem = path
        .file_stem()
        .map_or_else(|| "media".into(), |s| s.to_string_lossy().into_owned());
    let base: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let mut id = base.clone();
    let mut n = 2;
    while project.assets.contains_key(&id) {
        id = format!("{base}_{n}");
        n += 1;
    }
    id
}

/// Chemin d'asset : relatif au dossier du projet quand le fichier s'y trouve (le projet reste
/// déplaçable avec ses médias), absolu sinon.
pub fn asset_path(path: &std::path::Path, project_dir: Option<&std::path::Path>) -> String {
    project_dir
        .and_then(|d| path.strip_prefix(d).ok())
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

/// Média à importer : taille en pixels et durée (`None` : image fixe).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaFacts {
    pub size: (u32, u32),
    pub duration: Option<f64>,
}

/// Ajoute le média `path` aux assets et un calque métrage en haut de la pile, à l'instant `t`
/// (cf. [`place_clip`]). Renvoie l'identifiant de l'asset.
pub fn import_footage(
    project: &mut Project,
    comp_id: &str,
    path: &std::path::Path,
    project_dir: Option<&std::path::Path>,
    media: MediaFacts,
    t: f64,
) -> Option<String> {
    project.comps.get(comp_id)?;
    let id = add_media(project, path, project_dir, media);
    place_clip(project, comp_id, &id, None, t)?;
    Some(id)
}

/// Ajoute le média `path` aux assets (bibliothèque) sans calque. Renvoie son identifiant.
pub fn add_media(
    project: &mut Project,
    path: &std::path::Path,
    project_dir: Option<&std::path::Path>,
    media: MediaFacts,
) -> String {
    let id = asset_id(project, path);
    project.assets.insert(
        id.clone(),
        kinetik_core::Asset {
            path: asset_path(path, project_dir),
            sha256: None,
            size: Some(media.size),
            duration: media.duration,
            ..Default::default()
        },
    );
    id
}

/// Calque métrage de l'asset `id` en haut de la pile, commençant à l'instant `t` de la comp :
/// la partie `range` du média (s), sinon ses points I/O de la bibliothèque, sinon tout le
/// média. Centré, mis à l'échelle pour tenir entier dans la comp, point d'ancrage au centre de
/// l'image. Une image fixe dure jusqu'à la fin de la comp. Renvoie l'indice du calque (0).
pub fn place_clip(
    project: &mut Project,
    comp_id: &str,
    id: &str,
    range: Option<(f64, f64)>,
    t: f64,
) -> Option<usize> {
    let asset = project.assets.get(id)?.clone();
    let comp = project.comps.get_mut(comp_id)?;
    let (w, h) = asset.size.map_or(
        (f64::from(comp.size.0), f64::from(comp.size.1)),
        |(w, h)| (f64::from(w.max(1)), f64::from(h.max(1))),
    );
    let (cw, ch) = (f64::from(comp.size.0), f64::from(comp.size.1));
    let k = round6((cw / w).min(ch / h) * 100.0);
    let name = std::path::Path::new(&asset.path)
        .file_name()
        .map_or_else(|| id.to_owned(), |n| n.to_string_lossy().into_owned());
    let mut layer = Layer::new(name, LayerKind::Footage(id.to_owned()));
    layer.transform.anchor = Property::Static(DVec2::new(w / 2.0, h / 2.0));
    layer.transform.position = Property::Static(DVec2::new(cw / 2.0, ch / 2.0));
    layer.transform.scale = Property::Static(DVec2::new(k, k));
    let tempo = comp.tempo;
    let range = range.or(asset.marks).or(asset.duration.map(|d| (0.0, d)));
    let media_in = range.map_or(0.0, |r| r.0.max(0.0));
    set_comp_time(&mut layer.in_point, &mut layer.in_beats, t, tempo.as_ref());
    set_comp_time(
        &mut layer.start,
        &mut layer.start_beats,
        t - media_in,
        tempo.as_ref(),
    );
    if let Some((a, b)) = range.filter(|r| r.1 > r.0) {
        let out = (t + b - a).min(comp.duration);
        set_comp_time(
            &mut layer.out_point,
            &mut layer.out_beats,
            out,
            tempo.as_ref(),
        );
    }
    Some(insert_layer(comp, layer))
}

/// Active (ou retire) le remappage temporel d'un calque métrage ou précomp (Ctrl+Alt+T,
/// comme AE) : deux keyframes, au début et à la fin du calque, qui reproduisent la vitesse
/// normale. Renvoie vrai s'il est maintenant actif.
pub fn toggle_time_remap(layer: &mut Layer, tempo: Option<&Tempo>, comp_duration: f64) -> bool {
    if layer.time_remap.take().is_some() {
        return false;
    }
    if !matches!(layer.kind, LayerKind::Footage(_) | LayerKind::Comp(_)) {
        return false;
    }
    let a = layer.local_time(layer.in_time(tempo), tempo);
    let b = layer.local_time(layer.out_time(tempo, comp_duration), tempo);
    let mut k0 = Keyframe::at(a, a);
    let mut k1 = Keyframe::at(b, b);
    crate::props::set_key_time(&mut k0, a, tempo);
    crate::props::set_key_time(&mut k1, b, tempo);
    layer.time_remap = Some(Property::Animated(vec![k0, k1]));
    true
}

/// Rampe de vitesse calée sur le temps `beat` (temps de comp) : le clip ralentit jusqu'au
/// temps (presque à l'arrêt dessus), repart en accéléré sur la frappe, puis retrouve sa vitesse
/// une mesure… un temps plus tard, au même point du média qu'à vitesse normale. Les keyframes
/// sont posées en temps musicaux : la rampe reste sur le temps si le BPM change. Active le
/// remappage si besoin, et le mouvement des pixels d'un métrage pour un ralenti fluide.
pub fn velocity_ramp(layer: &mut Layer, beat: f64, tempo: &Tempo, comp_duration: f64) -> bool {
    if layer.time_remap.is_none() && !toggle_time_remap(layer, Some(tempo), comp_duration) {
        return false;
    }
    // Le ralenti d'un métrage est interpolé (06 §5) : pas de saccades.
    if matches!(layer.kind, LayerKind::Footage(_))
        && layer.switches.frame_blend == kinetik_core::FrameBlend::Off
    {
        layer.switches.frame_blend = kinetik_core::FrameBlend::PixelMotion;
    }
    let p = tempo.beat_duration();
    let local = |t: f64, l: &Layer| l.local_time(t, Some(tempo));
    let (la, lt, lb, lc) = (
        local(beat - p, layer),
        local(beat, layer),
        local(beat + p / 2.0, layer),
        local(beat + p, layer),
    );
    let sa = kinetik_anim::content_time(layer, la, Some(tempo));
    let Some(Property::Animated(keys)) = layer.time_remap.as_mut() else {
        return false;
    };
    // Les clés de la plage de la rampe sont remplacées.
    keys.retain(|k| {
        let t = k.time(Some(tempo));
        t < la - 1e-6 || t > lc + 1e-6
    });
    let key = |t: f64, v: f64, ease_out: Option<EasingFn>| {
        let mut k = Keyframe::at(t, v);
        crate::props::set_key_time(&mut k, t, Some(tempo));
        if let Some(e) = ease_out {
            k.ease_out = Ease::Named(e);
        }
        k
    };
    // Ralenti (0,35 temps de média sur le temps qui précède), frappe en accéléré (1,15 temps
    // de média sur le demi-temps qui suit), puis vitesse normale : à `lc`, le média est au
    // même point qu'à vitesse constante (`sa` + 2 temps).
    keys.push(key(la, sa, Some(EasingFn::OutCubic)));
    keys.push(key(lt, sa + 0.35 * p, Some(EasingFn::OutExpo)));
    keys.push(key(lb, sa + 1.5 * p, None));
    keys.push(key(lc, sa + 2.0 * p, None));
    keys.sort_by(|x, y| x.time(Some(tempo)).total_cmp(&y.time(Some(tempo))));
    true
}

/// Expressions de la secousse caméra (calque nul) : sur chaque temps, un à-coup aléatoire
/// (position, rotation, zoom) qui s'amortit ; réglages par les curseurs du calque.
const SHAKE_POSITION: &str = "var k = onBeat(effect(\"Amorti\")(\"Slider\")); \
var b = Math.floor(beat); var a = effect(\"Amplitude\")(\"Slider\") * k; \
[value[0] + a*noise(time*30 + b*13.1), value[1] + a*noise(time*30 + 71.7 + b*7.3)]";
const SHAKE_ROTATION: &str = "value + effect(\"Rotation\")(\"Slider\") \
* onBeat(effect(\"Amorti\")(\"Slider\")) * noise(time*25 + 191 + Math.floor(beat)*3.7)";
const SHAKE_SCALE: &str = "var z = 1 + effect(\"Zoom\")(\"Slider\")/100 \
* onBeat(effect(\"Amorti\")(\"Slider\")); [value[0]*z, value[1]*z]";

/// Secousse de caméra calée sur les temps : un calque nul au centre de la comp, parent des
/// calques `targets` sans parent (tous les calques sans parent si vide), porte les expressions
/// de la secousse. À l'arrêt il est neutre : les calques ne bougent pas. Renvoie l'indice du
/// nul.
pub fn beat_shake(comp: &mut Composition, targets: &[usize]) -> usize {
    let (w, h) = (f64::from(comp.size.0), f64::from(comp.size.1));
    let id = comp.next_layer_id();
    let ids: Vec<kinetik_core::LayerId> = comp
        .layers
        .iter()
        .enumerate()
        .filter(|(i, l)| {
            (targets.is_empty() || targets.contains(i))
                && l.parent.is_none()
                && !matches!(l.kind, LayerKind::Camera(_) | LayerKind::Audio(_))
        })
        .filter_map(|(_, l)| l.id)
        .collect();
    for l in &mut comp.layers {
        if l.id.is_some_and(|i| ids.contains(&i)) {
            l.parent = Some(id);
        }
    }
    let mut null = Layer::new("Secousse caméra", LayerKind::Null);
    null.id = Some(id);
    null.transform.anchor = Property::Static(DVec2::new(w / 2.0, h / 2.0));
    null.transform.position = Property::Static(DVec2::new(w / 2.0, h / 2.0));
    for (name, v) in [
        ("Amplitude", 24.0),
        ("Rotation", 1.5),
        ("Zoom", 3.0),
        ("Amorti", 8.0),
    ] {
        null.effects.push(kinetik_core::Effect::SliderControl {
            name: name.into(),
            value: Property::Static(v),
        });
    }
    for (path, code) in [
        ("transform.position", SHAKE_POSITION),
        ("transform.rotation", SHAKE_ROTATION),
        ("transform.scale", SHAKE_SCALE),
    ] {
        null.expressions.insert(path.into(), code.into());
    }
    insert_layer(comp, null)
}

/// Préréglages de particules : (nom affiché, identifiant).
pub const PARTICLE_PRESETS: [(&str, &str); 5] = [
    ("Étincelles", "sparks"),
    ("Pétales qui tombent", "petals"),
    ("Cœurs sur la grosse caisse", "hearts"),
    ("Éclats sur les mesures", "shards"),
    ("Étincelles depuis le calque sélectionné", "from_layer"),
];

/// Calque de particules du préréglage `ident` ; `source` : calque émetteur (« from_layer »).
pub fn particle_layer(
    comp: &Composition,
    ident: &str,
    source: Option<kinetik_core::LayerId>,
) -> Layer {
    use kinetik_core::{Bursts, Emitter, HitKind, ParticleLayer, ParticleShape};
    let (w, h) = (f64::from(comp.size.0), f64::from(comp.size.1));
    let center = DVec2::new(w / 2.0, h / 2.0);
    let hex = |c: &str| Color::from_hex(c).unwrap_or(Color::WHITE);
    let scale = w.min(h) / 1080.0;
    let base = ParticleLayer {
        seed: comp.layers.len() as u32 * 7 + 1,
        ..ParticleLayer::default()
    };
    let (name, p) = match ident {
        "petals" => (
            "Pétales",
            ParticleLayer {
                shape: ParticleShape::Petal,
                colors: vec![hex("#FFB7D0"), hex("#FF8FB8"), hex("#FFE3EE")],
                emitter: Emitter::Rect {
                    center: DVec2::new(w / 2.0, -40.0 * scale),
                    size: DVec2::new(w * 1.2, 10.0),
                },
                rate: Property::Static(14.0),
                lifetime: 7.0,
                lifetime_var: 0.3,
                speed: 80.0 * scale,
                direction: 180.0,
                spread: 70.0,
                size: 30.0 * scale,
                gravity: DVec2::new(20.0, 50.0) * scale,
                drag: 0.4,
                turbulence: 90.0 * scale,
                turbulence_scale: 260.0 * scale,
                spin: 90.0,
                shrink: false,
                ..base
            },
        ),
        "hearts" => (
            "Cœurs",
            ParticleLayer {
                shape: ParticleShape::Heart,
                colors: vec![hex("#FF3B6B"), hex("#FF8FB8"), hex("#FFFFFF")],
                emitter: Emitter::Point(center),
                rate: Property::Static(0.0),
                bursts: if comp.hit_times(HitKind::Kick).is_empty() {
                    Bursts::Beats {
                        every: 1.0,
                        count: 18,
                    }
                } else {
                    Bursts::Hits {
                        kind: HitKind::Kick,
                        count: 18,
                    }
                },
                lifetime: 1.2,
                speed: 900.0 * scale,
                drag: 2.5,
                size: 46.0 * scale,
                gravity: DVec2::new(0.0, 300.0) * scale,
                spin: 120.0,
                ..base
            },
        ),
        "shards" => (
            "Éclats",
            ParticleLayer {
                shape: ParticleShape::Shard,
                colors: vec![hex("#FFFFFF"), hex("#9FE8FF"), hex("#5AA0FF")],
                emitter: Emitter::Point(center),
                rate: Property::Static(0.0),
                bursts: Bursts::Beats {
                    every: 4.0,
                    count: 50,
                },
                lifetime: 1.0,
                speed: 1400.0 * scale,
                drag: 3.0,
                size: 40.0 * scale,
                spin: 720.0,
                ..base
            },
        ),
        "from_layer" => (
            "Étincelles du calque",
            ParticleLayer {
                shape: ParticleShape::Spark,
                colors: vec![hex("#FFE08A"), hex("#FFFFFF")],
                emitter: source.map_or(Emitter::Point(center), Emitter::Layer),
                rate: Property::Static(300.0),
                lifetime: 0.7,
                speed: 220.0 * scale,
                size: 10.0 * scale,
                gravity: DVec2::new(0.0, 500.0) * scale,
                ..base
            },
        ),
        _ => (
            "Étincelles",
            ParticleLayer {
                shape: ParticleShape::Spark,
                colors: vec![hex("#FFE08A"), hex("#FFB347"), hex("#FFFFFF")],
                emitter: Emitter::Point(center),
                rate: Property::Static(120.0),
                lifetime: 0.9,
                speed: 700.0 * scale,
                size: 14.0 * scale,
                gravity: DVec2::new(0.0, 900.0) * scale,
                drag: 0.6,
                ..base
            },
        ),
    };
    Layer::new(name, LayerKind::Particles(Box::new(p)))
}

/// Plage du média (s) affichée par le calque métrage `layer` : du début à la fin du calque,
/// en temps de calque (= temps du média), calée sur les images à `fps`.
pub fn footage_range(
    layer: &Layer,
    tempo: Option<&Tempo>,
    comp_duration: f64,
    fps: f64,
) -> (f64, f64) {
    let a = layer.local_time(layer.in_time(tempo), tempo).max(0.0);
    let b = layer
        .local_time(layer.out_time(tempo, comp_duration), tempo)
        .max(a);
    let fps = fps.max(1.0);
    ((a * fps).floor() / fps, (b * fps).ceil() / fps)
}

/// Détourage prêt : ajoute l'asset du masque `mask_path` et, au-dessus du calque métrage `i`,
/// une copie détourée (cache de luminance du masque, juste au-dessus d'elle) — un texte posé
/// entre la copie et l'original passe derrière le personnage. Le masque commence à l'instant
/// `media_start` du média. Renvoie l'indice de la copie.
pub fn add_cutout(
    project: &mut Project,
    comp_id: &str,
    i: usize,
    mask_path: &std::path::Path,
    project_dir: Option<&std::path::Path>,
    media_start: f64,
) -> Option<usize> {
    let original = project.comps.get(comp_id)?.layers.get(i)?.clone();
    let LayerKind::Footage(source) = &original.kind else {
        return None;
    };
    let size = project.assets.get(source).and_then(|a| a.size);
    let id = asset_id(project, mask_path);
    project.assets.insert(
        id.clone(),
        kinetik_core::Asset {
            path: asset_path(mask_path, project_dir),
            sha256: None,
            size,
            ..Default::default()
        },
    );
    let comp = project.comps.get_mut(comp_id)?;
    let tempo = comp.tempo;
    let mut cutout = original.clone();
    cutout.roto.clear();
    cutout.id = Some(comp.next_layer_id());
    cutout.name = format!("{} détouré", original.name);
    cutout.matte = Some(kinetik_core::TrackMatte {
        mode: kinetik_core::MatteMode::Luma,
        layer: None,
    });
    let mut matte = original.clone();
    matte.kind = LayerKind::Footage(id);
    matte.name = format!("Masque — {}", original.name);
    matte.effects.clear();
    matte.roto.clear();
    matte.matte = None;
    matte.expressions.clear();
    // Temps 0 du masque = instant `media_start` du média.
    let start = original.start_time(tempo.as_ref()) + media_start;
    set_comp_time(
        &mut matte.start,
        &mut matte.start_beats,
        start,
        tempo.as_ref(),
    );
    comp.layers.insert(i, cutout);
    matte.id = Some(comp.next_layer_id());
    comp.layers.insert(i, matte);
    Some(i + 1)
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

/// Calque d'effets (Ctrl+Alt+Y, comme AE) : ses effets s'appliquent à tout ce qui est dessous.
pub fn adjustment_layer() -> Layer {
    Layer::new("Calque d'effets", LayerKind::Adjustment)
}

/// Effets proposés dans le menu Effet : (nom affiché, effet par défaut en RON).
pub const EFFECTS: [(&str, &str); 19] = [
    ("Flou gaussien", "GaussianBlur(blurriness: 10.0)"),
    ("Flou directionnel", "DirectionalBlur(length: 20.0)"),
    ("Lueur", "Glow()"),
    ("Deep Glow", "DeepGlow()"),
    ("Aberration chromatique", "ChromaticAberration()"),
    ("Ombre portée", "DropShadow(distance: 12.0, softness: 10.0)"),
    ("Remplir", "Fill(color: \"#FF7300\")"),
    ("Teinte", "Tint()"),
    ("Niveaux", "Levels()"),
    (
        "Courbes",
        "Curves(rgb: [(0.0, 0.0), (0.25, 0.2), (0.75, 0.8), (1.0, 1.0)])",
    ),
    ("Exposition", "Exposure()"),
    ("Teinte/Saturation", "HueSaturation()"),
    ("Luminosité et contraste", "BrightnessContrast()"),
    (
        "Dégradé",
        "GradientRamp(start: (0.0, 0.0), end: (0.0, 500.0))",
    ),
    ("Déplacement turbulent", "TurbulentDisplace()"),
    ("Écho", "Echo(count: 3.0, decay: 0.6)"),
    ("Balayage linéaire", "LinearWipe(completion: 0.0)"),
    (
        "Balayage radial",
        "RadialWipe(completion: 0.0, center: (0.0, 0.0))",
    ),
    (
        "Glissière (contrôle d'expression)",
        "SliderControl(name: \"Glissière\", value: 0.0)",
    ),
];

/// Effet par défaut décrit en RON (cf. [`EFFECTS`]).
pub fn new_effect(ron_src: &str) -> Option<kinetik_core::Effect> {
    ron::from_str(ron_src).ok()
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

/// Découpage du texte de « Mots sur le tempo ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Split {
    /// Un calque par mot (japonais : groupes de deux caractères).
    #[default]
    Word,
    /// Un calque par ligne.
    Line,
}

/// Réglages de « Mots sur le tempo » : le texte apparaît morceau par morceau, un morceau tous
/// les `step_beats` temps à partir du premier temps qui suit `start`.
#[derive(Debug, Clone, PartialEq)]
pub struct WordsOnBeats {
    pub text: String,
    pub split: Split,
    /// Temps de comp du début (calé sur le temps suivant si la comp a un tempo).
    pub start: f64,
    /// Durée de chaque morceau, en temps (1 = une noire).
    pub step_beats: f64,
    /// Preset appliqué à chaque morceau (identifiant de [`PRESETS`]).
    pub preset: Option<&'static str>,
    pub size: f64,
    pub color: Color,
    /// Couleur et taille ×1,25 des morceaux qui tombent sur le premier temps d'une mesure.
    pub accent: Option<Color>,
    /// Template (`kinetik_templates::style`) : polices, encre, accent et animations du mot
    /// héros (premier temps de la mesure) et des mots de soutien, à la place de `preset`,
    /// `color` et `accent`.
    pub template: Option<&'static str>,
}

/// Morceaux de texte de « Mots sur le tempo ».
pub fn split_text(text: &str, split: Split) -> Vec<String> {
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    match split {
        Split::Line => lines.map(str::to_owned).collect(),
        Split::Word => lines.flat_map(kinetik_templates::words).collect(),
    }
}

/// Calques de « Mots sur le tempo » (le premier morceau en dernier : il sera sous les suivants
/// une fois insérés en haut de la pile). Sans tempo, 120 BPM et des temps en secondes.
pub fn words_on_beats(comp: &Composition, opts: &WordsOnBeats) -> Vec<Layer> {
    let tempo = comp.tempo;
    let grid = tempo.unwrap_or_else(|| Tempo::new(120.0, 0.0, 4));
    let step = opts.step_beats.max(1.0 / 16.0);
    let first = grid.secs_to_beats(opts.start - 1e-6).ceil();
    let pieces = split_text(&opts.text, opts.split);
    let n = pieces.len();
    let mut out = Vec::with_capacity(n);
    for (k, piece) in pieces.into_iter().enumerate() {
        let b0 = first + step * k as f64;
        // Le dernier morceau reste deux fois plus longtemps.
        let b1 = b0 + if k + 1 == n { 2.0 * step } else { step };
        let (t0, t1) = (grid.beats_to_secs(b0), grid.beats_to_secs(b1));
        let mut l = text_layer(comp, &piece);
        let downbeat = (b0.rem_euclid(f64::from(grid.beats_per_bar.max(1)))).abs() < 1e-6;
        let style = opts.template.and_then(kinetik_templates::style::find);
        if let LayerKind::Text(t) = &mut l.kind {
            match &style {
                Some(st) => {
                    let font = if downbeat { st.hero } else { st.support };
                    let jp = kinetik_templates::is_cjk(&piece);
                    t.font = (if jp { font.jp } else { font.latin }).to_owned();
                    t.weight = font.weight;
                    let ink = if downbeat { st.accents[0] } else { st.ink };
                    t.fill = Some(Property::Static(Color::from_hex(ink).unwrap_or(opts.color)));
                    t.size = Property::Static(opts.size * if downbeat { 1.25 } else { 0.85 });
                    let src = if downbeat {
                        st.hero_preset
                    } else {
                        st.support_presets[k % 2]
                    };
                    if let Some(a) = kinetik_templates::preset(src, 0.0) {
                        t.animators.push(a);
                    }
                }
                None => {
                    let accent = opts.accent.filter(|_| downbeat);
                    t.size =
                        Property::Static(opts.size * if accent.is_some() { 1.25 } else { 1.0 });
                    t.fill = Some(Property::Static(accent.unwrap_or(opts.color)));
                }
            }
        }
        set_comp_time(&mut l.in_point, &mut l.in_beats, t0, tempo.as_ref());
        set_comp_time(&mut l.out_point, &mut l.out_beats, t1, tempo.as_ref());
        set_comp_time(&mut l.start, &mut l.start_beats, t0, tempo.as_ref());
        if style.is_none()
            && let Some(p) = opts.preset.and_then(|id| preset(id, 0.0, tempo.as_ref()))
        {
            apply_preset(&mut l, p);
        }
        out.push(l);
    }
    out.reverse();
    out
}

/// Assistant « Séquencer les calques » d'AE, calé sur le tempo : le k-ième calque de `indices`
/// commence `k × step_beats` temps après `start` (calé sur un temps), sa durée est gardée.
pub fn sequence_layers(comp: &mut Composition, indices: &[usize], start: f64, step_beats: f64) {
    let tempo = comp.tempo;
    let grid = tempo.unwrap_or_else(|| Tempo::new(120.0, 0.0, 4));
    let first = grid.secs_to_beats(start - 1e-6).ceil();
    let dur = comp.duration;
    for (k, &i) in indices.iter().enumerate() {
        let t = grid.beats_to_secs(first + step_beats * k as f64);
        if let Some(l) = comp.layers.get_mut(i) {
            move_in_to(l, t, tempo.as_ref(), dur);
        }
    }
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
    fn words_land_on_beats() {
        let mut c = comp();
        c.tempo = Some(Tempo::new(120.0, 0.25, 4));
        let opts = WordsOnBeats {
            text: "NIGHT DANCER\n今夜すべて".into(),
            split: Split::Word,
            start: 0.3,
            step_beats: 1.0,
            preset: Some("Pop"),
            size: 140.0,
            color: Color::WHITE,
            accent: Some(Color::from_srgb8(0xFF, 0x73, 0x00, 255)),
            template: None,
        };
        let layers = words_on_beats(&c, &opts);
        // NIGHT, DANCER, 今夜, すべて ; le premier morceau est au fond.
        assert_eq!(layers.len(), 4);
        let first = layers.last().unwrap();
        assert_eq!(first.name, "NIGHT");
        let tempo = c.tempo.as_ref();
        // Premier temps après 0,3 s : 0,75 s (temps 1 avec le décalage de 0,25 s).
        assert!((first.in_time(tempo) - 0.75).abs() < 1e-9);
        assert!((first.out_time(tempo, 10.0) - 1.25).abs() < 1e-9);
        assert_eq!(first.in_beats, Some(1.0));
        let last = &layers[0];
        assert_eq!(last.name, "すべて");
        assert!((last.in_time(tempo) - 2.25).abs() < 1e-9);
        assert!((last.out_time(tempo, 10.0) - 3.25).abs() < 1e-9);
        let LayerKind::Text(t) = &first.kind else {
            panic!()
        };
        assert_eq!(t.animators.len(), 1);
        // « すべて » tombe sur le temps 4 (début de mesure) : accentué.
        let LayerKind::Text(t) = &last.kind else {
            panic!()
        };
        assert_eq!(t.size, Property::Static(175.0));
        assert_eq!(split_text("a b\n\nc d", Split::Line), vec!["a b", "c d"]);

        // Template : polices du mot héros (temps fort) et de soutien, japonais compris.
        let styled = words_on_beats(
            &c,
            &WordsOnBeats {
                template: Some("editorial-night"),
                ..opts
            },
        );
        let fonts: Vec<(String, usize)> = styled
            .iter()
            .rev()
            .map(|l| match &l.kind {
                LayerKind::Text(t) => (t.font.clone(), t.animators.len()),
                _ => panic!(),
            })
            .collect();
        assert_eq!(
            fonts,
            vec![
                ("Bodoni Moda".to_owned(), 1),
                ("Bodoni Moda".to_owned(), 1),
                ("Shippori Mincho".to_owned(), 1),
                ("Dela Gothic One".to_owned(), 1),
            ]
        );
    }

    #[test]
    fn every_menu_effect_parses_and_is_editable() {
        let mut l = adjustment_layer();
        for (label, src) in EFFECTS {
            let e = new_effect(src).unwrap_or_else(|| panic!("{label} : {src}"));
            l.effects.push(e);
        }
        // Chaque paramètre listé est lisible et modifiable (timeline, keyframes).
        let ids = crate::props::prop_ids(&l);
        let effect_ids: Vec<_> = ids
            .iter()
            .filter(|id| matches!(id, PropId::Effect { .. }))
            .collect();
        assert!(effect_ids.len() >= 20, "{}", effect_ids.len());
        for id in effect_ids {
            let p = prop_mut(&mut l, id).unwrap_or_else(|| panic!("{id:?}"));
            let v = p.components_at(0.0, None);
            p.set_components(0.0, &v, None);
        }
    }

    #[test]
    fn velocity_ramp_stays_on_the_beat() {
        let mut p = Project::default();
        let mut c = comp();
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        p.comps.insert("main".into(), c);
        let media = MediaFacts {
            size: (1920, 1080),
            duration: Some(8.0),
        };
        import_footage(
            &mut p,
            "main",
            std::path::Path::new("/c/a.mp4"),
            None,
            media,
            0.0,
        )
        .unwrap();
        let c = p.comps.get_mut("main").unwrap();
        let tempo = c.tempo.unwrap();
        let l = &mut c.layers[0];
        assert!(toggle_time_remap(l, Some(&tempo), 10.0));
        // Vitesse normale.
        assert!((kinetik_anim::content_time(l, 3.0, Some(&tempo)) - 3.0).abs() < 1e-9);
        // Rampe sur le temps de 2 s (temps 4).
        assert!(velocity_ramp(l, 2.0, &tempo, 10.0));
        assert_eq!(
            l.switches.frame_blend,
            kinetik_core::FrameBlend::PixelMotion
        );
        let ct = |l: &Layer, t: f64| kinetik_anim::content_time(l, t, Some(&tempo));
        assert!((ct(l, 1.5) - 1.5).abs() < 1e-9);
        assert!((ct(l, 2.0) - 1.675).abs() < 1e-9, "{}", ct(l, 2.0));
        assert!((ct(l, 2.5) - 2.5).abs() < 1e-9);
        assert!((ct(l, 4.0) - 4.0).abs() < 1e-9);
        // Ralenti juste avant le temps, accéléré juste après.
        let speed = |t: f64| (ct(l, t + 0.01) - ct(l, t - 0.01)) / 0.02;
        assert!(speed(1.95) < 0.2, "{}", speed(1.95));
        assert!(speed(2.05) > 2.0, "{}", speed(2.05));
        // Clés en beats : à 60 BPM, la frappe suit le temps 4 (4 s).
        let keys = match &l.time_remap {
            Some(Property::Animated(k)) => k.clone(),
            _ => panic!(),
        };
        assert!(keys.iter().all(|k| k.t_beats.is_some()));
        let slow = Tempo::new(60.0, 0.0, 4);
        let frappe = keys.iter().find(|k| (k.v - 1.675).abs() < 1e-9).unwrap();
        assert!((frappe.time(Some(&slow)) - 4.0).abs() < 1e-9);
        // Désactivation.
        assert!(!toggle_time_remap(l, Some(&tempo), 10.0));
        assert!(l.time_remap.is_none());
    }

    #[test]
    fn beat_shake_parents_free_layers_to_a_neutral_null() {
        let mut c = comp();
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        let a = insert_layer(&mut c, Layer::new("a", LayerKind::Null));
        let _ = a;
        insert_layer(&mut c, Layer::new("b", LayerKind::Null));
        let b_id = c.layers[0].id;
        c.layers[1].parent = b_id;
        let n = beat_shake(&mut c, &[]);
        assert_eq!(n, 0);
        let null_id = c.layers[0].id;
        // « b » (sans parent) est rattaché au nul ; « a » garde son parent.
        assert_eq!(c.layers[1].parent, null_id);
        assert_eq!(c.layers[2].parent, b_id);
        // Nul neutre au repos : ancre = position, échelle 100 %.
        let t = kinetik_anim::evaluate_transform(&c.layers[0].transform, 0.0, None);
        assert_eq!(t.anchor, t.position);
        assert_eq!(c.layers[0].expressions.len(), 3);
        assert_eq!(c.layers[0].effects.len(), 4);
    }

    #[test]
    fn particle_presets_are_complete() {
        let c = comp();
        for (_, ident) in PARTICLE_PRESETS {
            let l = particle_layer(&c, ident, Some(kinetik_core::LayerId(4)));
            assert!(matches!(l.kind, LayerKind::Particles(_)), "{ident}");
        }
        let l = particle_layer(&c, "from_layer", Some(kinetik_core::LayerId(4)));
        let LayerKind::Particles(p) = l.kind else {
            panic!()
        };
        assert_eq!(
            p.emitter,
            kinetik_core::Emitter::Layer(kinetik_core::LayerId(4))
        );
    }

    #[test]
    fn clips_are_placed_from_their_marks() {
        let mut p = Project::default();
        p.comps.insert("main".into(), comp());
        let media = MediaFacts {
            size: (1920, 1080),
            duration: Some(6.0),
        };
        let id = add_media(&mut p, std::path::Path::new("/c/plan.mp4"), None, media);
        assert_eq!(p.assets[&id].duration, Some(6.0));
        assert!(p.comps["main"].layers.is_empty());
        // Points I/O de la bibliothèque : 1,5 → 2,5 s du média, posé à 4 s de la comp.
        p.assets.get_mut(&id).unwrap().marks = Some((1.5, 2.5));
        place_clip(&mut p, "main", &id, None, 4.0).unwrap();
        let l = &p.comps["main"].layers[0];
        assert!((l.in_time(None) - 4.0).abs() < 1e-9);
        assert!((l.out_time(None, 10.0) - 5.0).abs() < 1e-9);
        // Temps de calque à l'entrée = 1,5 s du média.
        assert!((l.local_time(4.0, None) - 1.5).abs() < 1e-9);
        // Plage explicite prioritaire.
        place_clip(&mut p, "main", &id, Some((0.0, 1.0)), 0.0).unwrap();
        assert!((p.comps["main"].layers[0].out_time(None, 10.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn cutout_sits_above_with_its_matte() {
        let mut p = Project::default();
        p.comps.insert("main".into(), comp());
        let media = MediaFacts {
            size: (1920, 1080),
            duration: Some(8.0),
        };
        import_footage(
            &mut p,
            "main",
            std::path::Path::new("/c/marin.mp4"),
            None,
            media,
            2.0,
        )
        .unwrap();
        {
            // Plan coupé : il commence 1 s après le début du clip.
            let l = &mut p.comps.get_mut("main").unwrap().layers[0];
            trim_in(l, 3.0, None);
            trim_out(l, 5.0, None);
        }
        let l = p.comps["main"].layers[0].clone();
        assert_eq!(footage_range(&l, None, 10.0, 24.0), (1.0, 3.0));
        let k = add_cutout(
            &mut p,
            "main",
            0,
            std::path::Path::new("/c/marin-masque.mkv"),
            None,
            1.0,
        )
        .unwrap();
        let c = &p.comps["main"];
        assert_eq!(k, 1);
        assert_eq!(c.layers.len(), 3);
        assert_eq!(c.layers[0].name, "Masque — marin.mp4");
        assert_eq!(c.layers[1].name, "marin.mp4 détouré");
        assert_eq!(c.layers[2].name, "marin.mp4");
        assert!(matches!(c.layers[1].matte, Some(m) if m.layer.is_none()));
        // Le masque commence à 1 s du média : temps 0 du masque = comp 3 s.
        assert!((c.layers[0].start_time(None) - 3.0).abs() < 1e-9);
        assert_eq!(p.assets["marin_masque"].size, Some((1920, 1080)));
        let ids: std::collections::BTreeSet<_> = c.layers.iter().map(|l| l.id).collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn footage_fits_the_comp() {
        let mut p = Project::default();
        let mut c = comp();
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        p.comps.insert("main".into(), c);
        let dir = std::path::Path::new("/projets/edit");
        let media = MediaFacts {
            size: (1280, 720),
            duration: Some(3.0),
        };
        let id = import_footage(
            &mut p,
            "main",
            std::path::Path::new("/projets/edit/clips/Plan 12.mp4"),
            Some(dir),
            media,
            1.0,
        )
        .unwrap();
        assert_eq!(id, "plan_12");
        assert_eq!(p.assets[&id].path, "clips/Plan 12.mp4");
        assert_eq!(p.assets[&id].size, Some((1280, 720)));
        let c = &p.comps["main"];
        let l = &c.layers[0];
        assert_eq!(l.name, "Plan 12.mp4");
        // 1280×720 dans 1920×1080 : ×150, centré.
        assert_eq!(
            l.transform.scale,
            Property::Static(DVec2::new(150.0, 150.0))
        );
        assert_eq!(
            l.transform.anchor,
            Property::Static(DVec2::new(640.0, 360.0))
        );
        let tempo = c.tempo.as_ref();
        assert_eq!(
            (l.in_beats, l.start_beats, l.out_beats),
            (Some(2.0), Some(2.0), Some(8.0))
        );
        assert!((l.out_time(tempo, c.duration) - 4.0).abs() < 1e-9);
        // Même nom : identifiant libre ; une image fixe va jusqu'à la fin de la comp.
        let still = MediaFacts {
            size: (1080, 1920),
            duration: None,
        };
        let id2 = import_footage(
            &mut p,
            "main",
            std::path::Path::new("/ailleurs/Plan 12.png"),
            Some(dir),
            still,
            0.0,
        )
        .unwrap();
        assert_eq!(id2, "plan_12_2");
        assert_eq!(p.assets[&id2].path, "/ailleurs/Plan 12.png");
        let l = &p.comps["main"].layers[0];
        assert!((l.out_time(None, 10.0) - 10.0).abs() < 1e-9);
        let k = 1080.0 / 1920.0 * 100.0;
        assert_eq!(l.transform.scale, Property::Static(DVec2::new(k, k)));
    }

    #[test]
    fn sequence_layers_on_beats() {
        let mut c = comp();
        c.tempo = Some(Tempo::new(120.0, 0.0, 4));
        for _ in 0..3 {
            insert_layer(&mut c, solid_layer(Color::BLACK));
        }
        sequence_layers(&mut c, &[2, 1, 0], 0.1, 2.0);
        let tempo = c.tempo;
        let ins: Vec<f64> = c.layers.iter().map(|l| l.in_time(tempo.as_ref())).collect();
        assert_eq!(ins, vec![2.5, 1.5, 0.5]);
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
