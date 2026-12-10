//! Expressions des transforms au rendu : adaptateur entre l'accroche de `kinetik-anim` et le
//! moteur de `kinetik-expr` (instantané de la comp, erreurs collectées).

use glam::{DVec2, DVec3};
use kinetik_anim::{EvaluatedTransform, TransformHook};
use kinetik_core::Composition;
use kinetik_expr::{AudioEnvelopes, Engine, ExprValue, Scope};
use std::cell::RefCell;
use std::sync::Arc;

/// Valeur d'une propriété du transform évalué.
fn get(e: &EvaluatedTransform, path: &str) -> Option<ExprValue> {
    let v2 = |v: DVec2| ExprValue::Vec(vec![v.x, v.y]);
    Some(match path {
        "transform.position" => v2(e.position),
        "transform.anchor" => v2(e.anchor),
        "transform.scale" => v2(e.scale),
        "transform.rotation" => ExprValue::Num(e.rotation),
        "transform.opacity" => ExprValue::Num(e.opacity),
        "transform.position_z" => ExprValue::Num(e.position_z),
        "transform.rotation_x" => ExprValue::Num(e.rotation_x),
        "transform.rotation_y" => ExprValue::Num(e.rotation_y),
        "transform.orientation" => {
            ExprValue::Vec(vec![e.orientation.x, e.orientation.y, e.orientation.z])
        }
        _ => return None,
    })
}

fn set(e: &mut EvaluatedTransform, path: &str, v: &ExprValue) {
    let v2 = |v: &ExprValue| DVec2::new(v.at(0), v.at(1));
    match path {
        "transform.position" => e.position = v2(v),
        "transform.anchor" => e.anchor = v2(v),
        "transform.scale" => e.scale = v2(v),
        "transform.rotation" => e.rotation = v.num(),
        "transform.opacity" => e.opacity = v.num(),
        "transform.position_z" => e.position_z = v.num(),
        "transform.rotation_x" => e.rotation_x = v.num(),
        "transform.rotation_y" => e.rotation_y = v.num(),
        "transform.orientation" => e.orientation = DVec3::new(v.at(0), v.at(1), v.at(2)),
        _ => {}
    }
}

/// Accroche des expressions pour le rendu d'une image.
pub(crate) struct ExprHook<'a> {
    pub engine: &'a Engine,
    pub audio: Option<Arc<AudioEnvelopes>>,
    /// Instantanés des comps évaluées (clé : adresse de la comp), le temps d'une image.
    snapshots: RefCell<Vec<(usize, Arc<Composition>)>>,
    pub errors: RefCell<Vec<String>>,
}

impl<'a> ExprHook<'a> {
    pub fn new(engine: &'a Engine, audio: Option<Arc<AudioEnvelopes>>) -> Self {
        Self {
            engine,
            audio,
            snapshots: RefCell::new(Vec::new()),
            errors: RefCell::new(Vec::new()),
        }
    }

    fn snapshot(&self, comp: &Composition) -> Arc<Composition> {
        let key = comp as *const Composition as usize;
        let mut snaps = self.snapshots.borrow_mut();
        if let Some((_, c)) = snaps.iter().find(|(k, _)| *k == key) {
            return c.clone();
        }
        let c = Arc::new(comp.clone());
        snaps.push((key, c.clone()));
        c
    }
}

impl TransformHook for ExprHook<'_> {
    fn adjust(&self, comp: &Composition, layer: usize, comp_t: f64, e: &mut EvaluatedTransform) {
        let Some(l) = comp.layers.get(layer) else {
            return;
        };
        let snap = self.snapshot(comp);
        for (path, code) in &l.expressions {
            let Some(current) = get(e, path) else {
                self.errors
                    .borrow_mut()
                    .push(format!("{} › {path} : propriété inconnue", l.name));
                continue;
            };
            let scope = Scope {
                comp: snap.clone(),
                layer,
                path: path.clone(),
                time: comp_t,
                audio: self.audio.clone(),
            };
            match self.engine.evaluate(scope, code, &current) {
                Ok(v) => set(e, path, &v),
                Err(m) => self
                    .errors
                    .borrow_mut()
                    .push(format!("{} › {path} : {m}", l.name)),
            }
        }
    }
}
