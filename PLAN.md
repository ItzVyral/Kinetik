# PLAN.md — construire Kinetik

> **Pour Claude Code :** exécute ce plan phase par phase, dans l'ordre. Lis d'abord `CLAUDE.md`, puis les docs citées dans chaque phase. Une phase n'est terminée que lorsque **tous ses critères d'acceptation** sont vérifiés (build, tests, et test manuel décrit). Coche les cases au fur et à mesure (`- [x]`) et note les décisions importantes dans la section « Journal » en bas de ce fichier. Machine cible : **Arch Linux** (Wayland ou X11, Vulkan). Ne passe pas aux plateformes optionnelles (phase 11) avant d'avoir terminé les phases 0 à 10.

---

## Phase 0 — Fondations du workspace
Docs : `docs/engine/architecture.md`, `docs/platform/plateformes-et-packaging.md`
- [x] Vérifier / installer les dépendances Arch : `sudo pacman -S --needed rust ffmpeg vulkan-icd-loader fontconfig pkgconf libxkbcommon wayland` (+ le pilote Vulkan du GPU). Demander à l'utilisateur avant tout `sudo`.
- [x] `git init`, `.gitignore` (target/, *.mp4, stills/).
- [x] Workspace Cargo avec les 11 crates vides de `architecture.md`, édition 2024, `resolver = "3"`.
- [x] CI locale : `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`.
- [x] Copier les polices libres (OFL) dans `assets/fonts/` : Shippori Mincho, Dela Gothic One, Zen Kaku Gothic New, Bodoni Moda, Inter, Archivo Black. Elles sont récupérables depuis `@fontsource` ou Google Fonts. Ajouter les fichiers de licence.
**Acceptation :** `cargo build --workspace` et `cargo test --workspace` passent.

## Phase 1 — Cœur : modèle de données et animation
Docs : `01-concepts-fondamentaux.md`, `03-graph-editor-easing.md`, `format-projet.md`
- [ ] `kinetik-core` : `Project`, `Composition` (avec `Tempo`), `Layer`, `LayerKind`, `Transform`, `Property<T>`, `Keyframe<T>`, `Ease`, `Color`, sérialisation RON.
- [ ] Trait `Animatable` (f32, Vec2, Vec3, Color, Path) avec interpolation.
- [ ] `kinetik-anim` : tous les easings nommés (liste exacte dans `03`), Bézier temporelle AE (influence/vitesse → cubique, résolution Newton + dichotomie), Hold, Linear, ressort analytique.
- [ ] Temps local du calque (start, stretch), conversion beats ↔ secondes.
- [ ] Parentage → matrices monde (ordre de matrice exact AE).
- [ ] Tests : valeurs de référence pour chaque easing (u = 0, .25, .5, .75, 1), Easy Ease à 33 % et 80 %, propriété Hold, parentage sur 3 niveaux.
**Acceptation :** plus de 60 tests verts ; un projet RON chargé puis réécrit est identique (aller-retour).

## Phase 2 — Rendu vectoriel 2D et CLI headless
Docs : `04-shape-layers.md`, `06-motion-blur-rendu.md`
- [ ] `kinetik-render` : init wgpu + Vello. Rendu d'une comp à l'instant t vers une texture RGBA puis vers le CPU.
- [ ] Calques Solid, Shape (rect avec arrondi, ellipse, polystar, chemin), Fill, Stroke (caps, joins, tirets), dégradés linéaire/radial, opacité, modes de fusion de base.
- [ ] Trim Paths (start/end/offset, simultané/individuel) avec une longueur d'arc précise.
- [ ] `kinetik-cli render projet.kinetik --frame 2.5 -o f.png` et `--o out.mp4` (ffmpeg via stdin, H.264 CRF 16, yuv420p).
- [ ] Golden tests : 10 images de référence (formes, Trim Paths à 0/50/100 %, dégradés).
**Acceptation :** un projet d'exemple « zigzag orange qui se dessine » s'exporte en MP4 lisible par `mpv`, et l'image à 50 % est conforme au golden.

