//! Suite d'expressions de test (`07-expressions.md` §4 et au-delà).

#![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]

use super::*;
use glam::DVec2;
use kinetik_core::{FrameRate, Keyframe, LayerKind, Marker, Transform};

fn comp() -> Composition {
    let mut c = Composition::new("c", (1920, 1080), FrameRate(30, 1), 10.0);
    c.tempo = Some(Tempo::new(120.0, 0.0, 4));
    let mut null = Layer::new("Null 1", LayerKind::Null).with_transform(Transform {
        rotation: Property::Animated(vec![Keyframe::at(0.0, 0.0), Keyframe::at(2.0, 90.0)]),
        ..Transform::default()
    });
    null.effects.push(Effect::SliderControl {
        name: "Force".into(),
        value: 42.0.into(),
    });
    let mover = Layer::new("Carré", LayerKind::Null).with_transform(Transform {
        position: Property::Animated(vec![
            Keyframe::at(0.0, DVec2::new(0.0, 0.0)),
            Keyframe::at(1.0, DVec2::new(100.0, 0.0)),
        ]),
        ..Transform::default()
    });
    c.layers = vec![null, mover];
    c.markers.push(Marker {
        t: Some(1.5),
        t_beats: None,
        label: "drop".into(),
    });
    c.hits.push(kinetik_core::HitTrack {
        kind: kinetik_core::HitKind::Kick,
        times: vec![0.0, 1.0, 2.0],
    });
    c.hits.push(kinetik_core::HitTrack {
        kind: kinetik_core::HitKind::Snare,
        times: vec![0.5, 1.5],
    });
    c
}

fn eval(engine: &Engine, layer: usize, path: &str, t: f64, code: &str) -> ExprValue {
    let c = Arc::new(comp());
    let tempo = c.tempo;
    let l = &c.layers[layer];
    let v = property_value(l, path, l.local_time(t, tempo.as_ref()), tempo.as_ref()).unwrap();
    let scope = Scope {
        comp: c.clone(),
        layer,
        path: path.into(),
        time: t,
        audio: Some(Arc::new(AudioEnvelopes::new(
            0.5,
            0.0,
            &[0.0, 2.0, 4.0],
            &[1.0, 1.0, 1.0],
            &[0.0, 0.0, 0.0],
        ))),
    };
    engine
        .evaluate(scope, code, &v)
        .unwrap_or_else(|e| panic!("{code} : {e}"))
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} ≠ {b}");
}

#[test]
fn reference_suite() {
    let e = Engine::new().unwrap();
    // value + [0, sin(time·4)·10] : addition de tableaux.
    let v = eval(
        &e,
        1,
        "transform.position",
        0.5,
        "value + [0, Math.sin(time*4)*10]",
    );
    assert_eq!(v.at(0), 50.0);
    near(v.at(1), (2.0f64).sin() * 10.0);
    // Liaison à un autre calque.
    let r = eval(
        &e,
        1,
        "transform.rotation",
        1.0,
        "thisComp.layer(\"Null 1\").transform.rotation * 2",
    );
    near(r.num(), 90.0);
    // Pulsation sur le temps (120 BPM : temps à 0,5 s).
    let s = eval(
        &e,
        1,
        "transform.position",
        0.5,
        "s = 1 + 0.02*onBeat(); [value[0]*s, value[1]*s]",
    );
    near(s.at(0), 50.0 * 1.02);
    // wiggle : déterministe, borné, varie dans le temps.
    let w1 = eval(&e, 1, "transform.position", 0.3, "wiggle(3, 20)");
    let w2 = eval(&e, 1, "transform.position", 0.3, "wiggle(3, 20)");
    let w3 = eval(&e, 1, "transform.position", 0.7, "wiggle(3, 20)");
    assert_eq!(w1, w2);
    assert_ne!(w1, w3);
    assert!((w1.at(0) - 30.0).abs() <= 40.0);
    // loopOut("pingpong") : 1,5 s = aller-retour, retour au milieu.
    let p = eval(&e, 1, "transform.position", 1.5, "loopOut(\"pingpong\")");
    near(p.at(0), 50.0);
    let c = eval(&e, 1, "transform.position", 1.25, "loopOut(\"cycle\")");
    near(c.at(0), 25.0);
    let o = eval(&e, 1, "transform.position", 1.5, "loopOut(\"offset\")");
    near(o.at(0), 150.0);
    let k = eval(&e, 1, "transform.position", 1.5, "loopOut(\"continue\")");
    near(k.at(0), 150.0);
}

