// Prélude des expressions Kinetik : API compatible After Effects (07-expressions.md §2) et
// extensions musicales (§3). Les natives `$valueAt`, `$layerProp`, `$effect` et `$audio` viennent
// de Rust ; les variables de contexte (`time`, `value`, `$c`…) sont posées avant chaque
// évaluation. Les opérateurs `+ - * /` du code utilisateur sont réécrits en `$add`… (rewrite.rs).

// --- Natives (tableaux ; un seul élément = nombre) -------------------------------------------
function $u(a) { return a.length === 1 ? a[0] : a; }
function $valueAt(t) { return $u($valueAtRaw(t)); }
function $layerProp(i, path, t) { return $u($layerPropRaw(i, path, t)); }
function $effect(i, name, param, t) { return $u($effectRaw(i, name, param, t)); }

// --- Arithmétique AE sur les tableaux --------------------------------------------------------
function $n(x) { return (x instanceof Number) ? x.valueOf() : x; }
function $bin(a, b, f) {
  a = $n(a); b = $n(b);
  const va = Array.isArray(a), vb = Array.isArray(b);
  if (!va && !vb) return f(a, b);
  if (!va) return b.map(function (v) { return f(a, v); });
  if (!vb) return a.map(function (v) { return f(v, b); });
  const n = Math.max(a.length, b.length), r = [];
  for (let i = 0; i < n; i++) r.push(f(i < a.length ? a[i] : 0, i < b.length ? b[i] : 0));
  return r;
}
function $add(a, b) {
  if (typeof a === "string" || typeof b === "string") return a + b;
  return $bin(a, b, function (x, y) { return x + y; });
}
function $sub(a, b) { return $bin(a, b, function (x, y) { return x - y; }); }
function $mul(a, b) { return $bin(a, b, function (x, y) { return x * y; }); }
function $div(a, b) { return $bin(a, b, function (x, y) { return x / y; }); }
function $neg(a) { a = $n(a); return Array.isArray(a) ? a.map(function (v) { return -v; }) : -a; }

