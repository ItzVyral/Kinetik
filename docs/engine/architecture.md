# Architecture de Kinetik

## 1. Choix de la pile technique (décision)

| Besoin | Choix | Pourquoi |
|---|---|---|
| Langage | **Rust** (édition 2024, stable) | Performance, sûreté mémoire, excellent sur Arch (`pacman -S rust`), un seul binaire |
| Rendu vectoriel | **Vello** (GPU, compute shaders via `wgpu`) + **vello_cpu** en repli | Anti-aliasing analytique de haute qualité, très rapide, conçu pour le 2D vectoriel |
| GPU | **wgpu** (Vulkan sur Linux, DX12 Windows, Metal macOS) | Multiplateforme natif |
| Texte | **Parley** (mise en page) + **Swash/Skrifa** (glyphes) + **fontique** (découverte des polices système via fontconfig) | Stack Linebender cohérente avec Vello ; HarfBuzz-like (via `harfrust`), CJK, vertical |
| Interface | **egui / eframe** (immediate mode) + `egui_dock` (panneaux ancrables) | Rapide à construire, idéal pour timelines/graph editors custom, rendu wgpu partagé |
| Audio | **symphonia** (décodage mp3/flac/ogg/wav/aac) + **cpal** (lecture, PipeWire/ALSA) | 100 % Rust |
| Analyse audio | **rustfft** + algorithme maison (flux spectral, autocorrélation) | Détection BPM et grille de temps |
| Export | **ffmpeg** en sous-processus (images RGBA brutes sur stdin) | Tous les codecs, déjà présent sur Arch |
| Expressions | **rquickjs** (QuickJS) | Compatibilité syntaxe AE |
| Sérialisation | **serde** + **RON** (projets lisibles) / JSON (Lottie) | Diff git friendly |
| SVG | **usvg** | Parsing SVG robuste |

> Alternative si on veut un prototype très rapide : **Tauri + TypeScript + Canvas/WebGPU** (le moteur `reference/night-dancer-motion.js` prouve que le DOM peut faire le rendu). Rejetée pour la v1 : moins de contrôle sur le rendu image par image, la typo et la performance d'export.

## 2. Découpage en crates (workspace Cargo)

```
kinetik/
├── Cargo.toml                 (workspace)
├── crates/
│   ├── kinetik-core/          modèle de données : Project, Composition, Layer, Property<T>, Keyframe, Easing — AUCUNE dépendance GPU
│   ├── kinetik-anim/          évaluation : courbes Bézier temporelles, easings, ressorts, interpolation spatiale, text animators, selectors
│   ├── kinetik-text/          mise en page typographique (Parley), glyphes → chemins, presets de texte
│   ├── kinetik-shapes/        générateurs, modificateurs (Trim Paths, Repeater…), booléens (via `kurbo`/`linesweeper`)
│   ├── kinetik-render/        scène → Vello (2D), 2,5D (projection, tri), effets (flous, glow…), motion blur
│   ├── kinetik-audio/         décodage, lecture synchronisée, waveform, BPM/grille, enveloppes par bande
│   ├── kinetik-expr/          moteur d'expressions (QuickJS)
│   ├── kinetik-export/        pipeline ffmpeg, PNG, Lottie
│   ├── kinetik-io/            format .kinetik (RON), import SVG, import/export Lottie
│   ├── kinetik-ui/            application egui (panneaux, timeline, graph editor, viewer)
│   └── kinetik-cli/           `kinetik render projet.kinetik -o out.mp4` (rendu headless, CI, tests visuels)
├── assets/                    presets (.ron), formes, polices libres (Shippori Mincho, Dela Gothic One, Zen Kaku Gothic New, Bodoni Moda, Inter)
├── docs/
└── packaging/arch/PKGBUILD
```

**Règle :** `kinetik-core` et `kinetik-anim` sont purs (pas d'I/O, pas de GPU) et testés à 100 %. Tout le rendu est une **fonction pure du temps** : `render(project, comp, t) -> Image`. C'est ce qui rend le motion blur, l'export et les tests déterministes (même principe que `renderAt(t)` dans la référence).

## 3. Modèle de données (extrait)

```rust
pub struct Project { pub comps: SlotMap<CompId, Composition>, pub assets: SlotMap<AssetId, Asset>, pub version: u32 }

pub struct Composition {
    pub name: String, pub size: UVec2, pub fps: Rational, pub duration: f64,
    pub bg: Color, pub layers: Vec<LayerId>,          // ordre d'empilement (0 = dessus)
    pub tempo: Option<Tempo>,                        // { bpm: f64, offset: f64, beats_per_bar: u8 }
    pub motion_blur: MotionBlurSettings,             // shutter angle/phase, samples
    pub markers: Vec<Marker>,
}

pub struct Layer {
    pub name: String, pub kind: LayerKind,
    pub in_point: f64, pub out_point: f64, pub start: f64, pub stretch: f64,
    pub parent: Option<LayerId>, pub transform: Transform, pub is_3d: bool,
    pub masks: Vec<Mask>, pub effects: Vec<Effect>, pub blend: BlendMode,
    pub matte: Option<TrackMatte>, pub motion_blur: bool, pub switches: Switches,
}

pub enum LayerKind { Text(TextLayer), Shape(ShapeLayer), Solid(Color), Null, Camera(Camera),
                     Footage(AssetId), Comp(CompId), Adjustment, Audio(AssetId) }

pub struct Property<T: Animatable> { pub value: T, pub keys: Vec<Keyframe<T>>, pub expr: Option<String> }
pub struct Keyframe<T> { pub t: f64, pub v: T, pub interp_in: Interp, pub interp_out: Interp,
                         pub ease_in: Ease, pub ease_out: Ease, pub spatial: Option<SpatialTangents> }
pub enum Ease { Bezier { influence: f32, speed: f32 }, Named(EasingFn), Spring(SpringParams) }
```

## 4. Pipeline de rendu d'une image
1. **Résolution du temps** : temps comp → temps local de chaque calque (start, stretch, time remap).
2. **Évaluation des propriétés** (keyframes → expressions), mises en cache par `(property, t)`.
3. **Hiérarchie de parentage** → matrices monde.
4. **Construction de la scène Vello** : texte (glyphes positionnés + animators), formes (chemins + modificateurs), images.
5. **Masques, mattes, modes de fusion, effets** : passes de rendu intermédiaires (textures wgpu).
6. **3D** : projection caméra, tri par profondeur, découpage simple.
7. **Motion blur** : N sous-échantillons accumulés en float.
8. **Post** : grain, conversion vers l'espace de sortie, dithering.

Objectif de performance : 1080p, 200 calques, **≥ 60 img/s** en aperçu sur un GPU intégré récent, export à ≥ 10 img/s avec un motion blur de 8 échantillons.

## 5. Tests
- Tests unitaires des maths (easings, Bézier, selectors, Trim Paths) avec valeurs de référence relevées dans AE.
- **Tests visuels (golden images)** : `kinetik-cli render --frame t` comparé à des PNG de référence (tolérance SSIM).
- Fuzzing du parser de projet.