## Phase 3 — Texte et text animators
Docs : `02-texte-et-animators.md`
- [ ] `kinetik-text` : Parley + fontique (polices système via fontconfig + `assets/fonts`), mise en page point/paragraphe, tracking, leading, alignements, **CJK**, **vertical**, contour, remplissage dégradé par caractère.
- [ ] Text animators : propriétés (position, scale, rotation, opacity, blur, fill/stroke color, tracking, skew, character offset), Range Selector **complet** (maths de `02`), modes de combinaison, randomize.
- [ ] Presets : Rise, Pop, Slide, Glitch, Typewriter, Decode, Color flicker, Fill wipe, Block reveal, Wave, Kinetic hit.
- [ ] Golden tests : 「好きって言って」 en Shippori Mincho, ねえ、 en Dela Gothic One, ずっと en contour + remplissage dégradé.
**Acceptation :** l'export de chaque preset sur « NIGHT DANCER » et sur 「今夜」 donne un MP4 lisible, sans glyphe manquant (tofu).

## Phase 4 — Audio et synchro musicale
Docs : `docs/engine/audio-sync.md` (**lire les « leçons apprises »**)
- [ ] `kinetik-audio` : décodage symphonia, lecture cpal synchronisée avec une horloge audio maîtresse, forme d'onde multirésolution.
- [ ] Détection BPM grossier + fin (pas de 0,01) + phase + downbeat + carte de structure par mesure.
- [ ] Validation sur `~/Téléchargements/NIGHT DANCER.mp3` : attendu **117,0 BPM**, un temps à **74,040 s** (refrain = mesure 36), changement de section à **92,5 s**. Écart < 10 ms sur toute la piste.
- [ ] Export avec audio coupé, fondu, compensation du délai de l'encodeur AAC.
- [ ] Outil « Sync report » (histogramme de phase du mouvement, cf. `audio-sync.md` §4) dans la CLI.
**Acceptation :** les valeurs attendues ci-dessus sont retrouvées automatiquement, et le sync report d'un export de test montre un pic dominant en phase 0.