// --- Maths vectorielles ----------------------------------------------------------------------
function add(a, b) { return $add(a, b); }
function sub(a, b) { return $sub(a, b); }
function mul(a, k) { return $mul(a, k); }
function div(a, k) { return $div(a, k); }
function dot(a, b) { let s = 0; for (let i = 0; i < Math.min(a.length, b.length); i++) s += a[i] * b[i]; return s; }
function cross(a, b) { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
function length(a, b) {
  if (b !== undefined) a = $sub(a, b);
  a = $n(a);
  return Array.isArray(a) ? Math.sqrt(dot(a, a)) : Math.abs(a);
}
function normalize(a) { const l = length(a); return l > 0 ? $div(a, l) : a; }
function clamp(v, lo, hi) {
  return $bin($bin(v, lo, Math.max), hi, Math.min);
}
function degreesToRadians(d) { return d * Math.PI / 180; }
function radiansToDegrees(r) { return r * 180 / Math.PI; }

// --- Interpolations (courbes de lottie-web pour ease, easeIn, easeOut) -------------------------
function $bezier(x1, y1, x2, y2) {
  return function (x) {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    let lo = 0, hi = 1, t = x;
    for (let i = 0; i < 40; i++) {
      const cx = 3 * (1 - t) * (1 - t) * t * x1 + 3 * (1 - t) * t * t * x2 + t * t * t;
      if (Math.abs(cx - x) < 1e-7) break;
      if (cx < x) lo = t; else hi = t;
      t = (lo + hi) / 2;
    }
    return 3 * (1 - t) * (1 - t) * t * y1 + 3 * (1 - t) * t * t * y2 + t * t * t;
  };
}
function $interp(curve, args) {
  let t, a, b, v1, v2;
  if (args.length <= 3) { t = args[0]; a = 0; b = 1; v1 = args[1]; v2 = args[2]; }
  else { t = args[0]; a = args[1]; b = args[2]; v1 = args[3]; v2 = args[4]; }
  t = $n(t);
  let u = b === a ? (t >= b ? 1 : 0) : (t - a) / (b - a);
  u = curve(Math.min(1, Math.max(0, u)));
  return $add(v1, $mul($sub(v2, v1), u));
}
function linear() { return $interp(function (u) { return u; }, arguments); }
const $ease = $bezier(0.33, 0, 0.667, 1), $easeIn = $bezier(0.33, 0, 1, 1), $easeOut = $bezier(0, 0, 0.667, 1);
function ease() { return $interp($ease, arguments); }
function easeIn() { return $interp($easeIn, arguments); }
function easeOut() { return $interp($easeOut, arguments); }

// --- Aléatoire déterministe ------------------------------------------------------------------
function $hash(a) {
  a = a | 0; a = (a + 0x6D2B79F5) | 0;
  let t = Math.imul(a ^ (a >>> 15), 1 | a);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
let $rng = 0;
function $reseed(seed, timeless) {
  $rng = (seed | 0) * 7919 + $c.seed * 104729 + (timeless ? 0 : Math.floor(time * 1000003)) | 0;
}
function seedRandom(seed, timeless) { $reseed(seed, !!timeless); }
function $next() { $rng = ($rng + 1) | 0; return $hash($rng * 2654435761); }
function random(a, b) {
  const r = $next();
  if (a === undefined) return r;
  if (b === undefined) return Array.isArray(a) ? a.map(function (v) { return v * $next(); }) : a * r;
  if (Array.isArray(a)) return a.map(function (v, i) { return v + (b[i] - v) * $next(); });
  return a + (b - a) * r;
}
function gaussRandom(a, b) {
  const u = Math.max(1e-12, $next()), v = $next();
  const g = Math.sqrt(-2 * Math.log(u)) * Math.cos(2 * Math.PI * v) / 3; // ≈ 90 % dans [−1, 1]
  if (a === undefined) return (g + 1) / 2;
  if (b === undefined) return a * (g + 1) / 2;
  return a + (b - a) * (g + 1) / 2;
}
// Bruit de gradient 1D lisse dans [−1, 1].
function $noise1(seed, x) {
  const i = Math.floor(x), f = x - i;
  const g0 = $hash(seed * 374761393 + i) * 2 - 1, g1 = $hash(seed * 374761393 + i + 1) * 2 - 1;
  const u = f * f * (3 - 2 * f);
  return 2 * (g0 * f + (g1 * (f - 1) - g0 * f) * u);
}
function noise(x) {
  x = $n(x);
  if (Array.isArray(x)) return $noise1(17, x[0] + 31.7 * (x[1] || 0) + 57.3 * (x[2] || 0));
  return $noise1(17, x);
}
function wiggle(freq, amp, octaves, ampMult, t) {
  if (octaves === undefined) octaves = 1;
  if (ampMult === undefined) ampMult = 0.5;
  if (t === undefined) t = time;
  const v = $n(value), dims = Array.isArray(v) ? v.length : 1, off = [];
  for (let d = 0; d < dims; d++) {
    let s = 0, a = 1, f = freq;
    for (let o = 0; o < Math.max(1, Math.round(octaves)); o++) {
      s += a * $noise1($c.seed * 31 + d * 7919 + o * 131, t * f);
      a *= ampMult; f *= 2;
    }
    off.push(s * amp);
  }
  return Array.isArray(v) ? $add(v, off) : v + off[0];
}

// --- Propriété courante : keyframes, boucles -------------------------------------------------
function valueAtTime(t) { return $valueAt(t); }
function velocityAtTime(t) { const h = 1e-3; return $div($sub($valueAt(t + h), $valueAt(t - h)), 2 * h); }
function speedAtTime(t) { return length(velocityAtTime(t)); }
function key(n) { const k = $c.keys[n - 1]; return k ? { time: k.time, value: k.value, index: n } : null; }
function nearestKey(t) {
  let best = null, bi = 0;
  $c.keys.forEach(function (k, i) { if (best === null || Math.abs(k.time - t) < Math.abs(best.time - t)) { best = k; bi = i; } });
  return best ? { time: best.time, value: best.value, index: bi + 1 } : null;
}
function $loop(type, n, out) {
  const ks = $c.keys;
  if (ks.length < 2) return value;
  type = type || "cycle";
  const count = (!n || n >= ks.length) ? ks.length - 1 : n;
  const first = out ? ks[ks.length - 1 - count] : ks[0];
  const last = out ? ks[ks.length - 1] : ks[count];
  const d = last.time - first.time;
  if (d <= 0) return value;
  if (out ? time <= last.time : time >= first.time) return value;
  const over = out ? time - last.time : first.time - time;
  const cycles = Math.floor(over / d), r = over - cycles * d;
  if (type === "continue") {
    const edge = out ? last : first, h = 1e-3;
    const vel = out ? $div($sub(edge.value, $valueAt(edge.time - h)), h)
                    : $div($sub($valueAt(edge.time + h), edge.value), h);
    return $add(edge.value, $mul(vel, out ? over : -over));
  }
  if (type === "pingpong") {
    const back = (cycles % 2 === 0);
    const tt = out ? (back ? last.time - r : first.time + r) : (back ? first.time + r : last.time - r);
    return $valueAt(tt);
  }
  const tt = out ? first.time + r : last.time - r;
  const v = $valueAt(tt);
  if (type === "offset") {
    const delta = $sub(last.value, first.value);
    return out ? $add(v, $mul(delta, cycles + 1)) : $sub(v, $mul(delta, cycles + 1));
  }
  return v;
}
function loopOut(type, n) { return $loop(type, n, true); }
function loopIn(type, n) { return $loop(type, n, false); }

// --- Calques et comp -------------------------------------------------------------------------
const $paths = {
  position: "transform.position", anchorPoint: "transform.anchor", scale: "transform.scale",
  rotation: "transform.rotation", zRotation: "transform.rotation", opacity: "transform.opacity",
  xRotation: "transform.rotation_x", yRotation: "transform.rotation_y",
  orientation: "transform.orientation", zPosition: "transform.position_z",
};
function $wrap(v, i, path) {
  const out = Array.isArray(v) ? v.slice() : new Number(v);
  out.valueAtTime = function (t) { return $layerProp(i, path, t); };
  out.velocityAtTime = function (t) { const h = 1e-3; return $div($sub($layerProp(i, path, t + h), $layerProp(i, path, t - h)), 2 * h); };
  out.speedAtTime = function (t) { return length(out.velocityAtTime(t)); };
  out.value = v;
  return out;
}
function $layer(i) {
  if (i < 0 || i >= $c.layers.length) throw new Error("calque introuvable");
  const tr = {};
  Object.keys($paths).forEach(function (k) {
    Object.defineProperty(tr, k, { get: function () { return $wrap($layerProp(i, $paths[k], time), i, $paths[k]); } });
  });
  return {
    name: $c.layers[i], index: i + 1, transform: tr,
    effect: function (name) { return function (param) { return $effect(i, name, param === undefined ? "" : String(param), time); }; },
    toComp: function (p) { return p; },
  };
}
const thisComp = {
  layer: function (x) {
    if (typeof x === "number") return $layer(x - 1);
    const i = $c.layers.indexOf(String(x));
    if (i < 0) throw new Error("calque introuvable : " + x);
    return $layer(i);
  },
  marker: {
    get numKeys() { return $c.markers.length; },
    key: function (n) {
      if (typeof n === "string") { const m = $c.markers.find(function (k) { return k.comment === n; }); return m || null; }
      return $c.markers[n - 1] || null;
    },
    nearestKey: function (t) {
      let best = null;
      $c.markers.forEach(function (m, i) { if (best === null || Math.abs(m.time - t) < Math.abs(best.time - t)) best = Object.assign({ index: i + 1 }, m); });
      return best;
    },
  },
};
Object.defineProperty(thisComp, "width", { get: function () { return $c.width; } });
Object.defineProperty(thisComp, "height", { get: function () { return $c.height; } });
Object.defineProperty(thisComp, "duration", { get: function () { return $c.duration; } });
Object.defineProperty(thisComp, "frameDuration", { get: function () { return $c.frameDuration; } });
Object.defineProperty(thisComp, "numLayers", { get: function () { return $c.layers.length; } });
Object.defineProperty(thisComp, "name", { get: function () { return $c.name; } });
Object.defineProperty(globalThis, "thisLayer", { get: function () { return $layer($c.layer); } });
Object.defineProperty(globalThis, "transform", { get: function () { return $layer($c.layer).transform; } });
Object.keys($paths).forEach(function (k) {
  Object.defineProperty(globalThis, k, { get: function () { return $layer($c.layer).transform[k]; }, configurable: true });
});
function effect(name) { return $layer($c.layer).effect(name); }
Object.defineProperty(globalThis, "numKeys", { get: function () { return $c.keys.length; } });
Object.defineProperty(globalThis, "index", { get: function () { return $c.layer + 1; } });
Object.defineProperty(globalThis, "inPoint", { get: function () { return $c.inPoint; } });
Object.defineProperty(globalThis, "outPoint", { get: function () { return $c.outPoint; } });
Object.defineProperty(globalThis, "thisProperty", { get: function () { return $wrap(value, $c.layer, $c.path); } });

// --- Extensions Kinetik : temps musicaux, audio, décalages -----------------------------------
// Carte de tempo : segments à BPM constant à partir de beats donnés (tempoBeats, tempoBpms).
function $tempoWalk(t) {
  let at = $c.tempoOffset, beat = 0, bpm = $c.bpm;
  const B = $c.tempoBeats || [], P = $c.tempoBpms || [];
  for (let i = 0; i < B.length; i++) {
    const end = at + (B[i] - beat) * 60 / bpm;
    if (t <= end) break;
    at = end; beat = B[i]; bpm = P[i];
  }
  return [at, beat, bpm];
}
function $beatAt(t) {
  if ($c.bpm <= 0) return 0;
  const w = $tempoWalk(t);
  return w[1] + (t - w[0]) * w[2] / 60;
}
function $bpmAt(t) { return $c.bpm > 0 ? $tempoWalk(t)[2] : 0; }
Object.defineProperty(globalThis, "bpm", { get: function () { return $bpmAt(time); } });
Object.defineProperty(globalThis, "beat", { get: function () { return $beatAt(time); } });
Object.defineProperty(globalThis, "bar", { get: function () { return Math.floor($beatAt(time) / $c.beatsPerBar) + 1; } });
Object.defineProperty(globalThis, "beatPhase", { get: function () { const b = $beatAt(time); return b - Math.floor(b); } });
function onBeat(decay, t) {
  if (decay === undefined) decay = 7;
  if (t === undefined) t = time;
  if ($c.bpm <= 0) return 0;
  const b = $beatAt(t);
  return b < 0 ? 0 : Math.exp(-decay * (b - Math.floor(b)));
}
// Frappes détectées (grosse caisse, caisse claire, charleston, basse, voix) : comme onBeat,
// 1 sur la frappe puis exp(−decay × temps écoulés depuis la dernière), 0 avant la première.
function $lastHit(kind, t) {
  const a = ($c.hits && $c.hits[kind]) || [];
  let lo = 0, hi = a.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (a[m] <= t + 1e-9) lo = m + 1; else hi = m; }
  return lo;
}
function hitCount(kind, t) { return $lastHit(String(kind), t === undefined ? time : t); }
function onHit(kind, decay, t) {
  if (decay === undefined) decay = 7;
  if (t === undefined) t = time;
  const a = ($c.hits && $c.hits[String(kind)]) || [];
  const n = $lastHit(String(kind), t);
  if (n === 0) return 0;
  const unit = $c.bpm > 0 ? 60 / $bpmAt(t) : 0.5;
  return Math.exp(-decay * (t - a[n - 1]) / unit);
}
function onKick(decay, t) { return onHit("kick", decay, t); }
function onSnare(decay, t) { return onHit("snare", decay, t); }
function onHat(decay, t) { return onHit("hat", decay, t); }
function onBass(decay, t) { return onHit("bass", decay, t); }
function onVoice(decay, t) { return onHit("voice", decay, t); }
const audio = {
  amp: function (band, t) { return $audio(band === undefined ? "wide" : String(band), t === undefined ? time : t); },
};
function stagger(i, n, step, order) {
  const mid = (n - 1) / 2;
  let rank;
  switch (order || "left") {
    case "right": rank = n - 1 - i; break;
    case "center": rank = Math.abs(i - mid); break;
    case "edges": rank = mid - Math.abs(i - mid); break;
    case "random": rank = Math.floor($hash(i * 7919 + $c.seed) * n); break;
    default: rank = i;
  }
  return rank * step;
}
