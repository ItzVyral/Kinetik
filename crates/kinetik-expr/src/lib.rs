//! Expressions JavaScript (QuickJS) : API compatible After Effects, plus `beat`, `onBeat()`,
//! `audio.amp()` et `stagger()` (`docs/after-effects/07-expressions.md`).
//!
//! Le code est réécrit (opérateurs sur tableaux, [`rewrite`]) puis évalué dans un contexte
//! QuickJS sans accès aux fichiers ni au réseau, borné en mémoire et en temps. La dernière
//! valeur du code est le résultat (comme AE). Les natives lisent un instantané de la comp
//! ([`Scope`]) : les propriétés des autres calques sont lues **avant** leurs propres
//! expressions.

pub mod rewrite;

use kinetik_anim::value_at;
use kinetik_core::{Composition, Effect, Layer, Property, Tempo};
use rquickjs::{Context, Ctx, Function, Object, Runtime, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Temps maximal d'une évaluation.
const TIME_LIMIT: Duration = Duration::from_millis(200);
/// Mémoire maximale du moteur.
const MEMORY_LIMIT: usize = 64 << 20;

/// Valeur d'une propriété : nombre ou vecteur.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprValue {
    Num(f64),
    Vec(Vec<f64>),
}

impl ExprValue {
    pub fn num(&self) -> f64 {
        match self {
            ExprValue::Num(x) => *x,
            ExprValue::Vec(v) => v.first().copied().unwrap_or(0.0),
        }
    }

    /// Composante `i` (un nombre vaut pour toutes).
    pub fn at(&self, i: usize) -> f64 {
        match self {
            ExprValue::Num(x) => *x,
            ExprValue::Vec(v) => v.get(i).copied().unwrap_or(0.0),
        }
    }
}

/// Enveloppes audio par bande, normalisées dans [0, 1] (`audio.amp()`).
#[derive(Debug, Clone, Default)]
pub struct AudioEnvelopes {
    /// Pas des enveloppes (s).
    pub hop: f64,
    /// Temps du fichier au temps 0 de la comp (s).
    pub start: f64,
    pub low: Vec<f32>,
    pub mid: Vec<f32>,
    pub wide: Vec<f32>,
}

impl AudioEnvelopes {
    /// Enveloppes brutes, normalisées chacune par son maximum.
    pub fn new(hop: f64, start: f64, low: &[f32], mid: &[f32], wide: &[f32]) -> Self {
        let norm = |e: &[f32]| {
            let m = e.iter().copied().fold(0.0f32, f32::max);
            e.iter()
                .map(|x| if m > 0.0 { x / m } else { 0.0 })
                .collect()
        };
        Self {
            hop,
            start,
            low: norm(low),
            mid: norm(mid),
            wide: norm(wide),
        }
    }

    /// Amplitude de la bande `band` (`low`, `mid`/`high`, sinon large bande) au temps de comp `t`.
    pub fn amp(&self, band: &str, t: f64) -> f64 {
        let e = match band {
            "low" | "bass" => &self.low,
            "mid" | "high" | "treble" => &self.mid,
            _ => &self.wide,
        };
        let x = (t + self.start) / self.hop.max(1e-9) - 0.5;
        if x < 0.0 || e.is_empty() {
            return 0.0;
        }
        let i = x.floor() as usize;
        let f = x - i as f64;
        let a = e.get(i).copied().map_or(0.0, f64::from);
        let b = e.get(i + 1).copied().map_or(0.0, f64::from);
        a + (b - a) * f
    }
}

/// Contexte d'une évaluation : instantané de la comp, calque et propriété, temps de comp.
#[derive(Debug, Clone)]
pub struct Scope {
    pub comp: Arc<Composition>,
    pub layer: usize,
    pub path: String,
    pub time: f64,
    pub audio: Option<Arc<AudioEnvelopes>>,
}