#[test]
fn interpolation_and_math() {
    let e = Engine::new().unwrap();
    let f = |code: &str| eval(&e, 0, "transform.rotation", 0.0, code).num();
    near(f("linear(0.5, 0, 1, 10, 20)"), 15.0);
    near(f("linear(2, 0, 1, 10, 20)"), 20.0);
    // Courbe de lottie (0,33 ; 0,667) : presque symétrique.
    assert!((f("ease(0.5, 0, 1, 0, 100)") - 50.0).abs() < 0.5);
    assert!(f("easeIn(0.25, 0, 1, 0, 100)") < 25.0);
    assert!(f("easeOut(0.25, 0, 1, 0, 100)") > 25.0);
    near(f("length([3, 4])"), 5.0);
    near(f("clamp(15, 0, 10)"), 10.0);
    near(f("radiansToDegrees(Math.PI)"), 180.0);
    near(f("var a = [1, 2]; a += [1, 1]; a[1]"), 3.0);
    near(f("-[1, 2][1]"), -2.0);
    let r1 = f("random()");
    assert!((0.0..1.0).contains(&r1));
    assert_eq!(r1, f("random()"));
    assert_ne!(
        f("seedRandom(5, true); random()"),
        f("seedRandom(6, true); random()")
    );
    let n = f("noise(0.37)");
    assert!((-1.0..=1.0).contains(&n));
}

#[test]
fn comp_markers_keys_and_music() {
    let e = Engine::new().unwrap();
    let f = |t: f64, code: &str| eval(&e, 1, "transform.rotation", t, code).num();
    near(f(0.0, "thisComp.width"), 1920.0);
    near(f(0.0, "thisComp.marker.key(1).time"), 1.5);
    near(f(1.4, "thisComp.marker.nearestKey(time).time"), 1.5);
    near(
        f(0.0, "thisComp.layer(1).effect(\"Force\")(\"Slider\")"),
        42.0,
    );
    near(eval(&e, 1, "transform.position", 0.0, "numKeys").num(), 2.0);
    near(
        eval(&e, 1, "transform.position", 0.0, "key(2).time").num(),
        1.0,
    );
    near(
        eval(&e, 1, "transform.position", 0.0, "valueAtTime(0.5)[0]").num(),
        50.0,
    );
    near(
        eval(&e, 1, "transform.position", 0.0, "velocityAtTime(0.5)[0]").num(),
        100.0,
    );
    // 120 BPM : 2 temps par seconde.
    near(f(1.25, "beat"), 2.5);
    near(f(1.25, "beatPhase"), 0.5);
    near(f(2.0, "bar"), 2.0);
    near(f(1.0, "onBeat()"), 1.0);
    near(f(1.25, "onBeat(7)"), (-3.5f64).exp());
    // Frappes : décroissance par temps comme onBeat (120 BPM : un temps = 0,5 s).
    near(f(1.0, "onKick()"), 1.0);
    near(f(1.25, "onKick(7)"), (-3.5f64).exp());
    near(f(0.25, "onSnare()"), 0.0);
    near(f(1.75, "onSnare(2)"), (-1.0f64).exp());
    near(f(1.75, "onHit(\"snare\", 2)"), (-1.0f64).exp());
    near(f(1.75, "onHat()"), 0.0);
    near(f(1.75, "hitCount(\"kick\")"), 2.0);
    near(f(2.0, "hitCount(\"kick\")"), 3.0);
    // Carte de tempo : 60 BPM à partir du temps 8 (4 s à 120 BPM).
    let mut slow = comp();
    slow.tempo = slow.tempo.map(|t| {
        t.with_changes(&[kinetik_core::TempoChange {
            beat: 8.0,
            bpm: 60.0,
        }])
    });
    let e2 = Engine::new().unwrap();
    let g = |t: f64, code: &str| {
        let scope = Scope {
            comp: Arc::new(slow.clone()),
            layer: 1,
            path: "transform.rotation".into(),
            time: t,
            audio: None,
        };
        e2.evaluate(scope, code, &ExprValue::Num(0.0))
            .unwrap()
            .num()
    };
    near(g(5.0, "beat"), 9.0);
    near(g(5.0, "bpm"), 60.0);
    near(g(2.0, "bpm"), 120.0);
    near(f(0.0, "stagger(3, 5, 0.1)"), 0.3);
    near(f(0.0, "stagger(0, 5, 0.1, \"center\")"), 0.2);
    // Enveloppe basse normalisée (max 4) au pas de 0,5 s, échantillons centrés : à 1 s, entre
    // le 2e (0,5) et le 3e (1).
    near(f(1.0, "audio.amp(\"low\")"), 0.75);
    near(f(0.0, "index"), 2.0);
    near(f(0.0, "thisLayer.index"), 2.0);
}

#[test]
fn errors_are_reported() {
    let e = Engine::new().unwrap();
    let c = Arc::new(comp());
    let scope = |path: &str| Scope {
        comp: c.clone(),
        layer: 0,
        path: path.into(),
        time: 0.0,
        audio: None,
    };
    let v = ExprValue::Num(0.0);
    assert!(
        e.evaluate(scope("transform.rotation"), "value +", &v)
            .is_err()
    );
    assert!(
        e.evaluate(
            scope("transform.rotation"),
            "thisComp.layer(\"absent\")",
            &v
        )
        .unwrap_err()
        .contains("introuvable")
    );
    assert!(
        e.evaluate(scope("transform.rotation"), "\"texte\"", &v)
            .is_err()
    );
    // Boucle infinie : interrompue.
    assert!(
        e.evaluate(scope("transform.rotation"), "while (true) {}", &v)
            .is_err()
    );
    // Le moteur reste utilisable.
    assert_eq!(
        e.evaluate(scope("transform.rotation"), "1 + 1", &v)
            .unwrap(),
        ExprValue::Num(2.0)
    );
}