## Phase 5 — Application : viewer, timeline, propriétés
Docs : `08-interface-et-raccourcis.md`, `03-graph-editor-easing.md`
- [ ] Fenêtre eframe (wgpu), thème sombre, panneaux ancrables (egui_dock) : Projet, Viewer, Timeline, Propriétés, Presets.
- [ ] Viewer : zoom/pan, poignées de transform, édition de chemins (plume), safe zones, rendu Vello partagé.
- [ ] Timeline : calques, switches, parentage (pick whip), propriétés dépliables, keyframes ◆ (créer, déplacer, sélection multiple, copier-coller), forme d'onde, **règle mesures/temps**, **magnétisme 1/16**, marqueurs.
- [ ] Graph editor (valeur + vitesse, poignées d'influence), Easy Ease F9, bibliothèque de courbes.
- [ ] Lecture temps réel avec cache d'images, scrubbing audio, annuler/rétablir, autosave, palette de commandes (Ctrl+P), raccourcis AE.
**Acceptation :** depuis zéro, en moins de 10 minutes dans l'application, on crée un texte avec le preset Rise calé sur la musique, un zigzag avec Trim Paths, et on exporte. Lecture fluide à 60 img/s en 1080p.

## Phase 6 — Test d'acceptation majeur : reproduire la vidéo de référence
Docs : `docs/product/style-kinetic-guide.md`, `reference/night-dancer-motion.js`
- [ ] Toutes les briques manquantes pour les scènes A, B et C de la référence : caméra 2D (snap & drift, pulsation sur les temps), formes floues de fond qui dérivent, sprinkles quantifiés, flash de coupe, grain.
- [ ] Construire `examples/night-dancer.kinetik` en traduisant fidèlement `reference/night-dancer-motion.js` (mêmes positions, temps en beats, easings, textes).
- [ ] Comparer image par image avec le rendu de référence (`~/Vidéos/Motion Design/musique stylé/night-dancer-motion/night_dancer_motion.mp4`) : SSIM moyen > 0,9 sur les scènes 2D.
**Acceptation :** le MP4 exporté par Kinetik est visuellement indiscernable de la référence (hors scène 3D, faite en phase 7) et synchronisé au même temps près.

## Phase 7 — 3D, caméra, motion blur
Docs : `05-3d-camera.md`, `06-motion-blur-rendu.md`
- [ ] Calques 3D (position/rotation/orientation XYZ), caméra one-node/two-node avec zoom, nulls, projection, tri par profondeur.
- [ ] Sol, ombres de contact, plan de ciel : la scène D (cartes) de la référence.
- [ ] Motion blur : shutter angle/phase, échantillons adaptatifs, accumulation en float. Flou directionnel procédural pour les fouettés de caméra.
**Acceptation :** la scène D de la référence est reproduite, et l'export complet de `night-dancer.kinetik` correspond à la référence sur toute la durée.

## Phase 8 — Masques, mattes, effets, formes avancées
- [ ] Masques Bézier (modes, feather, expansion), track mattes alpha/luma, modes de fusion complets.
- [ ] Effets : Gaussian/Directional Blur, Glow, Drop Shadow, Fill, Tint, Gradient Ramp, Fractal Noise, Turbulent Displace, Echo, Linear/Radial Wipe.
- [ ] Modificateurs : Repeater, Offset Paths, Round Corners, Zig Zag, Wiggle Paths, Merge Paths, Twist.
- [ ] Import SVG → shape layers.
**Acceptation :** golden tests pour chaque effet et modificateur.

## Phase 9 — Expressions, enveloppes audio, templates
Docs : `07-expressions.md`, `style-kinetic-guide.md`
- [ ] Moteur rquickjs, API AE principale + `beat`, `onBeat()`, `audio.amp()`, `stagger()`. Suite d'expressions de test.
- [ ] Enveloppes audio par bande liables aux propriétés.
- [ ] 5 templates (Editorial Night, Swiss Grid, Y2K Chrome, Brutalist Mono, Lyric Minimal) avec un **assistant « paroles → animation »** : coller les paroles, choisir la musique, et tout est placé sur la grille de temps.
**Acceptation :** à partir d'un MP3 et de 4 lignes de paroles, l'assistant produit en moins de 2 minutes un montage de 20 s dans le style Editorial Night.

## Phase 10 — Export avancé et packaging Arch
Docs : `06-motion-blur-rendu.md`, `plateformes-et-packaging.md`
- [ ] Export ProRes 4444, WebM VP9 alpha, séquence PNG 16 bits, GIF, Lottie JSON. Formats prédéfinis (vertical 1080×1920, etc.) et file d'attente de rendu.
- [ ] `packaging/arch/PKGBUILD` (+ `.desktop`, icône `assets/branding/kinetik.svg` + PNG 16→512 générés avec `rsvg-convert`, type MIME `.kinetik`), `makepkg -si` fonctionne, l'application apparaît dans le menu et ouvre un `.kinetik` au double-clic.
- [ ] README utilisateur (installation Arch, premiers pas).
**Acceptation :** installation propre sur Arch via `makepkg -si`, et désinstallation propre via `pacman -R kinetik-git`.

## Phase 11 — Plateformes optionnelles (dans l'ordre, chacune facultative)
- [ ] Windows : build MSVC, MSI (`cargo-wix`), ffmpeg embarqué.
- [ ] macOS : bundle `.app`, Metal, universal binary (signature si un compte développeur est disponible).
- [ ] Debian : `.deb` (`cargo-deb`).
- [ ] Fedora : `.rpm` (`cargo-generate-rpm`).
- [ ] (Bonus) AppImage / Flatpak.

---

## Journal des décisions
_(à compléter pendant l'exécution : date, décision, raison)_

- **2026-12-09 — Phase 0.** Dépendances Arch déjà présentes (rustup → Rust 1.100, ffmpeg 9.1, `vulkan-radeon` pour le GPU AMD Lucienne) : aucun `sudo` nécessaire.
- **2026-12-09 — Lints.** `clippy::unwrap_used = "deny"` au niveau du workspace (autorisé dans les tests via `clippy.toml`) pour faire respecter la règle « pas de `unwrap()` » ; `unsafe_code = "deny"`.
- **2026-12-09 — Dépendances inter-crates.** Pas déclarées tant que les crates sont vides (Cargo signale `unused_dependencies`) ; on les ajoute au fil des phases dans `[workspace.dependencies]`.
- **2026-12-09 — Binaires.** `kinetik-ui` produit le binaire `kinetik`, `kinetik-cli` le binaire `kinetik-cli` (noms attendus par le PKGBUILD).
- **2026-12-09 — Polices.** Depuis `google/fonts` (OFL). Seulement les graisses utilisées (Shippori 400/600/700, Zen Kaku 400/700/900, fontes variables pour Inter et Bodoni Moda) : ~36 Mo au lieu de ~70. Fontes variables renommées en `*-VF.ttf`. Détails dans `assets/fonts/README.md`.
- **2026-12-09 — Icône.** `assets/branding/kinetik.svg` = copie de `Icon/512.svg`.