/// Valeur de la propriété `path` d'un calque au temps **local** `t` (avant expression).
pub fn property_value(
    layer: &Layer,
    path: &str,
    t: f64,
    tempo: Option<&Tempo>,
) -> Option<ExprValue> {
    let tr = &layer.transform;
    let v2 = |p: &Property<glam::DVec2>| {
        let v = value_at(p, t, tempo);
        ExprValue::Vec(vec![v.x, v.y])
    };
    let f = |p: &Property<f64>| ExprValue::Num(value_at(p, t, tempo));
    Some(match path {
        "transform.position" => v2(&tr.position),
        "transform.anchor" => v2(&tr.anchor),
        "transform.scale" => v2(&tr.scale),
        "transform.rotation" => f(&tr.rotation),
        "transform.opacity" => f(&tr.opacity),
        "transform.position_z" => f(&tr.position_z),
        "transform.rotation_x" => f(&tr.rotation_x),
        "transform.rotation_y" => f(&tr.rotation_y),
        "transform.orientation" => {
            let v = value_at(&tr.orientation, t, tempo);
            ExprValue::Vec(vec![v.x, v.y, v.z])
        }
        _ => return None,
    })
}

/// Keyframes de la propriété `path` d'un calque : (temps de comp, valeur).
fn property_keys(layer: &Layer, path: &str, tempo: Option<&Tempo>) -> Vec<(f64, ExprValue)> {
    let tr = &layer.transform;
    let times: Vec<f64> = match path {
        "transform.position" | "transform.anchor" | "transform.scale" => {
            let p = match path {
                "transform.position" => &tr.position,
                "transform.anchor" => &tr.anchor,
                _ => &tr.scale,
            };
            match p {
                Property::Animated(ks) => ks.iter().map(|k| k.time(tempo)).collect(),
                Property::Static(_) => Vec::new(),
            }
        }
        "transform.orientation" => match &tr.orientation {
            Property::Animated(ks) => ks.iter().map(|k| k.time(tempo)).collect(),
            Property::Static(_) => Vec::new(),
        },
        _ => {
            let p = match path {
                "transform.rotation" => &tr.rotation,
                "transform.opacity" => &tr.opacity,
                "transform.position_z" => &tr.position_z,
                "transform.rotation_x" => &tr.rotation_x,
                "transform.rotation_y" => &tr.rotation_y,
                _ => return Vec::new(),
            };
            match p {
                Property::Animated(ks) => ks.iter().map(|k| k.time(tempo)).collect(),
                Property::Static(_) => Vec::new(),
            }
        }
    };
    times
        .into_iter()
        .filter_map(|lt| {
            property_value(layer, path, lt, tempo).map(|v| (layer.comp_time(lt, tempo), v))
        })
        .collect()
}

fn to_js<'js>(ctx: &Ctx<'js>, v: &ExprValue) -> rquickjs::Result<Value<'js>> {
    use rquickjs::IntoJs;
    match v {
        ExprValue::Num(x) => x.into_js(ctx),
        ExprValue::Vec(v) => v.clone().into_js(ctx),
    }
}

fn from_js(v: &Value<'_>) -> Option<ExprValue> {
    if let Some(x) = v.as_number() {
        return Some(ExprValue::Num(x));
    }
    if let Some(b) = v.as_bool() {
        return Some(ExprValue::Num(if b { 1.0 } else { 0.0 }));
    }
    if let Some(a) = v.as_array() {
        let mut out = Vec::with_capacity(a.len());
        for x in a.iter::<Value>() {
            out.push(from_js(&x.ok()?)?.num());
        }
        return Some(ExprValue::Vec(out));
    }
    // Objet Number (propriété d'un autre calque) : sa valeur.
    let o = v.as_object()?;
    let f: Function = o.get("valueOf").ok()?;
    let x: Value = f.call((rquickjs::function::This(v.clone()),)).ok()?;
    x.as_number().map(ExprValue::Num)
}

