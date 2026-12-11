# CLAUDE.md — Kinetik

Kinetik est un logiciel de **motion design spécialisé dans la typographie cinétique et le vectoriel**, inspiré d'After Effects (modèle quasi 1:1), avec en plus une **synchro musicale native** (BPM, grille de temps, magnétisme).

## Priorités (non négociables)
1. **Arch Linux d'abord.** Toute fonctionnalité doit marcher sur Arch (Wayland et X11, Vulkan). Windows, macOS, Debian et Fedora sont optionnels et viennent après, dans cet ordre. Ne jamais bloquer Arch pour une autre plateforme.
2. **La qualité visuelle avant le nombre de fonctionnalités.** Le but est de produire facilement des animations de niveau pro, comme la vidéo de référence. Anti-aliasing propre, easings soignés, motion blur, synchro parfaite.
3. **Déterminisme.** Le rendu est une fonction pure `render(project, comp, t) -> Image`. Aucun état caché dépendant de la lecture.

## Pile technique (décidée, voir `docs/engine/architecture.md`)
Rust (workspace Cargo) · Vello + wgpu (rendu) · Parley/Swash/fontique (texte) · egui + egui_dock (UI) · symphonia + cpal (audio) · rustfft (analyse) · ffmpeg en sous-processus (export) · rquickjs (expressions) · serde + RON (projets) · usvg (SVG).

## Organisation
```
crates/kinetik-core     modèle de données pur (pas de GPU, pas d'I/O)
crates/kinetik-anim     easings, Bézier temporelles, text animators, selectors
crates/kinetik-text     mise en page, glyphes → chemins, presets de texte
crates/kinetik-shapes   générateurs + modificateurs (Trim Paths, Repeater…)
crates/kinetik-render   scène → Vello, 2,5D, effets, motion blur
crates/kinetik-audio    décodage, lecture, waveform, BPM/grille, enveloppes
crates/kinetik-expr     expressions JS (API compatible AE + beat)
crates/kinetik-export   ffmpeg, PNG, Lottie
crates/kinetik-io       format .kinetik, import SVG/Lottie
crates/kinetik-ui       application egui
crates/kinetik-cli      rendu headless
assets/branding/        logos (icône SVG 512/32, wordmark, lockups) — source : Figma ; kinetik.svg = icône de l'app
docs/                   spécifications (à lire avant de coder une fonctionnalité)
reference/              moteur JS de la vidéo de référence NIGHT DANCER (vérité terrain pour timings, easings, style)
packaging/arch/         PKGBUILD
```

## Commandes
```bash
cargo build --release                 # tout le workspace
cargo run -p kinetik-ui               # lancer l'application
cargo run -p kinetik-cli -- render examples/night-dancer.kinetik -o out.mp4
cargo test --workspace                # tests unitaires + golden images
cargo clippy --workspace -- -D warnings
cargo fmt --all
cd packaging/arch && makepkg -si      # installer sur Arch
```

## Règles de code
- `kinetik-core` et `kinetik-anim` : aucune dépendance GPU, UI ou I/O, couverture de tests maximale.
- Toute formule reproduite d'AE (easing, selector, Trim Paths, matrice de transform) doit avoir un test avec des valeurs de référence et citer la section de `docs/after-effects/` qu'elle implémente.
- Les temps sont en `f64` secondes. Quand un tempo existe, les keyframes peuvent stocker des beats (source de vérité).
- Couleurs : travail en **linéaire float**, conversion sRGB uniquement en sortie.
- Pas de `unwrap()` dans le code applicatif (dans les tests, oui).
- Les nouvelles fonctionnalités visuelles doivent avoir un **golden test** (`kinetik-cli render --frame`).
- Interface : raccourcis identiques à AE (voir `docs/after-effects/08-interface-et-raccourcis.md`).

## Documentation à consulter avant d'implémenter
| Sujet | Fichier |
|---|---|
| Modèle AE (comps, calques, transform, keyframes) | `docs/after-effects/01-concepts-fondamentaux.md` |
| Texte et text animators | `docs/after-effects/02-texte-et-animators.md` |
| Graph editor, easings, règles du « smooth » | `docs/after-effects/03-graph-editor-easing.md` |
| Shape layers, Trim Paths | `docs/after-effects/04-shape-layers.md` |
| 3D et caméra | `docs/after-effects/05-3d-camera.md` |
| Motion blur, rendu, export | `docs/after-effects/06-motion-blur-rendu.md` |
| Expressions | `docs/after-effects/07-expressions.md` |
| Interface et raccourcis | `docs/after-effects/08-interface-et-raccourcis.md` |
| Correction colorimétrique (niveaux, courbes…) | `docs/after-effects/09-couleur.md` |
| Architecture, modèle de données, pipeline | `docs/engine/architecture.md` |
| Synchro musicale (leçons apprises !) | `docs/engine/audio-sync.md` |
| Pistes séparées, frappes (kick, snare…) | `docs/engine/frappes-et-pistes.md` |
| Particules | `docs/engine/particules.md` |
| Format de projet | `docs/engine/format-projet.md` |
| Style visuel et templates | `docs/product/style-kinetic-guide.md` |
| Matrice de parité AE / roadmap | `docs/product/fonctionnalites-et-parite-ae.md` |
| Plateformes et packaging | `docs/platform/plateformes-et-packaging.md` |

## Plan d'exécution
Suivre `PLAN.md` phase par phase. À la fin de chaque phase : build propre, tests verts, critères d'acceptation vérifiés, case cochée dans `PLAN.md`.
