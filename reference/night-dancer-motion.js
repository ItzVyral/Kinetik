/* =====================================================================
   NIGHT DANCER — kinetic typography (style éditorial orange / noir / bleu)
   Tout est piloté par le temps : renderAt(t) dessine l'image exacte à t.
   Unité de timeline : le TEMPS (beat) — 117.5 BPM.
   ===================================================================== */

// ---------------------------------------------------------------------
// TEXTES — remplace ici par tes propres paroles si tu veux.
// (phrases originales écrites pour ce montage, pas les paroles officielles)
// ---------------------------------------------------------------------
const TXT = {
  A: { // collage d'ouverture + pan
    hey: 'ねえ、', inSquare: '夜', tonight: '今夜', diamond: '踊', under: '君',
    listen: '聞かせて', small: 'その', voice: '声で', always: 'ずっと', say: '言って',
    quote: ['「好き', 'って', '言って」'],
    captions: ['後悔なんて、ひとつもない', 'midnight / 夜の街', 'acoustic wave', 'a night.', 'competition results'],
  },
  B: [
    { eye: 'この', of: '夜の', these: 'すべて', night: '夜', num: '#02.', we: 'ふたり', been: '*ずっと',
      w1: '踊って', amp: '&', w2: '揺れて', idx: '#01.', icon: 'note' },
    { eye: 'もしも', of: 'この', these: '夜が', night: '夜', num: '#06.', we: 'どこか', been: '*へと',
      w1: '続いて', amp: '', w2: 'いくなら', idx: '#05.', icon: 'moon' },
  ],
  C: { and: 'そして', sub: '朝が来るまで、ずっと' },
  D: {
    labels: ['この', '夜の', 'すべて'],
    cards: ['「嫌い」', '「冗談でしょ」', '「なんで許してくれないの」', '「過去形になった」', '「戻れない」', '「好き」'],
    caption: '言って、好きって',
  },
  END: { title: 'NIGHT DANCER', sub: 'imase — motion edit' },
};

// ---------------------------------------------------------------------
// TEMPS
// ---------------------------------------------------------------------
const BPM = 117.0, B = 60 / BPM;
const AUDIO_START = 74.040;          // secondes dans le mp3 : 1er temps du refrain (mesure 36), grille mesurée à 117.0 BPM
const TOTAL_BEATS = 40;
const DURATION = TOTAL_BEATS * B;     // ≈ 20.4 s
const W = 1920, H = 1080;

const C = {
  bg: '#EFEEF1', ink: '#111113', or: '#FF7300', or2: '#FF9B30', gold: '#F7B441',
  blue: '#1236FF', yel: '#FFD20A', gray: '#9C9CA3', line: '#C9C8CE', red: '#E23B2E',
};
const F = {
  min: '"Shippori Mincho", serif',
  dela: '"Dela Gothic One", sans-serif',
  goth: '"Zen Kaku Gothic New", sans-serif',
  bod: '"Bodoni Moda", serif',
  inter: 'Inter, sans-serif',
};