/// Moteur d'expressions (un par fil de rendu).
pub struct Engine {
    _runtime: Runtime,
    context: Context,
    scope: Arc<Mutex<Option<Scope>>>,
    started: Arc<Mutex<Instant>>,
    cache: Mutex<HashMap<String, Result<String, String>>>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

fn host_value(scope: &Scope, layer: usize, path: &str, t: f64) -> ExprValue {
    let tempo = scope.comp.tempo.as_ref();
    scope
        .comp
        .layers
        .get(layer)
        .and_then(|l| property_value(l, path, l.local_time(t, tempo), tempo))
        .unwrap_or(ExprValue::Num(0.0))
}

fn host_effect(scope: &Scope, layer: usize, name: &str, t: f64) -> ExprValue {
    let tempo = scope.comp.tempo.as_ref();
    let Some(l) = scope.comp.layers.get(layer) else {
        return ExprValue::Num(0.0);
    };
    let lt = l.local_time(t, tempo);
    for e in &l.effects {
        match e {
            Effect::SliderControl { name: n, value } if n == name => {
                return ExprValue::Num(value_at(value, lt, tempo));
            }
            Effect::PointControl { name: n, value } if n == name => {
                let v = value_at(value, lt, tempo);
                return ExprValue::Vec(vec![v.x, v.y]);
            }
            Effect::CheckboxControl { name: n, value } if n == name => {
                return ExprValue::Num(if *value { 1.0 } else { 0.0 });
            }
            _ => {}
        }
    }
    ExprValue::Num(0.0)
}

impl Engine {
    pub fn new() -> Result<Self, String> {
        let runtime = Runtime::new().map_err(|e| e.to_string())?;
        runtime.set_memory_limit(MEMORY_LIMIT);
        runtime.set_max_stack_size(1 << 20);
        let started = Arc::new(Mutex::new(Instant::now()));
        let deadline = started.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            deadline.lock().is_ok_and(|d| d.elapsed() > TIME_LIMIT)
        })));
        let context = Context::full(&runtime).map_err(|e| e.to_string())?;
        let scope: Arc<Mutex<Option<Scope>>> = Arc::new(Mutex::new(None));
        context.with(|ctx| -> Result<(), String> {
            let g = ctx.globals();
            let err = |e: rquickjs::Error| e.to_string();
            let s = scope.clone();
            g.set(
                "$valueAtRaw",
                Function::new(ctx.clone(), move |t: f64| {
                    let v = s
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|sc| host_value(sc, sc.layer, &sc.path, t)));
                    raw(v)
                })
                .map_err(err)?,
            )
            .map_err(err)?;
            let s = scope.clone();
            g.set(
                "$layerPropRaw",
                Function::new(ctx.clone(), move |i: f64, path: String, t: f64| {
                    let v = s
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|sc| host_value(sc, i as usize, &path, t)));
                    raw(v)
                })
                .map_err(err)?,
            )
            .map_err(err)?;
            let s = scope.clone();
            g.set(
                "$effectRaw",
                Function::new(
                    ctx.clone(),
                    move |i: f64, name: String, _param: String, t: f64| {
                        let v = s.lock().ok().and_then(|g| {
                            g.as_ref().map(|sc| host_effect(sc, i as usize, &name, t))
                        });
                        raw(v)
                    },
                )
                .map_err(err)?,
            )
            .map_err(err)?;
            let s = scope.clone();
            g.set(
                "$audio",
                Function::new(ctx.clone(), move |band: String, t: f64| {
                    s.lock()
                        .ok()
                        .and_then(|g| {
                            g.as_ref()
                                .and_then(|sc| sc.audio.as_ref().map(|a| a.amp(&band, t)))
                        })
                        .unwrap_or(0.0)
                })
                .map_err(err)?,
            )
            .map_err(err)?;
            let mut opts = rquickjs::context::EvalOptions::default();
            opts.strict = false;
            ctx.eval_with_options::<(), _>(include_str!("prelude.js"), opts)
                .map_err(|e| format!("prélude : {}", exception(&ctx, e)))
        })?;
        Ok(Self {
            _runtime: runtime,
            context,
            scope,
            started,
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// Évalue `code` pour la propriété de `scope` dont la valeur (keyframes) est `value`.
    pub fn evaluate(
        &self,
        scope: Scope,
        code: &str,
        value: &ExprValue,
    ) -> Result<ExprValue, String> {
        let rewritten = self
            .cache
            .lock()
            .map_err(|_| "cache des expressions".to_owned())?
            .entry(code.to_owned())
            .or_insert_with(|| rewrite::rewrite(code))
            .clone()?;
        let comp = scope.comp.clone();
        let layer = &comp.layers.get(scope.layer).ok_or("calque introuvable")?;
        let tempo = comp.tempo.as_ref();
        let keys = property_keys(layer, &scope.path, tempo);
        let (time, path, layer_index) = (scope.time, scope.path.clone(), scope.layer);
        if let Ok(mut g) = self.scope.lock() {
            *g = Some(scope);
        }
        if let Ok(mut g) = self.started.lock() {
            *g = Instant::now();
        }
        let result = self.context.with(|ctx| -> Result<ExprValue, String> {
            let js = |e: rquickjs::Error| exception(&ctx, e);
            let g = ctx.globals();
            g.set("time", time).map_err(js)?;
            g.set("value", to_js(&ctx, value).map_err(js)?)
                .map_err(js)?;
            let c = Object::new(ctx.clone()).map_err(js)?;
            let names: Vec<String> = comp.layers.iter().map(|l| l.name.clone()).collect();
            c.set("layers", names).map_err(js)?;
            c.set("layer", layer_index as f64).map_err(js)?;
            c.set("path", path.as_str()).map_err(js)?;
            c.set("seed", (layer_index as f64) * 31.0 + path.len() as f64)
                .map_err(js)?;
            c.set("width", f64::from(comp.size.0)).map_err(js)?;
            c.set("height", f64::from(comp.size.1)).map_err(js)?;
            c.set("duration", comp.duration).map_err(js)?;
            c.set("frameDuration", comp.fps.frame_duration())
                .map_err(js)?;
            c.set("name", comp.name.as_str()).map_err(js)?;
            c.set("inPoint", layer.in_time(tempo)).map_err(js)?;
            c.set("outPoint", layer.out_time(tempo, comp.duration))
                .map_err(js)?;
            c.set("bpm", tempo.map_or(0.0, |t| t.bpm)).map_err(js)?;
            c.set("tempoOffset", tempo.map_or(0.0, |t| t.offset))
                .map_err(js)?;
            let changes = tempo
                .map(|t| t.changes.as_slice().to_vec())
                .unwrap_or_default();
            c.set(
                "tempoBeats",
                changes.iter().map(|ch| ch.beat).collect::<Vec<f64>>(),
            )
            .map_err(js)?;
            c.set(
                "tempoBpms",
                changes.iter().map(|ch| ch.bpm).collect::<Vec<f64>>(),
            )
            .map_err(js)?;
            c.set(
                "beatsPerBar",
                tempo.map_or(4.0, |t| f64::from(t.beats_per_bar)),
            )
            .map_err(js)?;
            let ks = rquickjs::Array::new(ctx.clone()).map_err(js)?;
            for (i, (t, v)) in keys.iter().enumerate() {
                let k = Object::new(ctx.clone()).map_err(js)?;
                k.set("time", *t).map_err(js)?;
                k.set("value", to_js(&ctx, v).map_err(js)?).map_err(js)?;
                ks.set(i, k).map_err(js)?;
            }
            c.set("keys", ks).map_err(js)?;
            let ms = rquickjs::Array::new(ctx.clone()).map_err(js)?;
            for (i, m) in comp.markers.iter().enumerate() {
                let k = Object::new(ctx.clone()).map_err(js)?;
                k.set("time", m.time(tempo)).map_err(js)?;
                k.set("comment", m.label.as_str()).map_err(js)?;
                ms.set(i, k).map_err(js)?;
            }
            c.set("markers", ms).map_err(js)?;
            let hits = Object::new(ctx.clone()).map_err(js)?;
            for track in &comp.hits {
                hits.set(track.kind.key(), track.times.clone())
                    .map_err(js)?;
            }
            c.set("hits", hits).map_err(js)?;
            g.set("$c", c).map_err(js)?;
            ctx.eval::<(), _>("$reseed(0, false);").map_err(js)?;
            // Mode non strict, comme AE : `s = 1` sans déclaration est permis.
            let mut opts = rquickjs::context::EvalOptions::default();
            opts.strict = false;
            let out: Value = ctx
                .eval_with_options(rewritten.as_str(), opts)
                .map_err(js)?;
            from_js(&out).ok_or_else(|| "résultat non numérique".to_owned())
        });
        if let Ok(mut g) = self.scope.lock() {
            *g = None;
        }
        result
    }
}

/// Valeur passée au JavaScript : un tableau (un seul élément = nombre, déballé par le prélude).
fn raw(v: Option<ExprValue>) -> Vec<f64> {
    match v.unwrap_or(ExprValue::Num(0.0)) {
        ExprValue::Num(x) => vec![x],
        ExprValue::Vec(v) => v,
    }
}

/// Message d'une exception JavaScript.
fn exception(ctx: &Ctx<'_>, e: rquickjs::Error) -> String {
    if matches!(e, rquickjs::Error::Exception) {
        let v = ctx.catch();
        if let Some(ex) = v.as_exception() {
            return ex.message().unwrap_or_else(|| "exception".into());
        }
        if let Ok(s) = v.get::<String>() {
            return s;
        }
        return "exception".into();
    }
    e.to_string()
}

#[cfg(test)]
mod tests;