// ---------------------------------------------------------------------
// OUTILS
// ---------------------------------------------------------------------
const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const lerp = (a, b, u) => a + (b - a) * u;
const E = {
  lin: t => t,
  outExpo: t => t >= 1 ? 1 : 1 - Math.pow(2, -10 * t),
  inExpo: t => t <= 0 ? 0 : Math.pow(2, 10 * t - 10),
  inOutExpo: t => t <= 0 ? 0 : t >= 1 ? 1 : t < .5 ? Math.pow(2, 20 * t - 10) / 2 : (2 - Math.pow(2, -20 * t + 10)) / 2,
  outCubic: t => 1 - Math.pow(1 - t, 3),
  inCubic: t => t * t * t,
  inOutCubic: t => t < .5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2,
  outQuart: t => 1 - Math.pow(1 - t, 4),
  outQuint: t => 1 - Math.pow(1 - t, 5),
  inOutQuart: t => t < .5 ? 8 * t ** 4 : 1 - Math.pow(-2 * t + 2, 4) / 2,
  inOutQuint: t => t < .5 ? 16 * t ** 5 : 1 - Math.pow(-2 * t + 2, 5) / 2,
  outBack: t => { const c1 = 1.70158, c3 = c1 + 1; return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2); },
  snap: t => E.outQuart(Math.pow(t, 1.35)),
  outBackS: t => { const c1 = 2.4, c3 = c1 + 1; return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2); },
  outElastic: t => t <= 0 ? 0 : t >= 1 ? 1 : Math.pow(2, -9 * t) * Math.sin((t * 8 - .75) * (2 * Math.PI) / 3) + 1,
};
const P = (lt, a, d, e = E.outExpo) => e(clamp((lt - a) / d));
// keyframes : [[beat, valeur, easing], ...] — easing = courbe du segment qui ARRIVE sur la clé
function kf(t, keys) {
  if (t <= keys[0][0]) return keys[0][1];
  for (let i = 1; i < keys.length; i++) {
    const [t1, v1, e] = keys[i];
    if (t <= t1) { const [t0, v0] = keys[i - 1]; return lerp(v0, v1, (e || E.inOutQuart)(clamp((t - t0) / (t1 - t0)))); }
  }
  return keys[keys.length - 1][1];
}
function rng(seed) {
  return () => { seed |= 0; seed = seed + 0x6D2B79F5 | 0; let t = Math.imul(seed ^ seed >>> 15, 1 | seed);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
}
function mk(parent, tag = 'div', css = {}, html) {
  const e = document.createElement(tag);
  e.style.position = 'absolute';
  for (const k in css) e.style[k] = typeof css[k] === 'number' && !['opacity', 'zIndex', 'fontWeight', 'lineHeight'].includes(k) ? css[k] + 'px' : css[k];
  if (html != null) e.innerHTML = html;
  parent.appendChild(e);
  return e;
}
function svgEl(parent, x, y, w, h, inner, css = {}) {
  const d = mk(parent, 'div', Object.assign({ left: x, top: y, width: w, height: h }, css));
  d.innerHTML = `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" style="overflow:visible;display:block">${inner}</svg>`;
  return d;
}
// transform générique
function tf(e, o) {
  const { x = 0, y = 0, s = 1, sx = 1, sy = 1, r = 0, skx = 0, o: op = 1, blur = 0 } = o;
  e.style.transform = `translate(${x}px,${y}px) rotate(${r}deg) skewX(${skx}deg) scale(${s * sx},${s * sy})`;
  e.style.opacity = op;
  e.style.filter = blur > 0.08 ? `blur(${blur.toFixed(2)}px)` : 'none';
  e.style.visibility = op <= 0.001 || (s * sx === 0) || (s * sy === 0) ? 'hidden' : 'visible';
}
// texte découpé en caractères
function T(parent, text, o) {
  const e = mk(parent, 'div', {
    left: o.x, top: o.y, fontSize: o.size, fontFamily: o.font || F.min, fontWeight: o.w || 400,
    color: o.color || C.ink, whiteSpace: 'nowrap', lineHeight: o.lh || 1, letterSpacing: (o.ls || 0) + 'em',
    fontStyle: o.italic ? 'italic' : 'normal', transformOrigin: o.origin || '50% 60%',
  });
  if (o.stroke) { e.style.webkitTextStroke = o.stroke; e.style.color = 'transparent'; }
  if (o.css) Object.assign(e.style, o.css);
  e.size = o.size;
  e.spans = [...text].map(ch => {
    const s = document.createElement('span');
    s.textContent = ch; s.dataset.c = ch;
    s.style.display = 'inline-block'; s.style.whiteSpace = 'pre'; s.style.transformOrigin = '50% 70%';
    if (o.grad) { s.style.backgroundImage = o.grad; s.style.webkitBackgroundClip = 'text'; s.style.backgroundClip = 'text'; s.style.color = 'transparent'; }
    e.appendChild(s); return s;
  });
  return e;
}
function setChar(s, { x = 0, y = 0, s: sc = 1, r = 0, o = 1, blur = 0, skx = 0 }) {
  s.style.transform = `translate(${x}px,${y}px) rotate(${r}deg) skewX(${skx}deg) scale(${sc})`;
  s.style.opacity = o;
  s.style.filter = blur > 0.1 ? `blur(${blur.toFixed(2)}px)` : 'none';
}
// --- animations de lettres ---
function rise(e, lt, start, stg = .09, dur = .9, dist = .55) {
  e.spans.forEach((s, i) => {
    const u = clamp((lt - start - i * stg) / dur), v = E.outExpo(u);
    setChar(s, { y: (1 - v) * dist * e.size, o: u <= 0 ? 0 : clamp(u * 4), blur: (1 - v) * 10, skx: (1 - v) * -8 });
  });
}
function pop(e, lt, start, stg = .08, dur = .6) {
  e.spans.forEach((s, i) => {
    const u = clamp((lt - start - i * stg) / dur);
    setChar(s, { s: u <= 0 ? 0 : E.outBackS(u), r: (1 - E.outExpo(u)) * -18, o: u <= 0 ? 0 : 1 });
  });
}
function slideIn(e, lt, start, stg = .06, dur = .7, dx = -1) {
  e.spans.forEach((s, i) => {
    const u = clamp((lt - start - i * stg) / dur), v = E.outExpo(u);
    setChar(s, { x: (1 - v) * dx * e.size * .9, o: u <= 0 ? 0 : clamp(u * 3), blur: (1 - v) * 14 });
  });
}
const GLYPHS = '▚▞◢◣■◆▲●▒░夜光星影/#';
function glitch(e, lt, start, stg = .1, dur = .55) {
  const tick = Math.floor(lt * 14);
  e.spans.forEach((s, i) => {
    const a = start + i * stg, u = (lt - a) / dur;
    if (u < 0) { s.style.opacity = 0; return; }
    s.style.opacity = 1;
    if (u < 1) {
      const r = rng(tick * 31 + i * 7)();
      s.textContent = r < .55 ? GLYPHS[Math.floor(r * 37) % GLYPHS.length] : s.dataset.c;
      setChar(s, { sc: 1, y: (r - .5) * e.size * .18 * (1 - u), skx: (r - .5) * 30 * (1 - u), o: 1 });
      s.style.color = r < .2 ? C.or : '';
    } else { s.textContent = s.dataset.c; s.style.color = ''; setChar(s, {}); }
  });
}
function typeOn(e, lt, start, stg = .05) {
  e.spans.forEach((s, i) => { s.style.opacity = lt >= start + i * stg ? 1 : 0; });
}
// tracés SVG
function prepPath(p) { const L = p.getTotalLength(); p.style.strokeDasharray = `${L} ${L}`; p._L = L; return p; }
function drawP(p, u, from = 0) { const L = p._L; p.style.strokeDashoffset = L * (1 - clamp(u)); p.style.opacity = u <= 0 ? 0 : 1; }
// apparition simple
function popIn(e, lt, at, dur = .5, kind = 'scale', extra = {}) {
  const u = clamp((lt - at) / dur);
  if (kind === 'scale') tf(e, Object.assign({ s: u <= 0 ? 0 : E.outBackS(u), o: u <= 0 ? 0 : 1 }, extra));
  else if (kind === 'fade') tf(e, Object.assign({ o: E.outCubic(u), blur: (1 - E.outExpo(u)) * 12 }, extra));
  else if (kind === 'up') tf(e, Object.assign({ y: (1 - E.outExpo(u)) * 60, o: clamp(u * 3), blur: (1 - E.outExpo(u)) * 8 }, extra));
  else if (kind === 'wipeX') { e.style.clipPath = `inset(-5% ${(1 - E.outExpo(u)) * 100}% -5% 0)`; tf(e, Object.assign({ o: u <= 0 ? 0 : 1 }, extra)); }
  else if (kind === 'wipeXr') { e.style.clipPath = `inset(-5% 0 -5% ${(1 - E.outExpo(u)) * 100}%)`; tf(e, Object.assign({ o: u <= 0 ? 0 : 1 }, extra)); }
  else if (kind === 'wipeY') { e.style.clipPath = `inset(${(1 - E.outExpo(u)) * 100}% -5% -5% -5%)`; tf(e, Object.assign({ o: u <= 0 ? 0 : 1 }, extra)); }
  else if (kind === 'sx') tf(e, Object.assign({ sx: E.outExpo(u), o: u <= 0 ? 0 : 1 }, extra));
  else if (kind === 'sy') tf(e, Object.assign({ sy: E.outExpo(u), o: u <= 0 ? 0 : 1 }, extra));
}

// ---------------------------------------------------------------------
// ÉLÉMENTS GRAPHIQUES RÉUTILISABLES
// ---------------------------------------------------------------------
const ticketSVG = (w, h, fill, stroke = 'none') => {
  const n = 9, r = h / 14;
  let d = `M0 0 H${w} V${h * .5 - r} a${r} ${r} 0 0 0 0 ${2 * r} V${h} H0 V${h * .5 + r} a${r} ${r} 0 0 0 0 ${-2 * r}Z`;
  let bars = '';
  for (let i = 0; i < 22; i++) bars += `<rect x="${w * .74 + i * (w * .2 / 22)}" y="${h * .18}" width="${(i % 3 ? 1.2 : 2.6) * w / 400}" height="${h * .64}" fill="${stroke === 'none' ? '#00000022' : stroke}"/>`;
  return `<path d="${d}" fill="${fill}" stroke="${stroke}" stroke-width="2"/>${bars}
    <line x1="${w * .7}" y1="${h * .1}" x2="${w * .7}" y2="${h * .9}" stroke="${stroke === 'none' ? '#00000022' : stroke}" stroke-dasharray="4 5"/>`;
};
function gridSVG(w, h, step, col = C.line, sw = 1) {
  let s = '';
  for (let x = 0; x <= w + .1; x += step) s += `<line x1="${x}" y1="0" x2="${x}" y2="${h}" stroke="${col}" stroke-width="${sw}"/>`;
  for (let y = 0; y <= h + .1; y += step) s += `<line x1="0" y1="${y}" x2="${w}" y2="${y}" stroke="${col}" stroke-width="${sw}"/>`;
  return s;
}
const ASTER = (r, col = C.or, sw = 9) => {
  let s = ''; for (let i = 0; i < 6; i++) { const a = i * Math.PI / 6; s += `<line x1="${r + Math.cos(a) * r}" y1="${r + Math.sin(a) * r}" x2="${r - Math.cos(a) * r}" y2="${r - Math.sin(a) * r}" stroke="${col}" stroke-width="${sw}" stroke-linecap="round"/>`; }
  return s;
};
const STARBURST = (r, n = 16, col = C.or) => {
  let pts = []; for (let i = 0; i < n * 2; i++) { const a = i * Math.PI / n, rr = i % 2 ? r * .62 : r; pts.push(`${r + Math.cos(a) * rr},${r + Math.sin(a) * rr}`); }
  return `<polygon points="${pts.join(' ')}" fill="${col}"/>`;
};
function nightImageSVG(w, h, seed = 3) {
  const R = rng(seed); let stars = '';
  for (let i = 0; i < 26; i++) stars += `<circle cx="${R() * w}" cy="${R() * h * .55}" r="${R() * 1.6 + .4}" fill="#fff" opacity="${.4 + R() * .6}"/>`;
  return `<defs><linearGradient id="ng${seed}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#07070c"/><stop offset=".7" stop-color="#1d1a24"/><stop offset="1" stop-color="#2b2a1e"/></linearGradient>
    <linearGradient id="hl${seed}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2f9a3c"/><stop offset="1" stop-color="#0f3f18"/></linearGradient></defs>
    <rect width="${w}" height="${h}" fill="url(#ng${seed})"/>${stars}
    <circle cx="${w * .12}" cy="${h * .24}" r="${h * .1}" fill="#FFD54A"/><circle cx="${w * .12 + h * .045}" cy="${h * .24 - h * .03}" r="${h * .09}" fill="#0b0a10"/>
    <ellipse cx="${w * .3}" cy="${h * .2}" rx="${h * .09}" ry="${h * .035}" fill="#f4f4f4" opacity=".9"/><ellipse cx="${w * .34}" cy="${h * .18}" rx="${h * .05}" ry="${h * .03}" fill="#fff"/>
    <ellipse cx="${w * .3}" cy="${h * 1.05}" rx="${w * .42}" ry="${h * .42}" fill="url(#hl${seed})"/>
    <ellipse cx="${w * .78}" cy="${h * 1.1}" rx="${w * .38}" ry="${h * .5}" fill="#1d6b29"/>
    <ellipse cx="${w * .55}" cy="${h * 1.15}" rx="${w * .3}" ry="${h * .38}" fill="#268236"/>`;
}
function eyeSVG(w = 150, h = 70) {
  return `<ellipse cx="${w / 2}" cy="${h / 2}" rx="${w / 2 - 2}" ry="${h / 2 - 2}" fill="none" stroke="${C.ink}" stroke-width="2.2"/>
  <circle class="pupil" cx="${w / 2}" cy="${h / 2}" r="${h * .36}" fill="${C.ink}"/>`;
}
const FLOWER = (r) => { let s = `<circle cx="${r}" cy="${r}" r="${r}" fill="${C.or}"/>`;
  for (let i = 0; i < 8; i++) { const a = i * Math.PI / 4; s += `<circle cx="${r + Math.cos(a) * r * .58}" cy="${r + Math.sin(a) * r * .58}" r="${r * .13}" fill="${C.bg}"/>`; }
  return s + `<circle cx="${r}" cy="${r}" r="${r * .18}" fill="${C.bg}"/>`; };
function blobRow(n, r) { let s = ''; for (let i = 0; i < n; i++) s += `<circle cx="${r + i * r * 1.25}" cy="${r + (i % 2) * r * .25}" r="${r}" fill="${C.or}"/>`; return s; }
const ARROW = (sz, col = C.ink, sw = 2) => `<path d="M2 ${sz - 2} L${sz - 2} 2 M${sz * .35} 2 H${sz - 2} V${sz * .65}" fill="none" stroke="${col}" stroke-width="${sw}" stroke-linecap="square"/>`;
const BARS = (col = C.ink) => `<rect x="0" y="8" width="3" height="10" fill="${col}"/><rect x="5" y="2" width="3" height="16" fill="${col}"/><rect x="10" y="5" width="3" height="13" fill="${col}"/>`;
function tinyLines(w, n, col = '#55555c') { let s = ''; for (let i = 0; i < n; i++) s += `<rect x="0" y="${i * 7}" width="${w * (0.5 + ((i * 37) % 10) / 20)}" height="1.4" fill="${col}"/>`; return s; }

// décorations dispersées (points, tirets, flèches, mini-légendes) qui « pop » au rythme
function sprinkle(world, anims, seed, area, t0, t1, n, opts = {}) {
  const R = rng(seed);
  const caps = opts.caps || ['no.07', 'night / 夜', '2026/12', 'acoustic', '— 117 bpm', 'side A', 'tokyo', 'dance floor'];
  for (let i = 0; i < n; i++) {
    const x = area[0] + R() * (area[2] - area[0]), y = area[1] + R() * (area[3] - area[1]);
    const k = Math.floor(R() * 7), at = Math.round((t0 + R() * (t1 - t0)) * 4) / 4;
    let e;
    if (k === 0) e = svgEl(world, x, y, 26, 8, `<circle cx="4" cy="4" r="3.4" fill="${C.ink}"/><circle cx="16" cy="4" r="3.4" fill="${C.or}"/>`);
    else if (k === 1) e = mk(world, 'div', { left: x, top: y, width: 18 + R() * 22, height: 4, background: C.or });
    else if (k === 2) e = svgEl(world, x, y, 20, 20, ARROW(20, C.ink, 2), { transform: `rotate(${[0, 90, 180, 270][Math.floor(R() * 4)]}deg)` });
    else if (k === 3) e = mk(world, 'div', { left: x, top: y, fontFamily: F.inter, fontSize: 11, color: '#56565d', whiteSpace: 'nowrap', letterSpacing: '.04em' }, caps[Math.floor(R() * caps.length)]);
    else if (k === 4) e = mk(world, 'div', { left: x, top: y, width: 6, height: 6, background: C.ink, borderRadius: '50%' });
    else if (k === 5) e = svgEl(world, x, y, 13, 18, BARS());
    else e = mk(world, 'div', { left: x, top: y, width: 9, height: 9, background: R() < .5 ? C.or : C.ink });
    const wob = R() * 6.28;
    anims.push(lt => popIn(e, lt, at, .45, 'scale', { r: Math.sin(lt * .8 + wob) * 4 }));
  }
}

// formes floues qui dérivent en arrière-plan (comme le ref)
function driftLayer(parent, seed, n = 16, op = .5) {
  const R = rng(seed);
  const layer = mk(parent, 'div', { left: 0, top: 0, width: W, height: H });
  const items = [];
  for (let i = 0; i < n; i++) {
    const w = 90 + R() * 90, h = w * .5;
    const e = svgEl(layer, R() * W * 1.2 - 100, R() * H * 1.1 - 60, w, h, ticketSVG(w, h, '#C9C9CF'));
    e.style.filter = `blur(${3 + R() * 4}px)`;
    items.push({ e, r: R() * 360, vr: (R() - .5) * 10, vx: -(8 + R() * 18), vy: (R() - .5) * 8, x: parseFloat(e.style.left), y: parseFloat(e.style.top) });
  }
  layer.update = (lt, shift = 0) => {
    for (const it of items) {
      let x = it.x + it.vx * lt + shift; x = ((x + 300) % (W + 400) + (W + 400)) % (W + 400) - 300;
      it.e.style.transform = `translate(${x - it.x}px,${it.vy * lt}px) rotate(${it.r + it.vr * lt}deg)`;
    }
  };
  layer.style.opacity = op;
  return layer;
}

// flou directionnel (motion blur caméra) via filtre SVG
let FILTER_ID = 0;
function makeMB() {
  const id = 'mb' + (FILTER_ID++);
  document.getElementById('filters').insertAdjacentHTML('beforeend',
    `<filter id="${id}" x="-10%" y="-10%" width="120%" height="120%" color-interpolation-filters="sRGB"><feGaussianBlur id="${id}g" stdDeviation="0 0"/></filter>`);
  return { id, g: () => document.getElementById(id + 'g') };
}
function applyMB(el, mb, bx, by) {
  bx = Math.min(10, Math.abs(bx)); by = Math.min(10, Math.abs(by));
  if (bx < 1.2 && by < 1.2) { el.style.filter = 'none'; return; }
  mb.g().setAttribute('stdDeviation', `${bx.toFixed(2)} ${by.toFixed(2)}`);
  el.style.filter = `url(#${mb.id})`;
}
function camT(world, c) {
  world.style.transform = `translate(${W / 2}px,${H / 2}px) rotate(${c.r || 0}deg) scale(${c.s}) translate(${-c.x}px,${-c.y}px)`;
}
const DT = (1 / 30) / B;
const pulse = (b, amt = .012) => { const f = ((b % 1) + 1) % 1; return 1 + amt * Math.exp(-f * 7) * (b > 0 ? 1 : 0); }; // un frame (30 fps) en beats

// ---------------------------------------------------------------------
// SCÈNES
// ---------------------------------------------------------------------
const stage = document.getElementById('stage');
const scenes = [];
function addScene(from, to, build, ltOffset = 0) {
  const root = mk(stage, 'div', { left: 0, top: 0, width: W, height: H });
  root.className = 'scene';
  const ctx = build(root);
  scenes.push({ from, to, root, ctx, ltOffset });
}

/* ============ A — COLLAGE + PAN ============ */
function buildA(root, seed, q = [6.75, 7.25, 7.75, 8.25], camShift = 0) {
  const t = TXT.A, anims = [], R = rng(seed);
  const drift = driftLayer(root, seed + 1, 12, .35);
  const cam = mk(root, 'div', { left: 0, top: 0, width: W, height: H });
  const world = mk(cam, 'div'); world.className = 'world';
  const mb = makeMB();

  // --- panneau illustration à gauche (lune / ville, ligne claire)
  let city = '', cx = 0; const RR = rng(seed + 9);
  while (cx < 560) { const bw = 30 + RR() * 50, bh = 80 + RR() * 260; city += `<rect x="${cx}" y="${1080 - bh}" width="${bw}" height="${bh}" fill="none" stroke="#8d88b4" stroke-width="1.4"/>`;
    for (let wy = 1080 - bh + 14; wy < 1070; wy += 22) for (let wx = cx + 7; wx < cx + bw - 6; wx += 12) if (RR() < .35) city += `<rect x="${wx}" y="${wy}" width="5" height="8" fill="#b8b3d8"/>`;
    cx += bw + 4; }
  const panel = svgEl(world, 40, -40, 580, 1160, `
    <defs><linearGradient id="pg${seed}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#E3E1F0"/><stop offset="1" stop-color="#ECEBF2"/></linearGradient></defs>
    <rect width="580" height="1160" fill="url(#pg${seed})"/>
    <circle cx="330" cy="360" r="190" fill="none" stroke="#8d88b4" stroke-width="2"/>
    <circle cx="410" cy="320" r="170" fill="url(#pg${seed})"/>
    <circle cx="330" cy="360" r="232" fill="none" stroke="#b9b5d6" stroke-width="1" stroke-dasharray="3 7"/>
    <path d="M120 700 C 220 640, 300 760, 520 620" fill="none" stroke="#8d88b4" stroke-width="1.6"/>
    <path d="M60 760 L 300 690" stroke="#55526e" stroke-width="1.2"/>
    <path d="M90 520 L 160 590 M150 520 L 90 600" stroke="#55526e" stroke-width="1.4"/>
    <g transform="translate(0,80)">${city}</g>
    <text x="40" y="1110" font-family="Inter" font-size="14" fill="#55526e">→ 夜の街 / all night long</text>
    <text x="440" y="120" font-family="Bodoni Moda" font-size="22" fill="#8d88b4">✦</text>`);
  panel.style.opacity = .75;
  anims.push(lt => tf(panel, { x: kf(lt, [[0, 40], [3, -30, E.outCubic]]), o: .78 }));

  // --- carrés jaune / noir / bleu
  const sqY = mk(world, 'div', { left: 690, top: 150, width: 230, height: 230, background: C.yel, transformOrigin: '50% 50%' });
  const sqK = mk(world, 'div', { left: 780, top: 240, width: 230, height: 230, background: C.ink, transformOrigin: '50% 50%' });
  const sqB = mk(world, 'div', { left: 870, top: 330, width: 240, height: 240, background: C.blue, transformOrigin: '50% 50%', overflow: 'hidden' });
  const inSq = T(sqB, t.inSquare, { x: 18, y: 8, size: 190, font: F.dela, color: C.yel });
  anims.push(lt => {
    popIn(sqY, lt, 0.0, .55, 'scale', { r: (1 - P(lt, 0, .8)) * -25 });
    popIn(sqK, lt, 0.25, .55, 'scale', { r: (1 - P(lt, .25, .8)) * 20 });
    popIn(sqB, lt, 0.5, .55, 'scale', { r: (1 - P(lt, .5, .8)) * -15 });
    rise(inSq, lt, .75, .1, .7, .9);
  });

  // --- grille + billet fantôme
  const grid = svgEl(world, 1230, 300, 560, 400, gridSVG(560, 400, 40, '#CFCDD5', 1.2));
  const ghost = svgEl(world, 1180, 280, 640, 330, ticketSVG(640, 330, '#E4E3E8', '#D3D2D9'), { transformOrigin: '50% 50%' });
  const ghostTxt = T(world, 'MIDNIGHT', { x: 1230, y: 330, size: 92, font: F.bod, color: '#D8D7DD', italic: true });
  anims.push(lt => {
    popIn(ghost, lt, .5, .9, 'fade', { r: -6 });
    rise(ghostTxt, lt, .75, .05, .8, .4);
    popIn(grid, lt, 1.0, .9, 'wipeX');
  });

  // --- ねえ、 (gros, gras) + barre orange
  const bar = mk(world, 'div', { left: 1090, top: 262, width: 600, height: 64, background: C.or, transformOrigin: '0 50%' });
  const barLine = svgEl(world, 1690, 290, 200, 14, `<line x1="0" y1="7" x2="200" y2="7" stroke="${C.ink}" stroke-width="2"/>` +
    Array.from({ length: 14 }, (_, i) => `<rect x="${30 + i * 6}" y="${7 - (2 + (i * 53 % 7))}" width="2.4" height="${2 * (2 + (i * 53 % 7))}" fill="${C.ink}"/>`).join(''));
  const hey = T(world, t.hey, { x: 1100, y: 120, size: 190, font: F.dela });
  anims.push(lt => {
    popIn(bar, lt, 1.0, .7, 'sx');
    popIn(barLine, lt, 1.25, .7, 'wipeX');
    hey.spans.forEach((s, i) => {
      const a = .5 + i * .25, u = clamp((lt - a) / .55);
      setChar(s, { s: u <= 0 ? 0 : E.outBackS(u), r: (1 - E.outExpo(u)) * (i % 2 ? 14 : -14), y: (1 - E.outExpo(u)) * -40, o: u <= 0 ? 0 : 1 });
    });
  });

  // --- 今夜 (contour) : flash orange/bleu puis contour
  const tonight = T(world, t.tonight, { x: 1300, y: 380, size: 230, font: F.goth, w: 900, stroke: `3px ${C.ink}` });
  anims.push(lt => {
    tonight.spans.forEach((s, i) => {
      const a = 2 + i * .25, u = clamp((lt - a) / .5);
      setChar(s, { s: u <= 0 ? 0 : lerp(.6, 1, E.outBackS(u)), o: u <= 0 ? 0 : 1, y: (1 - E.outExpo(u)) * 50 });
      const ph = lt - a;
      s.style.color = ph < .12 ? C.or : ph < .3 ? C.blue : ph < .42 ? C.or : 'transparent';
      s.style.webkitTextStroke = `3px ${C.ink}`;
    });
  });

  // --- losange orange + caractère
  const dia = mk(world, 'div', { left: 1830, top: 330, width: 300, height: 300, transformOrigin: '50% 50%' });
  mk(dia, 'div', { left: 0, top: 0, width: 300, height: 300, background: C.or, boxShadow: `0 0 0 7px ${C.bg}, 0 0 0 10px ${C.or}` });
  const diaTxt = T(world, t.diamond, { x: 1880, y: 380, size: 200, font: F.dela, color: '#fff', css: { textShadow: `0 0 0 #fff` } });
  const under = T(world, t.under, { x: 1905, y: 655, size: 150, font: F.min, w: 600 });
  const tri = svgEl(world, 1958, 820, 44, 30, `<polygon points="22,2 42,28 2,28" fill="${C.yel}" stroke="${C.ink}" stroke-width="1.4"/>`);
  const triCap = mk(world, 'div', { left: 1952, top: 856, fontFamily: F.inter, fontSize: 12, color: '#55555c' }, t.captions[3]);
  const stem = mk(world, 'div', { left: 1978, top: 630, width: 3, height: 0, background: C.ink });
  anims.push(lt => {
    const u = clamp((lt - 2.5) / .7);
    tf(dia, { s: u <= 0 ? 0 : E.outBackS(u), r: lerp(-135, 45, E.outExpo(u)), o: u <= 0 ? 0 : 1 });
    pop(diaTxt, lt, 2.75, .1, .55);
    rise(under, lt, 3.0, .1, .8, .8);
    popIn(tri, lt, 3.25, .5);
    popIn(triCap, lt, 3.5, .5, 'fade');
  });

  // --- légendes
  const cap1 = mk(world, 'div', { left: 1300, top: 690, fontFamily: F.goth, fontSize: 16, color: '#4b4b52', letterSpacing: '.08em' }, t.captions[0]);
  const sig = svgEl(world, 1330, 730, 160, 50, `<path d="M4 40 C 30 10, 60 50, 90 22 S 140 30, 156 6" fill="none" stroke="${C.ink}" stroke-width="1.6"/><path d="M10 46 L 150 30" stroke="${C.ink}" stroke-width="1"/>`);
  prepPath(sig.querySelector('path'));
  const bars1 = svgEl(world, 1830, 760, 13, 18, BARS());
  anims.push(lt => { popIn(cap1, lt, 1.5, .6, 'fade'); drawP(sig.querySelector('path'), P(lt, 1.75, .9, E.inOutCubic)); popIn(bars1, lt, 3.5, .4); });

  // ========== A2 ==========
  // gribouillis noir + 聞かせて (italique gras)
  const squig = svgEl(world, 2120, 330, 150, 260, `<path d="M120 20 C 20 30, 140 70, 50 90 C -20 110, 120 130, 40 160 C -10 180, 110 190, 60 230 C 40 248, 70 255, 90 250" fill="none" stroke="${C.ink}" stroke-width="7" stroke-linecap="round"/>`);
  const sqp = prepPath(squig.querySelector('path'));
  const listen = T(world, t.listen, { x: 2250, y: 410, size: 128, font: F.dela, css: { transform: 'skewX(-10deg)' } });
  const thumb = svgEl(world, 2200, 175, 150, 70, ticketSVG(150, 70, '#1a1a1e', '#3a3a40'));
  const thumbT = mk(world, 'div', { left: 2214, top: 190, fontFamily: F.bod, fontSize: 24, color: '#ddd', fontStyle: 'italic' }, 'Nights');
  const osq = mk(world, 'div', { left: 2420, top: 182, width: 52, height: 52, background: C.or });
  const cap2 = mk(world, 'div', { left: 2400, top: 248, fontFamily: F.inter, fontSize: 12, color: '#55555c' }, t.captions[2]);
  const hline = mk(world, 'div', { left: 2560, top: 470, width: 220, height: 1.5, background: C.ink, transformOrigin: '0 50%' });
  anims.push(lt => {
    drawP(sqp, P(lt, 3.25, .8, E.inOutCubic));
    tf(squig, { x: Math.sin(lt * 3) * 3 });
    slideIn(listen, lt, 3.5, .07, .8, -1.2);
    popIn(thumb, lt, 3.5, .6, 'wipeX'); popIn(thumbT, lt, 3.5, .6, 'fade');
    const os = clamp((lt - 3.75) / .5);
    tf(osq, { s: os <= 0 ? 0 : E.outBackS(os), o: os <= 0 ? 0 : 1 });
    osq.style.background = (Math.floor(lt * 4) % 2) ? C.or : '#3d2a63';
    popIn(cap2, lt, 3.75, .5, 'fade');
    popIn(hline, lt, 4.0, .8, 'sx');
  });

  // ずっと : contour puis remplissage dégradé or
  const alwO = T(world, t.always, { x: 2230, y: 600, size: 230, font: F.goth, w: 900, stroke: `2.5px ${C.ink}`, ls: -.02 });
  const alwF = T(world, t.always, { x: 2230, y: 600, size: 230, font: F.goth, w: 900, ls: -.02,
    grad: `linear-gradient(180deg, ${C.gold} 0%, #FFD58A 45%, ${C.or2} 100%)` });
  const alwCap = mk(world, 'div', { left: 2250, top: 845, fontFamily: F.inter, fontSize: 13, color: '#55555c' }, t.captions[4]);
  const alwLine = mk(world, 'div', { left: 2210, top: 836, width: 30, height: 1.4, background: C.ink });
  anims.push(lt => {
    rise(alwO, lt, 3.75, .125, .9, .5);
    const f = P(lt, 4.25, 1.25, E.inOutCubic);
    alwF.style.clipPath = `inset(0 ${(1 - f) * 100}% 0 0)`;
    alwF.style.opacity = f > 0 ? 1 : 0;
    rise(alwF, lt, 3.75, .125, .9, .5);
    popIn(alwCap, lt, 4.25, .5, 'fade'); popIn(alwLine, lt, 4.25, .5, 'sx');
  });

  // その / 声で / zigzag / 言って
  const small = T(world, t.small, { x: 2790, y: 470, size: 76, font: F.goth, w: 900 });
  const voice = T(world, t.voice, { x: 2920, y: 345, size: 120, font: F.min, w: 400 });
  const zig = svgEl(world, 3010, 360, 360, 230, `<path d="M20 40 C 140 10, 300 0, 330 30 C 350 60, 60 100, 40 130 C 20 160, 320 120, 340 150 C 355 175, 120 200, 60 215" fill="none" stroke="${C.or}" stroke-width="44" stroke-linecap="round" stroke-linejoin="round"/>`);
  const zp = prepPath(zig.querySelector('path'));
  const say = T(world, t.say, { x: 3220, y: 395, size: 128, font: F.min, w: 400 });
  const thumb2 = svgEl(world, 2840, 455, 34, 22, nightImageSVG(34, 22, 11));
  anims.push(lt => {
    pop(small, lt, 4.5, .12, .5);
    popIn(thumb2, lt, 4.5, .4);
    rise(voice, lt, 4.75, .125, .9, .6);
    drawP(zp, P(lt, 5.0, .7, E.inOutCubic));
    rise(say, lt, 5.5, .125, .9, .7);
  });

  // séparateur vertical
  const vline = mk(world, 'div', { left: 3560, top: 330, width: 2.5, height: 440, background: C.ink, transformOrigin: '50% 0' });
  anims.push(lt => popIn(vline, lt, 6.0, .8, 'sy'));

  // ========== A3 : grande citation ==========
  const qt = t.quote;
  const q1 = T(world, qt[0], { x: 3690, y: 240, size: 210, font: F.min, w: 400 });
  const q2 = T(world, qt[1], { x: 4010, y: 455, size: 210, font: F.min, w: 400 });
  const q3 = T(world, qt[2], { x: 3830, y: 670, size: 210, font: F.min, w: 400 });
  const wavy = svgEl(world, 3900, 880, 330, 30, `<path d="M0 15 ${Array.from({ length: 12 }, (_, i) => `L${(i + 1) * 27} ${i % 2 ? 15 : 3}`).join(' ')}" fill="none" stroke="${C.red}" stroke-width="2.4"/>`);
  const wp = prepPath(wavy.querySelector('path'));
  const qnum = mk(world, 'div', { left: 3640, top: 210, fontFamily: F.bod, fontSize: 18, color: '#55555c' }, '“ 01 —');
  anims.push(lt => {
    rise(q1, lt, q[0], .125, 1.0, .5);
    rise(q2, lt, q[1], .125, 1.0, .5);
    rise(q3, lt, q[2], .125, 1.0, .5);
    drawP(wp, P(lt, q[3], .7, E.inOutCubic));
    popIn(qnum, lt, q[0], .5, 'fade');
  });

  sprinkle(world, anims, seed + 5, [680, 60, 2200, 1000], .3, 3.5, 34);
  sprinkle(world, anims, seed + 6, [2100, 120, 3500, 980], 3.4, 6, 30);
  sprinkle(world, anims, seed + 7, [3500, 120, 4700, 980], q[0] - .25, q[3], 16);

  // --- caméra
  const Q = camShift;
  const camAt = lt => ({
    x: kf(lt, [[0, 820], [1.0, 1060, E.inOutCubic], [2.0, 1170, E.lin], [2.5, 1500, E.snap], [3.0, 1560, E.lin], [3.5, 2150, E.snap], [4.5, 2250, E.lin],
      [5.0, 2700, E.snap], [5.5, 2760, E.lin], [6.0, 3080, E.snap], [6.5 + Q, 3150, E.lin], [7.0 + Q, 4080, E.snap], [9.4, 4190, E.outCubic]]),
    y: kf(lt, [[0, 520], [2.0, 525, E.lin], [2.5, 510, E.snap], [3.0, 515, E.lin], [3.5, 540, E.snap], [4.5, 545, E.lin], [5.0, 560, E.snap], [5.5, 560], [6.0, 520, E.snap], [6.5 + Q, 520], [7.0 + Q, 545, E.snap], [9.4, 545]]),
    s: kf(lt, [[0, 1.0], [1.0, 1.04, E.inOutCubic], [2.0, 1.06, E.lin], [2.5, 1.14, E.snap], [3.0, 1.16, E.lin], [3.5, 1.04, E.snap], [4.5, 1.06, E.lin], [5.0, 1.1, E.snap], [5.5, 1.11, E.lin], [6.0, 1.02, E.snap], [6.5 + Q, 1.03, E.lin], [7.0 + Q, 1.0, E.snap], [9.4, 1.1, E.outCubic]]),
    r: kf(lt, [[0, 0], [2.0, -.4, E.lin], [2.5, -1.4, E.snap], [3.0, -1.5], [3.5, .6, E.snap], [4.5, .5], [5.0, -.5, E.snap], [6.0, 0, E.snap], [7.0 + Q, 0, E.snap], [9.4, -1]]),
  });
  return {
    update(lt) {
      for (const a of anims) a(lt);
      const c = camAt(lt), c0 = camAt(lt - DT);
      camT(world, Object.assign({}, c, { s: c.s * pulse(GB, Math.floor(GB) % 4 === 2 ? .018 : .009) }));
      applyMB(cam, mb, (c.x - c0.x) * c.s * .12, (c.y - c0.y) * c.s * .12);
      drift.update(lt, -c.x * .08);
    }
  };
}

/* ============ B — « この夜のすべて » ============ */
function buildB(root, v, seed) {
  const speed = 1;
  const t = TXT.B[v], anims = [];
  const drift = driftLayer(root, seed + 2, 16, .55);
  const cam = mk(root, 'div', { left: 0, top: 0, width: W, height: H });
  const world = mk(cam, 'div'); world.className = 'world';
  const mb = makeMB();
  const S = x => x / speed; // compression éventuelle de la timeline

  // --- intro blanche : flèche verticale + ellipse noire qui monte devenir l'œil
  const arrowV = svgEl(world, 280, 150, 30, 190, `<path d="M15 0 V180 M6 168 L15 182 L24 168" fill="none" stroke="${C.ink}" stroke-width="1.6"/>`);
  const ap = prepPath(arrowV.querySelector('path'));
  const vtxt = mk(world, 'div', { left: 300, top: 160, fontFamily: F.goth, fontSize: 12, color: '#55555c', writingMode: 'vertical-rl', letterSpacing: '.2em' }, '夜のはじまり');
  const odot = svgEl(world, 270, 140, 24, 10, `<circle cx="5" cy="5" r="4" fill="${C.or}"/><circle cx="17" cy="5" r="4" fill="${C.ink}"/>`);
  const ell = mk(world, 'div', { left: 0, top: 0, width: 170, height: 96, borderRadius: '50%', background: C.ink });

  // --- B1
  const eye = svgEl(world, 690, 380, 170, 80, eyeSVG(170, 80));
  const eyeCap = mk(world, 'div', { left: 700, top: 470, fontFamily: F.inter, fontSize: 10, color: '#55555c', whiteSpace: 'nowrap' }, '[ still is the time of night? ]');
  const eyeW = T(world, t.eye, { x: 880, y: 255, size: 220, font: F.min, w: 400 });
  const arcL = svgEl(world, 560, 210, 160, 420, `<path d="M140 30 C 40 70, 20 300, 110 390" fill="none" stroke="${C.or}" stroke-width="40" stroke-linecap="round"/>`);
  const arcR = svgEl(world, 1380, 230, 180, 420, `<path d="M40 30 C 150 120, 150 300, 20 380" fill="none" stroke="${C.or}" stroke-width="40" stroke-linecap="round"/>`);
  const aLp = prepPath(arcL.querySelector('path')), aRp = prepPath(arcR.querySelector('path'));
  const flower = svgEl(world, 700, 520, 60, 60, FLOWER(30));
  const idx = mk(world, 'div', { left: 380, top: 220, fontFamily: F.bod, fontSize: 62, color: C.ink }, `<span style="color:${C.or}">#</span>${t.idx.slice(1)}`);
  const idxL = svgEl(world, 382, 300, 210, 30, tinyLines(210, 4));
  const ofW = T(world, t.of, { x: 470, y: 560, size: 150, font: F.min, w: 600, color: C.or });
  const blobs = svgEl(world, 440, 720, 260, 60, blobRow(8, 26));
  const these = T(world, t.these, { x: 760, y: 700, size: 150, font: F.dela });
  const gridO = svgEl(world, 300, 800, 200, 200, gridSVG(200, 200, 25, '#F3B27A', 1.2));
  const gridC = svgEl(world, 870, 470, 260, 200, gridSVG(260, 200, 26, '#DAD9DF', 1));
  const date = mk(world, 'div', { left: 1090, top: 870, fontFamily: F.bod, fontSize: 22, color: C.ink, letterSpacing: '.05em' }, '2026 / 12 / 09');
  const settings = svgEl(world, 1040, 840, 200, 26, tinyLines(200, 3));
  const odot2 = mk(world, 'div', { left: 1560, top: 520, width: 44, height: 44, borderRadius: '50%', background: C.or });
  const smallQ = mk(world, 'div', { left: 1450, top: 640, fontFamily: F.inter, fontSize: 11, color: '#55555c', lineHeight: 1.4 }, 'if you\'re brave enough to say goodbye,<br>night will reward you with a new hello');

  anims.push(lt => {
    drawP(ap, P(lt, 0.05, .5, E.inOutCubic)); popIn(vtxt, lt, .15, .5, 'fade'); popIn(odot, lt, .1, .4);
    // ellipse : du bas → pupille de l'œil
    const u = P(lt, S(0.25), S(0.5), E.inOutQuart);
    const ex = lerp(380, 690 + 85 - 85 * lerp(1, .33, u), u), ey = lerp(930, 380 + 40 - 48 * lerp(1, .6, u), u);
    tf(ell, { x: ex, y: ey, sx: lerp(1, .33, u), sy: lerp(1, .6, u), o: lt < S(0.75) ? 1 : 0 });
    ell.style.transformOrigin = '0 0';
    const eu = clamp((lt - S(0.75)) / .45);
    tf(eye, { s: eu <= 0 ? 0 : E.outBackS(eu), o: eu <= 0 ? 0 : 1 });
    eye.querySelector('.pupil').setAttribute('cx', 85 + Math.sin(lt * 2.4) * 14);
    popIn(eyeCap, lt, S(1), .5, 'fade');
    eyeW.spans.forEach((s, i) => {
      const a = S(0.75) + i * .12, uu = clamp((lt - a) / .7);
      setChar(s, { y: (1 - E.outExpo(uu)) * 120, o: uu <= 0 ? 0 : 1, blur: (1 - E.outExpo(uu)) * 8 });
      s.style.background = (lt - a) > 0 && (lt - a) < .25 ? `linear-gradient(180deg, ${C.blue} 0 30%, ${C.or} 30% 55%, transparent 55%)` : 'none';
      s.style.webkitBackgroundClip = 'text';
      s.style.color = (lt - a) > 0 && (lt - a) < .25 ? 'transparent' : C.ink;
    });
    drawP(aLp, P(lt, S(1), .6, E.outCubic)); drawP(aRp, P(lt, S(1.25), .6, E.outCubic));
    popIn(flower, lt, S(1), .5, 'scale', { r: lt * 40 });
    popIn(idx, lt, S(1.25), .6, 'up'); popIn(idxL, lt, S(1.5), .6, 'wipeX');
    rise(ofW, lt, S(1.75), .125, .8, .6);
    popIn(blobs, lt, S(1.5), .6, 'wipeX');
    glitch(these, lt, S(2.25), .125, .5);
    popIn(gridO, lt, S(2), .7, 'wipeY'); popIn(gridC, lt, S(1.25), .9, 'fade');
    popIn(date, lt, S(2.25), .6, 'up'); popIn(settings, lt, S(2.25), .6, 'wipeX');
    popIn(odot2, lt, S(1.5), .5); popIn(smallQ, lt, S(1.5), .5, 'fade');
  });

  // --- B2 : bloc image nuit + 夜
  const img = svgEl(world, 1110, 860, 480, 210, nightImageSVG(480, 210, seed));
  const night = T(world, t.night, { x: 1250, y: 820, size: 250, font: F.dela,
    grad: `linear-gradient(180deg, #FF8A00 10%, #FFB347 50%, #C24B00 100%)` });
  const nightO = T(world, t.night, { x: 1250, y: 820, size: 250, font: F.dela, stroke: `2px ${C.ink}` });
  const num = mk(world, 'div', { left: 1630, top: 930, fontFamily: F.bod, fontSize: 52, color: C.or }, t.num);
  const numThumb = svgEl(world, 1780, 940, 60, 40, nightImageSVG(60, 40, seed + 3));
  const numArrow = svgEl(world, 1830, 900, 22, 22, ARROW(22, C.ink, 2), { transform: 'rotate(90deg)' });
  const numL = svgEl(world, 1640, 1000, 220, 20, tinyLines(220, 3));
  const we = T(world, t.we, { x: 1150, y: 1090, size: 150, font: F.min, w: 400 });
  const weBar = mk(world, 'div', { left: 1300, top: 1205, width: 300, height: 26, background: C.or, transformOrigin: '0 50%' });
  const been = T(world, t.been, { x: 880, y: 1205, size: 84, font: F.min, w: 400 });
  const meta = svgEl(world, 820, 900, 200, 40, tinyLines(200, 5));
  const metaD = mk(world, 'div', { left: 880, top: 950, fontFamily: F.bod, fontSize: 18 }, '2026/12/09');
  anims.push(lt => {
    popIn(img, lt, S(3), .7, 'wipeX');
    night.spans.forEach((s, i) => {
      const a = S(3.25), uu = clamp((lt - a) / .6);
      setChar(s, { y: (1 - E.outExpo(uu)) * -80, o: uu <= 0 ? 0 : 1, sc: lerp(1.3, 1, E.outExpo(uu)) });
    });
    nightO.spans.forEach((s, i) => { const uu = clamp((lt - S(3.25)) / .6); setChar(s, { y: (1 - E.outExpo(uu)) * -80, o: uu <= 0 ? 0 : 1, sc: lerp(1.3, 1, E.outExpo(uu)) }); });
    // glitch de découpe horizontale sur 夜
    const g = lt - S(3.25);
    night.style.clipPath = g > 0 && g < .5 ? `inset(${(rng(Math.floor(lt * 20))() * 50).toFixed(0)}% 0 0 0)` : 'none';
    popIn(num, lt, S(3.5), .6, 'up'); popIn(numThumb, lt, S(3.5), .5); popIn(numArrow, lt, S(3.5), .5); popIn(numL, lt, S(3.5), .6, 'wipeX');
    rise(we, lt, S(3.75), .125, .8, .6);
    popIn(weBar, lt, S(4), .7, 'sx');
    rise(been, lt, S(4.25), .12, .8, .6);
    popIn(meta, lt, S(3.25), .6, 'wipeX'); popIn(metaD, lt, S(3.25), .6, 'fade');
  });

  // --- B3 : 踊って & 揺れて + icônes reliées
  const icon = (kind, col) => kind === 'note'
    ? `<path d="M30 8 V52 M30 8 L56 2 V44" fill="none" stroke="${col}" stroke-width="7" stroke-linecap="round"/><ellipse cx="20" cy="54" rx="12" ry="9" fill="${col}"/><ellipse cx="46" cy="46" rx="12" ry="9" fill="${col}"/>`
    : `<path d="M44 6 A26 26 0 1 0 58 48 A20 20 0 1 1 44 6Z" fill="${col}"/>`;
  const ic1 = svgEl(world, 1020, 1395, 64, 64, icon(t.icon, C.ink));
  const ic2 = svgEl(world, 1580, 1600, 64, 64, icon(t.icon, C.or));
  const curve = svgEl(world, 1040, 1450, 560, 200, `<path d="M20 10 C 40 160, 300 60, 360 130 S 520 170, 545 165" fill="none" stroke="#45454c" stroke-width="1.6"/>`);
  const cp = prepPath(curve.querySelector('path'));
  const w1 = T(world, t.w1, { x: 1110, y: 1325, size: 175, font: F.min, w: 400 });
  const amp = T(world, t.amp || '・', { x: 1400, y: 1500, size: 120, font: F.bod, italic: true, color: C.or });
  const w2 = T(world, t.w2, { x: 1170, y: 1610, size: 175, font: F.min, w: 400 });
  const blk = mk(world, 'div', { left: 1150, top: 1620, width: 0, height: 180, background: C.ink });
  const tick = mk(world, 'div', { left: 1135, top: 1620, width: 18, height: 170, background: C.ink });
  const lineL = mk(world, 'div', { left: 880, top: 1330, width: 1.6, height: 380, background: C.ink, transformOrigin: '50% 0' });
  const lineR = mk(world, 'div', { left: 1800, top: 1300, width: 1.6, height: 330, background: C.ink, transformOrigin: '50% 0' });
  const beenS = mk(world, 'div', { left: 770, top: 1330, fontFamily: F.min, fontSize: 28 }, t.been);
  const spark = svgEl(world, 1830, 1650, 34, 34, `<path d="M17 0 L21 13 L34 17 L21 21 L17 34 L13 21 L0 17 L13 13Z" fill="${C.or}"/>`);
  anims.push(lt => {
    popIn(ic1, lt, S(4.75), .5, 'scale', { r: Math.sin(lt * 3) * 8 });
    rise(w1, lt, S(4.75), .125, .9, .55);
    drawP(cp, P(lt, S(5), .9, E.inOutCubic));
    popIn(ic2, lt, S(5.5), .5, 'scale', { r: Math.sin(lt * 3 + 1) * 10 });
    pop(amp, lt, S(5.5), .1, .55);
    // révélation de w2 par un bloc noir qui balaie
    const bw = kf(lt, [[S(5.75), 0], [S(6), 620, E.outExpo], [S(6.5), 620], [S(7), 0, E.inOutQuart]]);
    const bl = kf(lt, [[S(6.5), 1150], [S(7), 1770, E.inOutQuart]]);
    blk.style.width = bw + 'px'; blk.style.left = bl + 'px';
    w2.style.clipPath = `inset(0 ${lt < S(6.5) ? 100 : 0}% 0 0)`;
    popIn(tick, lt, S(5.75), .4, 'sy');
    popIn(lineL, lt, S(5), .9, 'sy'); popIn(lineR, lt, S(5), .9, 'sy');
    beenS.style.display = 'none'; popIn(spark, lt, S(6), .5, 'scale', { r: lt * 60 });
  });

  // coin orange (écran)
  const wedge = svgEl(root, 0, H - 520, 520, 520, `<path d="M0 0 C 0 300, 220 520, 520 520 L0 520Z" fill="${C.or}"/>`, { transformOrigin: '0 100%' });
  anims.push(lt => { const u = P(lt, S(5.25), .9, E.outExpo) - P(lt, S(7), .5, E.inCubic); tf(wedge, { s: Math.max(0, u) * .75, o: u > 0 ? 1 : 0 }); });

  sprinkle(world, anims, seed + 11, [250, 150, 1700, 1000], S(0.75), S(2.5), 30);
  sprinkle(world, anims, seed + 12, [800, 780, 1950, 1300], S(3), S(4.5), 18);
  sprinkle(world, anims, seed + 13, [700, 1250, 1950, 1800], S(4.75), S(6.25), 16);

  const camAt = lt => ({
    x: kf(lt, [[0, 820], [.75, 820], [1.25, 980, E.outExpo], [1.75, 930], [2.75, 960], [3.25, 1380, E.inOutQuint], [4.25, 1300], [4.75, 1400, E.inOutQuint], [7.25, 1360, E.outCubic]]),
    y: kf(lt, [[0, 560], [.75, 560], [1.25, 450, E.outExpo], [1.75, 520], [2.75, 640], [3.25, 1010, E.inOutQuint], [4.25, 1060], [4.75, 1480, E.inOutQuint], [7.25, 1500, E.outCubic]]),
    s: kf(lt, [[0, 1], [.75, 1], [1.25, 1.35, E.outExpo], [1.75, 1.06], [2.75, 1.0], [3.25, 1.08, E.inOutQuint], [4.25, 1.0], [4.75, 1.02, E.inOutQuint], [7.25, 1.1, E.outCubic]]),
    r: kf(lt, [[0, 0], [1.25, -1.5, E.outExpo], [2.75, 0.5], [4.25, 0], [7.25, 1]]),
  });
  return {
    update(lt) {
      for (const a of anims) a(lt);
      const c = camAt(lt), c0 = camAt(lt - DT);
      camT(world, Object.assign({}, c, { s: c.s * pulse(GB, Math.floor(GB) % 4 === 2 ? .018 : .009) }));
      applyMB(cam, mb, (c.x - c0.x) * c.s * .12, (c.y - c0.y) * c.s * .12);
      drift.update(lt, -c.x * .05);
    }
  };
}

/* ============ C — cadre gris + écriture à la main ============ */
function buildC(root) {
  const t = TXT.C, anims = [];
  root.style.background = '#46454B';
  const frame = mk(root, 'div', { left: 150, top: 0, width: 1640, height: H, overflow: 'hidden', background: 'linear-gradient(180deg,#BDBDC1 0%,#A6A6AB 100%)' });
  const band = mk(frame, 'div', { left: 300, top: -400, width: 900, height: 2200, background: 'linear-gradient(90deg, rgba(255,255,255,0) 0%, rgba(255,255,255,.22) 50%, rgba(255,255,255,0) 100%)', transform: 'rotate(38deg)' });
  const world = mk(frame, 'div'); world.className = 'world';
  const ghost = svgEl(world, 420, 200, 760, 400, ticketSVG(760, 400, 'rgba(90,90,96,.18)', 'rgba(60,60,66,.22)'), { transform: 'rotate(-16deg)' });
  const ghostT = mk(world, 'div', { left: 470, top: 250, fontFamily: F.min, fontSize: 120, color: 'rgba(60,60,66,.22)', transform: 'rotate(-16deg)' }, '夜の街');
  const hw = svgEl(world, 560, 260, 640, 330, `<path d="M0 320 C 80 200, 150 90, 200 40 C 230 10, 240 60, 230 160 C 228 200, 226 230, 232 236 C 250 120, 290 20, 320 30 C 345 40, 330 170, 335 232 C 350 120, 390 20, 420 32 C 445 44, 430 170, 436 232 C 452 120, 492 24, 520 34 C 544 44, 528 160, 532 228" fill="none" stroke="${C.ink}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/>
     <path d="M600 40 C 604 90, 600 150, 596 190" fill="none" stroke="${C.ink}" stroke-width="7" stroke-linecap="round"/><circle cx="594" cy="228" r="6" fill="${C.ink}"/>`);
  const hp = prepPath(hw.querySelectorAll('path')[0]), hp2 = prepPath(hw.querySelectorAll('path')[1]); const hdot = hw.querySelector('circle');
  const and = T(world, t.and, { x: 300, y: 640, size: 110, font: F.min, w: 400 });
  const sub = mk(world, 'div', { left: 330, top: 768, fontFamily: F.goth, fontSize: 20, color: '#2d2d32', letterSpacing: '.1em' }, t.sub);
  const subL = mk(world, 'div', { left: 300, top: 800, width: 400, height: 1.4, background: C.ink, transformOrigin: '0 50%' });
  const arr = svgEl(world, 1260, 700, 200, 200, `<path d="M180 180 L 20 20 M20 130 V20 H130" fill="none" stroke="${C.ink}" stroke-width="18" stroke-linecap="square"/>`);
  const arrP = prepPath(arr.querySelector('path'));
  const num = mk(world, 'div', { left: 1450, top: 520, fontFamily: F.bod, fontSize: 60, color: 'rgba(40,40,44,.5)' }, '#01');
  const lines = svgEl(world, 180, 870, 260, 40, tinyLines(260, 5, '#2d2d32'));
  const bars = svgEl(world, 470, 880, 13, 18, BARS());
  const sideArrow = mk(world, 'div', { left: 1380, top: 380, width: 120, height: 1.5, background: C.ink });
  // HUD fixe
  const hud = svgEl(root, 0, 0, W, H, `<g fill="${C.ink}" font-family="Inter" font-size="12">
     <rect x="240" y="40" width="1.5" height="1000" fill="rgba(0,0,0,.35)"/><rect x="1680" y="40" width="1.5" height="1000" fill="rgba(0,0,0,.35)"/>
     <text x="1730" y="30" fill="#1b1b1e">* : !</text><rect x="1700" y="1036" width="40" height="14"/><text x="1750" y="1048">↖</text>
     <text x="172" y="1048">✱ ∷</text><rect x="900" y="16" width="16" height="2" fill="#333"/></g>`);
  anims.push(lt => {
    popIn(ghost, lt, 0, .6, 'fade', { r: -16 + lt * 1.5 }); popIn(ghostT, lt, .05, .6, 'fade', { r: -16 + lt * 1.5 });
    drawP(hp, P(lt, 0, 1.0, E.inOutCubic)); drawP(hp2, P(lt, 1.0, .25, E.outCubic)); hdot.style.opacity = lt > 1.25 ? 1 : 0;
    rise(and, lt, 0, .125, .8, .6); popIn(sub, lt, .25, .5, 'fade'); popIn(subL, lt, .25, .6, 'sx');
    drawP(arrP, P(lt, .25, .6, E.outCubic));
    popIn(num, lt, .5, .5, 'fade'); popIn(lines, lt, .25, .5, 'wipeX'); popIn(bars, lt, .5, .4); popIn(sideArrow, lt, .5, .5, 'sx');
    tf(band, { x: lt * 40, r: 38 });
  });
  const camAt = lt => ({ x: kf(lt, [[0, 820], [1.5, 860, E.lin]]), y: kf(lt, [[0, 520], [1.0, 540, E.lin], [1.5, 280, E.inExpo]]), s: kf(lt, [[0, 1], [1.0, 1.1, E.outCubic], [1.5, 1.35, E.inExpo]]), r: kf(lt, [[0, -1], [1.5, 1.5]]) });
  const white = mk(root, 'div', { left: 0, top: 0, width: W, height: H, background: '#F1F1F3', opacity: 0 });
  const mb = makeMB();
  return {
    update(lt) {
      for (const a of anims) a(lt);
      const c = camAt(lt), c0 = camAt(lt - DT);
      world.style.transform = `translate(${820}px,${540}px) rotate(${c.r}deg) scale(${c.s}) translate(${-c.x}px,${-c.y}px)`;
      applyMB(frame, mb, 0, (c.y - c0.y) * c.s * .15);
      // le cadre s'élargit et blanchit pour entrer dans la scène 3D
      const g = P(lt, 1.0, .5, E.inCubic);
      frame.style.left = lerp(150, 0, g) + 'px'; frame.style.width = lerp(1640, W, g) + 'px';
      white.style.opacity = g * .95;
    }
  };
}

/* ============ D — scène 3D de cartes ============ */
function buildD(root, seed) {
  const t = TXT.D, anims = [], R = rng(seed);
  root.style.background = '#C8C8CC';
  const persp = mk(root, 'div', { left: 0, top: 0, width: W, height: H, perspective: '1150px', perspectiveOrigin: '50% 46%', overflow: 'hidden' });
  const world = mk(persp, 'div', { left: W / 2, top: H / 2, width: 0, height: 0, transformStyle: 'preserve-3d' });
  // ciel / fond
  const sky = mk(world, 'div', { left: -14000, top: -9000, width: 28000, height: 9000, background: 'linear-gradient(180deg,#7E7E84 0%,#A9A9AE 55%,#DADADD 100%)', transform: 'translateZ(-6000px)' });
  for (let i = 0; i < 26; i++) {
    const w = 700 + R() * 900;
    const g = svgEl(sky, 9000 + R() * 10000, 3500 + R() * 4500, w, w * .5, ticketSVG(w, w * .5, 'rgba(60,60,66,.16)', 'rgba(50,50,56,.12)'), { transform: `rotate(${R() * 360}deg)` });
  }
  // sol
  const floor = mk(world, 'div', { left: -10000, top: -10000, width: 20000, height: 20000, backgroundImage: 'radial-gradient(ellipse at 50% 50%, rgba(250,250,251,1) 0%, rgba(238,238,240,.96) 22%, rgba(218,218,222,.9) 45%, rgba(189,189,194,1) 70%), repeating-linear-gradient(0deg, rgba(0,0,0,.07) 0 2px, transparent 2px 400px), repeating-linear-gradient(90deg, rgba(0,0,0,.07) 0 2px, transparent 2px 400px)', backgroundColor: '#E6E6E9', transform: 'rotateX(90deg)', transformStyle: 'preserve-3d' });
  // cartes
  const CW = 580, CH = 330;
  const conf = [
    { x: 0, z: 0, ry: 0, at: 0 }, { x: -760, z: -360, ry: 14, at: .5 }, { x: 760, z: -320, ry: -12, at: .75 },
    { x: -1450, z: -900, ry: 18, at: 1.0 }, { x: 1450, z: -850, ry: -16, at: 1.25 }, { x: 980, z: -1500, ry: -4, at: 2.0 },
  ];
  const cards = conf.map((c, i) => {
    const e = mk(world, 'div', { left: -CW / 2, top: -CH / 2, width: CW, height: CH, background: 'linear-gradient(160deg,#2E2E33 0%,#1E1E22 60%,#26252a 100%)', border: `2px solid ${C.or}`, overflow: 'hidden', transformOrigin: '50% 100%' });
    mk(e, 'div', { left: 24, top: 10, fontFamily: F.min, fontSize: 150, color: 'rgba(255,255,255,.07)', lineHeight: 1 }, '夜の街');
    svgEl(e, 380, 30, 180, 80, ticketSVG(180, 80, 'rgba(255,255,255,.04)', 'rgba(255,255,255,.08)'));
    mk(e, 'div', { left: 0, top: 0, width: CW, height: CH, background: 'linear-gradient(115deg, rgba(255,255,255,0) 40%, rgba(255,255,255,.06) 50%, rgba(255,255,255,0) 60%)' });
    const len = [...t.cards[i]].length;
    mk(e, 'div', { left: 0, top: 0, width: CW, height: CH, display: 'flex', alignItems: 'center', justifyContent: 'center', fontFamily: F.min, fontSize: len > 8 ? 42 : len > 5 ? 60 : 92, color: '#F4F4F6', letterSpacing: '.04em', whiteSpace: 'nowrap' }, t.cards[i]);
    const ast = svgEl(e, CW - 110, CH - 110, 84, 84, ASTER(42, C.or, 8));
    const sh = mk(floor, 'div', { left: 10000 + c.x - CW * .55, top: 10000 + c.z - 30, width: CW * 1.1, height: 120, background: 'radial-gradient(ellipse at 50% 50%, rgba(0,0,0,.28) 0%, rgba(0,0,0,0) 70%)' });
    return { e, c, ast, sh };
  });
  const capt = mk(world, 'div', { left: -200, top: 0, width: 400, textAlign: 'center', fontFamily: F.min, fontSize: 22, color: '#2a2a2e', transform: `translate3d(${conf[5].x}px,-40px,${conf[5].z}px)` }, t.caption);
  // bâtons orange / bleus volants
  const sticks = [];
  for (let i = 0; i < 46; i++) {
    const blue = i % 9 === 0, flat = i % 7 === 3;
    const len = flat ? 150 : 260 + R() * 420, th = flat ? 46 : (blue ? 7 : 5 + R() * 6);
    const e = mk(world, 'div', { left: -th / 2, top: -len / 2, width: th, height: len, background: blue ? C.blue : C.or, transformStyle: 'preserve-3d' });
    sticks.push({ e, x: -1600 + R() * 3600, y: -1100 + R() * 1000, z: -1900 + R() * 2100, rx: R() * 360, ry: R() * 360, rz: R() * 360, v: (R() - .5) * 140, at: Math.round((2.25 + R() * 1.0) * 8) / 8, dir: R() * 6.28 });
  }
  const dots = [];
  for (let i = 0; i < 5; i++) dots.push({ e: mk(world, 'div', { left: -16, top: -16, width: 32, height: 32, borderRadius: '50%', background: C.blue }), x: -900 + R() * 2600, y: -900 + R() * 700, z: -1600 + R() * 1500, at: Math.round((2.5 + R() * .75) * 4) / 4 });
  // étiquettes du haut (écran)
  const burst = svgEl(root, 880, 14, 140, 140, STARBURST(70, 18), { transformOrigin: '50% 50%' });
  const labels = t.labels.map((l, i) => T(root, l, { x: [230, 850, 1430][i], y: [64, 54, 74][i], size: 64, font: F.min, w: 400, color: '#1d1d21' }));
  const sayLbl = T(root, '言って ・ 好き ・ って', { x: 150, y: 170, size: 26, font: F.goth, w: 700, color: '#1d1d21' });
  const hud = svgEl(root, 0, 0, W, H, `<g fill="${C.ink}" font-family="Inter" font-size="12">
     <rect x="36" y="40" width="1.2" height="1000" fill="rgba(0,0,0,.4)"/><rect x="1884" y="40" width="1.2" height="1000" fill="rgba(0,0,0,.4)"/>
     <text x="1872" y="34">!</text><text x="22" y="1050">✱ ∷</text><rect x="1820" y="1038" width="34" height="12"/><text x="1862" y="1049">↖</text>
     <rect x="940" y="1046" width="22" height="2" fill="#333"/></g>`);

  anims.push(lt => {
    cards.forEach(({ e, c, ast, sh }, i) => {
      const u = clamp((lt - c.at) / .55);
      const drop = (1 - E.outBack(u)) * -500;
      e.style.transform = `translate3d(${c.x}px,${-CH / 2 - 70 + drop}px,${c.z}px) rotateY(${c.ry + Math.sin(lt * .9 + i) * 2}deg) rotateX(${(1 - E.outExpo(u)) * 50}deg)`;
      e.style.opacity = u <= 0 ? 0 : clamp(u * 3);
      ast.style.transform = `rotate(${lt * 50 + i * 20}deg)`;
      sh.style.opacity = clamp(u * 2);
    });
    capt.style.opacity = P(lt, 2.75, .6);
    sticks.forEach(s => {
      const u = clamp((lt - s.at) / .5), k = lt - s.at;
      if (u <= 0) { s.e.style.opacity = 0; return; }
      s.e.style.opacity = 1;
      const fly = (1 - E.outExpo(u)) * 900;
      s.e.style.transform = `translate3d(${s.x + Math.cos(s.dir) * fly}px,${s.y - fly * .6}px,${s.z + Math.sin(s.dir) * fly}px) rotateX(${s.rx + k * s.v}deg) rotateY(${s.ry + k * s.v * .6}deg) rotateZ(${s.rz}deg) scaleY(${E.outExpo(u)})`;
    });
    dots.forEach(d => { const u = clamp((lt - d.at) / .4); d.e.style.opacity = u > 0 ? 1 : 0; d.e.style.transform = `translate3d(${d.x}px,${d.y}px,${d.z}px) scale(${E.outBackS(u)})`; });
    labels.forEach((l, i) => glitch(l, lt, .25 + i * .25, .125, .5));
    const bu = clamp((lt - 2.5) / .5); tf(burst, { s: bu <= 0 ? 0 : E.outBackS(bu) * (1 + Math.sin(lt * 9) * .04), r: lt * 30, o: bu > 0 ? 1 : 0 });
    typeOn(sayLbl, lt, 2.5, .0625);
  });

  const camAt = lt => ({
    x: kf(lt, [[0, 0], [.75, 0, E.outExpo], [1.5, 260], [2.0, -40, E.inOutQuint], [2.5, 120, E.outExpo], [3.0, 520], [3.75, 900, E.inOutQuart]]),
    y: kf(lt, [[0, -700], [.75, -260, E.outExpo], [3.75, -250]]),
    z: kf(lt, [[0, 1900], [.75, 560, E.outExpo], [1.5, 700], [2.0, -140, E.inOutQuint], [2.5, 520, E.outExpo], [3.0, 360], [3.75, -900, E.inOutQuart]]),
    rx: kf(lt, [[0, 32], [.75, 6, E.outExpo], [2.0, 2], [2.5, 5, E.outExpo], [3.75, 3]]),
    ry: kf(lt, [[0, 0], [.75, 0], [1.5, -10], [2.0, 0, E.inOutQuint], [2.5, -8, E.outExpo], [3.0, -14], [3.75, -4, E.inOutQuart]]),
  });
  const mb = makeMB();
  return {
    update(lt) {
      for (const a of anims) a(lt);
      const c = camAt(lt), c0 = camAt(lt - DT);
      world.style.transform = `rotateX(${-c.rx}deg) rotateY(${c.ry}deg) translate3d(${-c.x}px,${-c.y}px,${-c.z}px)`;
      const vx = (c.x - c0.x) + (c.ry - c0.ry) * 18, vz = (c.z - c0.z);
      applyMB(persp, mb, vx * .14 + vz * .02, (c.y - c0.y) * .12 + vz * .01);
    }
  };
}

/* ============ FIN — carte titre ============ */
function buildEnd(root) {
  root.style.background = '#1C1B1F';
  const title = T(root, TXT.END.title, { x: 0, y: 470, size: 74, font: F.min, w: 400, color: '#ECECEE', ls: .32, css: { width: W + 'px', textAlign: 'center' } });
  const sub = mk(root, 'div', { left: 0, top: 600, width: W, textAlign: 'center', fontFamily: F.inter, fontSize: 18, letterSpacing: '.3em', color: '#8a8a92' }, TXT.END.sub);
  const ln = mk(root, 'div', { left: 880, top: 578, width: 160, height: 1, background: '#555', transformOrigin: '50% 50%' });
  return {
    update(lt) {
      title.spans.forEach((s, i) => { const u = clamp((lt - .15 - i * .045) / 1.2); setChar(s, { o: E.outCubic(u), blur: (1 - E.outExpo(u)) * 10, y: (1 - E.outExpo(u)) * 10 }); });
      popIn(sub, lt, .9, 1, 'fade'); popIn(ln, lt, .7, 1.2, 'sx');
      root.style.opacity = 1 - P(lt, 3.2, .8, E.inCubic);
    }
  };
}

// ---------------------------------------------------------------------
// TIMELINE (en beats)
// ---------------------------------------------------------------------
addScene(0, 9.25, r => buildA(r, 101));
addScene(9.25, 16.5, r => buildB(r, 0, 201));
addScene(16.5, 18, r => buildC(r));
addScene(18, 21.75, r => buildD(r, 301));
addScene(21.75, 29, r => buildB(r, 1, 401));
addScene(29, 36, r => buildA(r, 501, [6.25, 6.75, 7.25, 7.5], -.5), -1); // lt = b - 28
addScene(36, 40, r => buildEnd(r));            // pile sur le changement de section (92.5 s)

const scenesWrap = stage;
// effet global : flou de sortie de A' + éclair blanc aux coupes
const flash = mk(stage, 'div', { left: 0, top: 0, width: W, height: H, background: '#fff', opacity: 0, pointerEvents: 'none' });
const grain = mk(stage, 'div', { left: 0, top: 0, width: W, height: H, pointerEvents: 'none', opacity: .05, mixBlendMode: 'multiply',
  backgroundImage: `url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='240' height='240'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2' stitchTiles='stitch'/></filter><rect width='240' height='240' filter='url(%23n)'/></svg>")` });

let GB = 0;
function renderAt(tSec) {
  const b = tSec / B; GB = b;
  for (const s of scenes) {
    const on = b >= s.from && b < s.to;
    s.root.style.display = on ? 'block' : 'none';
    if (on) s.ctx.update(b - s.from - s.ltOffset);
  }
  // sortie floue de la dernière section A
  const A2 = scenes[5];
  const ob = clamp((b - 35.55) / .45);
  A2.root.style.filter = ob > 0 ? `blur(${(E.inCubic(ob) * 40).toFixed(1)}px)` : 'none';
  A2.root.style.transform = `scale(${1 + E.inCubic(ob) * .08})`;
  // éclairs aux coupes franches
  const cuts = [9.25, 16.5, 18, 21.75, 29];
  let f = 0; for (const c of cuts) { const d = b - c; if (d >= 0 && d < .35) f = Math.max(f, (1 - d / .35) * .55); }
  flash.style.opacity = f;
  grain.style.backgroundPosition = `${(Math.floor(b * 15) * 73) % 240}px ${(Math.floor(b * 15) * 37) % 240}px`;
}

// ---------------------------------------------------------------------
// INIT : polices, puis mode rendu ou mode aperçu (lecture temps réel)
// ---------------------------------------------------------------------
const ALLTXT = JSON.stringify(TXT) + GLYPHS + 'MIDNIGHT Nights 0123456789#/.—“ ';
window.DURATION = DURATION; window.AUDIO_START = AUDIO_START; window.renderAt = renderAt;
window.ready = (async () => {
  const fams = ['Shippori Mincho', 'Dela Gothic One', 'Zen Kaku Gothic New', 'Bodoni Moda', 'Inter'];
  const loads = [];
  for (const f of fams) for (const w of [400, 600, 700, 800, 900]) loads.push(document.fonts.load(`${w} 40px "${f}"`, ALLTXT).catch(() => {}));
  loads.push(document.fonts.load(`italic 400 40px "Bodoni Moda"`, ALLTXT).catch(() => {}));
  await Promise.all(loads); await document.fonts.ready;
  renderAt(0);
  return true;
})();

if (!location.search.includes('render')) {
  // aperçu : mise à l'échelle + lecture synchronisée avec l'audio
  const fit = () => { const k = Math.min(innerWidth / W, innerHeight / H); stage.style.transform = `scale(${k})`; };
  addEventListener('resize', fit); fit();
  const ui = document.getElementById('ui'); ui.style.display = 'block';
  const audio = document.getElementById('audio'), scrub = document.getElementById('scrub'), tc = document.getElementById('tc');
  let playing = false, t0 = 0, tStart = 0, cur = 0;
  document.getElementById('play').onclick = () => {
    playing = !playing;
    if (playing) { tStart = cur; t0 = performance.now(); audio.currentTime = cur; audio.play().catch(() => {}); } else audio.pause();
  };
  scrub.oninput = () => { cur = scrub.value * DURATION; tStart = cur; t0 = performance.now(); audio.currentTime = cur; renderAt(cur); };
  const loop = () => {
    if (playing) { cur = audio.paused ? tStart + (performance.now() - t0) / 1000 : audio.currentTime; if (cur >= DURATION) { cur = 0; tStart = 0; t0 = performance.now(); audio.currentTime = 0; } scrub.value = cur / DURATION; renderAt(cur); }
    tc.textContent = cur.toFixed(2) + ' s · beat ' + (cur / B).toFixed(2);
    requestAnimationFrame(loop);
  };
  window.ready.then(loop);
}
