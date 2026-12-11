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
- [x] `kinetik-core` : `Project`, `Composition` (avec `Tempo`), `Layer`, `LayerKind`, `Transform`, `Property<T>`, `Keyframe<T>`, `Ease`, `Color`, sérialisation RON.
- [x] Trait `Animatable` (f32, Vec2, Vec3, Color, Path) avec interpolation.
- [x] `kinetik-anim` : tous les easings nommés (liste exacte dans `03`), Bézier temporelle AE (influence/vitesse → cubique, résolution Newton + dichotomie), Hold, Linear, ressort analytique.
- [x] Temps local du calque (start, stretch), conversion beats ↔ secondes.
- [x] Parentage → matrices monde (ordre de matrice exact AE).
- [x] Tests : valeurs de référence pour chaque easing (u = 0, .25, .5, .75, 1), Easy Ease à 33 % et 80 %, propriété Hold, parentage sur 3 niveaux.
**Acceptation :** plus de 60 tests verts ; un projet RON chargé puis réécrit est identique (aller-retour).

## Phase 2 — Rendu vectoriel 2D et CLI headless
Docs : `04-shape-layers.md`, `06-motion-blur-rendu.md`
- [x] `kinetik-render` : init wgpu + Vello. Rendu d'une comp à l'instant t vers une texture RGBA puis vers le CPU.
- [x] Calques Solid, Shape (rect avec arrondi, ellipse, polystar, chemin), Fill, Stroke (caps, joins, tirets), dégradés linéaire/radial, opacité, modes de fusion de base.
- [x] Trim Paths (start/end/offset, simultané/individuel) avec une longueur d'arc précise.
- [x] `kinetik-cli render projet.kinetik --frame 2.5 -o f.png` et `--o out.mp4` (ffmpeg via stdin, H.264 CRF 16, yuv420p).
- [x] Golden tests : 10 images de référence (formes, Trim Paths à 0/50/100 %, dégradés).
**Acceptation :** un projet d'exemple « zigzag orange qui se dessine » s'exporte en MP4 lisible par `mpv`, et l'image à 50 % est conforme au golden.

## Phase 3 — Texte et text animators
Docs : `02-texte-et-animators.md`
- [x] `kinetik-text` : Parley + fontique (polices système via fontconfig + `assets/fonts`), mise en page point/paragraphe, tracking, leading, alignements, **CJK**, **vertical**, contour, remplissage dégradé par caractère.
- [x] Text animators : propriétés (position, scale, rotation, opacity, blur, fill/stroke color, tracking, skew, character offset), Range Selector **complet** (maths de `02`), modes de combinaison, randomize.
- [x] Presets : Rise, Pop, Slide, Glitch, Typewriter, Decode, Color flicker, Fill wipe, Block reveal, Wave, Kinetic hit.
- [x] Golden tests : 「好きって言って」 en Shippori Mincho, ねえ、 en Dela Gothic One, ずっと en contour + remplissage dégradé.
**Acceptation :** l'export de chaque preset sur « NIGHT DANCER » et sur 「今夜」 donne un MP4 lisible, sans glyphe manquant (tofu).

## Phase 4 — Audio et synchro musicale
Docs : `docs/engine/audio-sync.md` (**lire les « leçons apprises »**)
- [x] `kinetik-audio` : décodage symphonia, lecture cpal synchronisée avec une horloge audio maîtresse, forme d'onde multirésolution.
- [x] Détection BPM grossier + fin (pas de 0,01) + phase + downbeat + carte de structure par mesure.
- [x] Validation sur `~/Téléchargements/NIGHT DANCER.mp3` : attendu **117,0 BPM**, un temps à **74,040 s** (refrain = mesure 36), changement de section à **92,5 s**. Écart < 10 ms sur toute la piste.
- [x] Export avec audio coupé, fondu, compensation du délai de l'encodeur AAC.
- [x] Outil « Sync report » (histogramme de phase du mouvement, cf. `audio-sync.md` §4) dans la CLI.
**Acceptation :** les valeurs attendues ci-dessus sont retrouvées automatiquement, et le sync report d'un export de test montre un pic dominant en phase 0.

## Phase 5 — Application : viewer, timeline, propriétés
Docs : `08-interface-et-raccourcis.md`, `03-graph-editor-easing.md`
- [x] Fenêtre eframe (wgpu), thème sombre, panneaux ancrables (egui_dock) : Projet, Viewer, Timeline, Propriétés, Presets.
- [x] Viewer : zoom/pan, poignées de transform, édition de chemins (plume), safe zones, rendu Vello partagé.
- [x] Timeline : calques, switches, parentage (pick whip), propriétés dépliables, keyframes ◆ (créer, déplacer, sélection multiple, copier-coller), forme d'onde, **règle mesures/temps**, **magnétisme 1/16**, marqueurs.
- [x] Graph editor (valeur + vitesse, poignées d'influence), Easy Ease F9, bibliothèque de courbes.
- [x] Lecture temps réel avec cache d'images, scrubbing audio, annuler/rétablir, autosave, palette de commandes (Ctrl+P), raccourcis AE.
**Acceptation :** depuis zéro, en moins de 10 minutes dans l'application, on crée un texte avec le preset Rise calé sur la musique, un zigzag avec Trim Paths, et on exporte. Lecture fluide à 60 img/s en 1080p.

## Phase 6 — Test d'acceptation majeur : reproduire la vidéo de référence
Docs : `docs/product/style-kinetic-guide.md`, `reference/night-dancer-motion.js`
- [x] Toutes les briques manquantes pour les scènes A, B et C de la référence : caméra 2D (snap & drift, pulsation sur les temps), formes floues de fond qui dérivent, sprinkles quantifiés, flash de coupe, grain.
- [x] Construire `examples/night-dancer.kinetik` en traduisant fidèlement `reference/night-dancer-motion.js` (mêmes positions, temps en beats, easings, textes).
- [x] Comparer image par image avec le rendu de référence (`~/Vidéos/Motion Design/musique stylé/night-dancer-motion/night_dancer_motion.mp4`) : SSIM moyen > 0,9 sur les scènes 2D.
**Acceptation :** le MP4 exporté par Kinetik est visuellement indiscernable de la référence (hors scène 3D, faite en phase 7) et synchronisé au même temps près.

## Phase 7 — 3D, caméra, motion blur
Docs : `05-3d-camera.md`, `06-motion-blur-rendu.md`
- [x] Calques 3D (position/rotation/orientation XYZ), caméra one-node/two-node avec zoom, nulls, projection, tri par profondeur.
- [x] Sol, ombres de contact, plan de ciel : la scène D (cartes) de la référence.
- [x] Motion blur : shutter angle/phase, échantillons adaptatifs, accumulation en float. Flou directionnel procédural pour les fouettés de caméra.
**Acceptation :** la scène D de la référence est reproduite, et l'export complet de `night-dancer.kinetik` correspond à la référence sur toute la durée.

## Phase 8 — Masques, mattes, effets, formes avancées
- [x] Masques Bézier (modes, feather, expansion), track mattes alpha/luma, modes de fusion complets.
- [x] Effets : Gaussian/Directional Blur, Glow, Drop Shadow, Fill, Tint, Gradient Ramp, Fractal Noise, Turbulent Displace, Echo, Linear/Radial Wipe.
- [x] Modificateurs : Repeater, Offset Paths, Round Corners, Zig Zag, Wiggle Paths, Merge Paths, Twist.
- [x] Import SVG → shape layers.
**Acceptation :** golden tests pour chaque effet et modificateur.

## Phase 9 — Expressions, enveloppes audio, templates
Docs : `07-expressions.md`, `style-kinetic-guide.md`
- [x] Moteur rquickjs, API AE principale + `beat`, `onBeat()`, `audio.amp()`, `stagger()`. Suite d'expressions de test.
- [x] Enveloppes audio par bande liables aux propriétés.
- [x] 5 templates (Editorial Night, Swiss Grid, Y2K Chrome, Brutalist Mono, Lyric Minimal) avec un **assistant « paroles → animation »** : coller les paroles, choisir la musique, et tout est placé sur la grille de temps.
**Acceptation :** à partir d'un MP3 et de 4 lignes de paroles, l'assistant produit en moins de 2 minutes un montage de 20 s dans le style Editorial Night.

## Phase 10 — Export avancé et packaging Arch
Docs : `06-motion-blur-rendu.md`, `plateformes-et-packaging.md`
- [x] Export ProRes 4444, WebM VP9 alpha, séquence PNG 16 bits, GIF, Lottie JSON. Formats prédéfinis (vertical 1080×1920, etc.) et file d'attente de rendu.
- [x] `packaging/arch/PKGBUILD` (+ `.desktop`, icône `assets/branding/kinetik.svg` + PNG 16→512 générés avec `rsvg-convert`, type MIME `.kinetik`), `makepkg -si` fonctionne, l'application apparaît dans le menu et ouvre un `.kinetik` au double-clic.
- [x] README utilisateur (installation Arch, premiers pas).
**Acceptation :** installation propre sur Arch via `makepkg -si`, et désinstallation propre via `pacman -R kinetik-git`.

## Phase 10 bis — Ergonomie AE, vitesse et débutants (demandes utilisateur)
- [x] Résolution de rendu Intégrale / Demie / Tiers / Quart (viewer, Auto selon le zoom comme AE ; `kinetik-cli render --resolution` ; exports).
- [x] Rendu sur tous les cœurs : pré-rendu en arrière-plan pendant la lecture (RAM preview), exports parallèles ; formats prédéfinis d'une autre taille rendus à l'échelle en vectoriel.
- [x] Interface plus proche d'AE : barre d'outils, barre du bas du viewer, thème, en-têtes de colonnes, espaces de travail (Maj+F10/F11/F12), panneaux Aperçu et Info.
- [x] Menus clic droit partout (calque, keyframes, propriété, comp, règle, projet) et actions d'AE (renommer, centrer, ancrage, ajuster, Hold, commutateurs…).
- [x] Débutants : espace Apprendre (guide en 6 étapes), « Mots sur le tempo », animer tous les textes, séquencer les calques sur le tempo.

## Phase 11 — Plateformes optionnelles (dans l'ordre, chacune facultative)
- [ ] Windows : build MSVC, MSI (`cargo-wix`), ffmpeg embarqué.
- [ ] macOS : bundle `.app`, Metal, universal binary (signature si un compte développeur est disponible).
- [ ] Debian : `.deb` (`cargo-deb`).
- [ ] Fedora : `.rpm` (`cargo-generate-rpm`).
- [x] (Bonus) AppImage (`packaging/appimage/build.sh`, avec `--install` pour le menu et les `.kinetik`). Flatpak : à faire.

## Phase 11 bis — Correctifs de la détection du tempo (avant la phase 12)
Docs : `docs/engine/audio-sync.md`. Constat du 2026-12-10 : `analyze` donnait 143,00 BPM sur « her » (JVKE), écart médian 30,8 ms, alors que les caisses claires de 113 à 141 s tiennent à ±12 ms d'une grille à 143,97.
- [x] Recherche fine sur toute l'incertitude du tempo grossier : l'autocorrélation au pas de 5 ms se trompe de `bpm² · HOP / 60` (1,7 BPM à 144) ; la fenêtre fine couvre 1,5 pas, au moins ±0,75 BPM. Test sur une piste de clics à 143,97 (`b48b672`).
- [x] Score de grille moyen par temps : la somme du flux favorisait les tempos rapides d'environ 1 % par BPM (`c5cbf41`).
- [ ] Fenêtre RMS de 40 ms pour les basses (au lieu de 10 ms), alignée sur le même bord avant que les autres bandes : sous un sub de 808 à 33 Hz, l'énergie ondulait à 2f et le flux marquait la présence de la basse, pas ses attaques. En cours, non committé : `bands.rs` (`LOW_WINDOW`, `rms_envelope_with`, test `sustained_bass_has_no_flux_ripple`) et `audio-sync.md`.
- [ ] Tempo map par segments détectée automatiquement : sur « her », chaque section est à 143,95–144,04 BPM, mais les sections ne sont pas en phase entre elles (premier couplet ~120 ms plus tard sur la grille du drop) ; la meilleure grille unique reste à ~20 ms d'écart médian. Édition de la carte : phase 18.
- [ ] Décider du sort de l'outil de mesure `crates/kinetik-audio/examples/tempo_probe.rs` (versionner proprement ou retirer).
**Acceptation :** `kinetik-cli analyze her.mp3` donne ~143,97 BPM, un temps à ±12 ms de 113,335 s et un écart médian sous 15 ms par section ; `cargo test --workspace` et `cargo clippy --workspace -- -D warnings` verts.

## Phase 12 — Edits vidéo : les trois priorités
> Phases 12 et suivantes : feuille de route « mieux qu'After Effects », demandée le 2026-12-10 après le premier edit vidéo fait avec Kinetik. Elles ne dépendent pas de la phase 11 (facultative). ⭐ = plus fort impact pour les edits.
Docs : `docs/engine/format-projet.md` (métrage), `docs/after-effects/01-concepts-fondamentaux.md`
- [x] ⭐ Import de vidéos et d'images dans l'interface (glisser-déposer, Fichier › Importer, Ctrl+I) : asset créé avec taille, cadence et durée (ffprobe), calque métrage à la taille de la comp.
- [x] ⭐ Calques d'effets (`LayerKind::Adjustment`, déjà dans le modèle, ignoré par le moteur) : leurs effets s'appliquent à tout ce qui est dessous, opacité et masques compris, comme AE.
- [x] ⭐ Détourage automatique d'un personnage (segmentation par modèle local, sans réseau) : cache alpha animé utilisable en track matte, pour passer un texte derrière un perso.
**Acceptation :** refaire l'edit 16:9 « her » dans l'interface, sans éditer le `.kinetik` à la main, avec l'étalonnage dans un seul calque d'effets et le texte de fond qui passe derrière Marin.

## Phase 13 — Métrage
- [x] ⭐ Vignettes des clips dans la timeline et forme d'onde de leur audio.
- [x] ⭐ Bibliothèque de clips : aperçu au survol, points I/O dans la source, glisser vers la timeline.
- [ ] Détection automatique des plans d'un épisode entier.
- [ ] Recadrage intelligent 16:9 → 9:16 qui suit le visage du personnage.
- [ ] Proxys basse résolution automatiques (remplacés par l'original à l'export).
- [ ] Décodage matériel (VA-API) au lieu de ffmpeg en sous-processus.
- [ ] Entrées : séquences d'images, GIF, WebM et ProRes avec alpha.
- [ ] Audio des clips : garder, couper ou mixer sous la musique.
- [ ] Cadences mixtes (23,976 / 30 / 60) : pulldown propre ou interpolation.
- [ ] Relink des médias manquants par empreinte SHA-256.
**Acceptation :** importer un épisode entier, le découper en plans et monter 20 plans sans quitter l'interface, en lecture fluide.

## Phase 14 — Temps et vitesse
- [x] ⭐ Time remap (accélérations, ralentis) avec courbe dans le Graph editor.
- [x] ⭐ Velocity edit en un clic calé sur le tempo (ralenti avant le temps, accélération sur la frappe).
- [x] ⭐ Interpolation d'images (type RIFE) pour des ralentis fluides sur l'anime à 24 i/s.
- [ ] Gel d'image, lecture inversée, boucles ping-pong de clips.
- [x] Frame blending pour adoucir les changements de vitesse.
**Acceptation :** une rampe de vitesse posée sur un temps reste calée sur la grille quand on change le BPM.

## Phase 15 — Détourage, tracking et IA
- [x] ⭐ Roto Brush : coup de pinceau sur une image, propagation aux suivantes.
- [ ] Tracking de points (position, échelle, rotation) pour coller texte, formes et effets sur un sujet.
- [ ] Tracking planaire (remplacer un écran, une affiche).
- [ ] Stabilisation, et ajout de tremblé caméra réaliste.
- [ ] Carte de profondeur générée (profondeur de champ, parallaxe 2,5D d'une image).
- [ ] Agrandissement IA (720p → 1080p / 4K).
- [ ] Suppression d'objet ou de texte incrusté (type Content-Aware Fill).
- [ ] Remplacement de ciel ou de fond à partir d'un masque.
**Acceptation :** un cœur suit la tête de Marin sur un plan de 3 s sans glissement visible.

## Phase 16 — Couleur et étalonnage
- [x] ⭐ Courbes, niveaux, exposition, teinte/saturation, luminosité/contraste.
- [ ] Roues chromatiques (lift, gamma, gain) et vibrance.
- [ ] Import de LUT `.cube`, LUT intégrées pour les styles d'edit courants.
- [ ] Correction sélective (qualificateur HSL).
- [ ] Looks en un clic : rose pastel, néon, VHS, noir et blanc contrasté.
- [ ] Scopes : histogramme, waveform, vectorscope.
- [ ] Pipeline flottant 16 bits de bout en bout (rendu Vello en 8 bits aujourd'hui), OCIO/ACES.
**Acceptation :** l'étalonnage rose de l'edit « her » se fait avec un seul calque d'effets et une LUT, sans solides empilés.

## Phase 17 — Effets et transitions
- [x] ⭐ Deep Glow (glow physique multi-rayons) en plus du glow additif.
- [x] ⭐ Aberration chromatique / décalage RVB natif et réglable.
- [x] ⭐ Shake de caméra prêt à l'emploi, calé sur les temps.
- [x] ⭐ Bibliothèque de transitions calées sur le temps (zoom, whip pan, spin, flash, glitch, luma fade, encre, formes) : posée sur une coupe, elle dure ½ ou 1 temps.
- [ ] Flous de zoom, radial et pixel motion blur sur la vidéo.
- [ ] Distorsions : warp, bulge, ripple, twirl, lens distortion, fish-eye.
- [ ] Glitchs : datamosh, bandes, compression, pixel sorting.
- [ ] Textures : VHS, film, poussière, rayures, light leaks, halation.
- [ ] Sharpen, unsharp mask.
- [ ] Lumières : god rays, lens flare, bloom anamorphique.
- [ ] Stylisation : contours, posterize, halftone, mosaïque, trame manga.
- [ ] Motion Tile, Mirror, kaléidoscope ; displacement map, gradient map.
- [ ] Chroma key, remplacement de couleur.
- [ ] Transitions par masque d'un objet et transitions automatiques selon le mouvement des deux plans.
- [ ] Pile d'effets réordonnable, bypass, presets d'effets sauvegardables.
**Acceptation :** reproduire tous les effets de la référence Instagram de l'edit 16:9 avec des effets natifs, sans copies de calques.

## Phase 18 — Synchro musicale avancée (le différenciateur)
Docs : `docs/engine/audio-sync.md`
- [x] ⭐ Montage automatique sur le rythme : clips choisis, coupes posées sur les temps selon l'énergie.
- [x] ⭐ Frappes séparées (kick, caisse claire, hi-hat, basse, voix) en pistes de marqueurs, et `onKick()`, `onSnare()`… dans les expressions.
- [x] ⭐ Séparation des pistes (voix, batterie, basse) intégrée.
- [x] ⭐ Tempo variable et carte de tempo éditable (« her » : 143 détecté au lieu de 144 BPM).
- [ ] Structure détectée et nommée : couplet, refrain, drop, pont.
- [ ] Paroles synchronisées : import LRC ou alignement automatique voix/texte.
- [x] Magnétisme sur les frappes, coupes suggérées.
- [ ] « Remplir sur le temps » : dupliquer un effet sur chaque frappe d'un type.
- [ ] Courbe d'énergie qui pilote l'intensité des effets.
- [ ] Mixage audio : volume, fondus, ducking, plusieurs pistes, filtres et reverb.
- [ ] Export de la carte rythmique vers d'autres logiciels.
**Acceptation :** à partir d'une musique et de 30 clips, un montage calé sur les frappes en moins d'une minute, retouchable ensuite.

## Phase 19 — Texte, formes, 3D et particules
- [x] ⭐ Système de particules : étincelles, pétales, cœurs, éclats ; émission depuis du texte ou une forme ; champs de force ; réaction à la musique.
- [ ] Texte sur chemin, texte → formes (v0.3 de la matrice).
- [ ] Styles mélangés par mot dans un calque, contours multiples, ombre longue, dégradés animés.
- [ ] Variable fonts (axes animables), emojis et polices couleur (COLR/CBDT), ruby (furigana).
- [ ] Sous-titres façon TikTok avec mise en relief du mot chanté ; rechercher-remplacer dans tous les textes.
- [ ] Pinceau vectoriel, crayon, gomme ; booléens éditables ; morphing de formes ; traits « dessinés à la main ».
- [ ] Import Figma et Illustrator (AI/PDF).
- [ ] 3D : lumières et ombres, profondeur de champ, extrusion de texte et formes, modèles glTF, caméra issue d'un tracking.
- [ ] Simulations simples : ressorts, rebonds, physique 2D, fumée stylisée.
**Acceptation :** des pétales qui éclatent sur chaque kick du drop, derrière Marin détourée.

## Phase 20 — Expressions, timeline et performance
- [ ] ⭐ Mode montage : timeline de coupe multipiste (ripple, roll, slip, slide, lame) en plus de la timeline de calques.
- [ ] ⭐ Cache disque des images rendues, persistant entre les sessions.
- [ ] Éditeur d'expressions avec autocomplétion, erreurs en direct et aide ; sliders et contrôles d'expression.
- [ ] API de scripts pour automatiser l'interface (type ExtendScript) ; plugins tiers (effets, importeurs, exporteurs).
- [ ] Nœuds visuels optionnels pour les animations procédurales.
- [ ] Précomposition d'un groupe de calques et édition sur place ; graphes de keyframes superposés ; copier-coller de courbes.
- [ ] Presets d'easing nommés et bibliothèque de courbes ; marqueurs de comp et de calque commentés.
- [ ] Historique visuel des versions, comparaison avant/après, mode présentation plein écran.
- [ ] Raccourcis et espaces de travail personnalisables, thème clair, accessibilité.
- [ ] Lecture temps réel garantie (proxys + résolution adaptative), regroupement des rendus hors écran de Vello.
- [ ] Rendu en arrière-plan, file sur plusieurs projets, rendu distribué.
**Acceptation :** l'edit 16:9 « her » se lit en temps réel en Demie, et se réexporte en moins de 30 s grâce au cache.

## Phase 21 — Export, templates, apprentissage et fiabilité
- [ ] ⭐ Templates d'edit d'anime : musique et clips déposés, montage dans un style choisi.
- [ ] Préréglages par plateforme (TikTok, Reels, Shorts, YouTube, X) avec débit et loudness adaptés ; normalisation LUFS.
- [ ] HEVC, AV1, encodeurs matériels (VA-API) ; export d'une plage ; miniature automatique.
- [ ] Export de montage vers Premiere, Resolve et Final Cut (XML / OTIO).
- [ ] Packs de presets partageables (transitions, textes, effets, LUT) et bibliothèque en ligne dans l'app.
- [ ] Templates paramétrables (couleurs, textes, médias exposés, type Essential Graphics) ; Google Fonts intégrées.
- [ ] Flathub, version web de prévisualisation, liens avec Blender, Krita, Resolve et OBS.
- [ ] Tutoriels interactifs, projets exemples décortiqués, « explique-moi ce calque ».
- [ ] Assistant IA intégré : « fais un edit dans le style de cette vidéo » génère le projet.
- [ ] Sauvegarde automatique versionnée et récupération après crash ; projets collaboratifs ; rapport de projet ; migrations testées du format.
**Acceptation :** un débutant produit un edit dans le style de la référence en suivant un template et un tutoriel intégré, sans aide extérieure.

---

## Journal des décisions
_(à compléter pendant l'exécution : date, décision, raison)_

- **2026-12-09 — Phase 0.** Dépendances Arch déjà présentes (rustup → Rust 1.100, ffmpeg 9.1, `vulkan-radeon` pour le GPU AMD Lucienne) : aucun `sudo` nécessaire.
- **2026-12-09 — Lints.** `clippy::unwrap_used = "deny"` au niveau du workspace (autorisé dans les tests via `clippy.toml`) pour faire respecter la règle « pas de `unwrap()` » ; `unsafe_code = "deny"`.
- **2026-12-09 — Dépendances inter-crates.** Pas déclarées tant que les crates sont vides (Cargo signale `unused_dependencies`) ; on les ajoute au fil des phases dans `[workspace.dependencies]`.
- **2026-12-09 — Binaires.** `kinetik-ui` produit le binaire `kinetik`, `kinetik-cli` le binaire `kinetik-cli` (noms attendus par le PKGBUILD).
- **2026-12-09 — Polices.** Depuis `google/fonts` (OFL). Seulement les graisses utilisées (Shippori 400/600/700, Zen Kaku 400/700/900, fontes variables pour Inter et Bodoni Moda) : ~36 Mo au lieu de ~70. Fontes variables renommées en `*-VF.ttf`. Détails dans `assets/fonts/README.md`.
- **2026-12-09 — Icône.** `assets/branding/kinetik.svg` = copie de `Icon/512.svg`.
- **2026-12-09 — Phase 1, maths.** Vecteurs et matrices : `glam` (`DVec2`, `DVec3`, `DMat4`), en f64 comme kurbo/Vello. `Animatable` est implémenté pour f32 **et** f64 ; le modèle utilise f64 pour les scalaires.
- **2026-12-09 — Ease.** Les types d'interpolation (Linear, Hold, Bezier AE) et les courbes Kinetik (`Named`, `CubicBezier`, `Spring`) sont fusionnés dans un seul `Ease` par côté de keyframe (`ease_in`/`ease_out`), au lieu de `interp_*` + `ease_*` séparés. Règle de segment : Hold > courbe globale en sortie de K0 > courbe globale en entrée de K1 > Bézier des deux poignées. La sémantique `kf()` de la référence (« la courbe du segment qui arrive sur la clé ») s'écrit avec `ease_in`.
- **2026-12-09 — Vitesses AE multidimensionnelles.** Évaluées sur une progression normalisée : `speed / span`, où `span` est signé pour les scalaires et vaut la norme pour les vecteurs (résultat identique à AE pour les scalaires, vérifié par test). L'interpolation **spatiale** (trajectoires Bézier de position) est reportée à la phase 5, avec l'édition de trajectoires dans le viewer.
- **2026-12-09 — Easings nommés.** Formules exactes de l'objet `E` de la référence, extrémités forcées à exactement 0 et 1 ; valeurs de référence calculées sous Node à partir du JS.
- **2026-12-09 — Ressort.** Sur un segment, le ressort est étiré sur sa durée de repos (seuil 0,1 %) pour se poser à la keyframe suivante (continuité garantie). `ressort(t)` en secondes physiques reste disponible.
- **2026-12-09 — Temps.** Les keyframes sont en temps **local** du calque (comme AE) ; `t_beats` y est une durée (sans offset). `in`/`out`/`start` des calques sont en temps de comp ; leurs `*_beats` incluent l'offset du tempo. `stretch` est en % (AE). Beats sans tempo : 120 BPM par défaut.
- **2026-12-09 — Parentage.** Référence par `LayerId` (champ `id` optionnel, `parent: Option<LayerId>`) ; parents introuvables et cycles ignorés sans panique.
- **2026-12-09 — Format RON.** Extension `implicit_some` (`in_beats: 0.0` comme dans `format-projet.md`, `Some(…)` accepté), valeurs par défaut omises, maps `BTreeMap` pour une écriture déterministe. Couleurs en hex sRGB quand c'est exact, sinon en linéaire `(r, g, b, a)`. Les chemins sont pour l'instant écrits en sommets ; la syntaxe SVG `points: "M…"` de la doc arrivera en phase 2. `kinetik-core` n'a que les conversions chaîne ↔ projet ; les fichiers seront gérés par `kinetik-io`.
- **2026-12-09 — Acceptation phase 1.** 108 tests verts (39 core, 62 anim, 7 de fumée) ; `examples/minimal.kinetik` relu puis réécrit est identique au caractère près.
- **2026-12-09 — Fusion en sRGB.** Les couleurs du modèle (linéaires) sont converties en sRGB à l'entrée de Vello, qui compose en sRGB : c'est le défaut d'AE (« Blend Colors Using 1.0 Gamma » désactivé) et le comportement des navigateurs, donc de la vidéo de référence. Le motion blur (phase 5) accumulera en linéaire flottant ; une option de fusion linéaire viendra avec les effets.
- **2026-12-09 — Chemins et propriétés.** Les chemins s'écrivent en syntaxe SVG (`path: "M… C… Z"`, alias `points` de `format-projet.md`) ; les propriétés statiques s'écrivent nues (`width: 2.0`), `Static(…)` reste accepté. Le modèle de formes suit AE : un groupe est une liste ordonnée d'éléments (générateurs, peintures, modificateurs, sous-groupes).
- **2026-12-09 — Opacité des groupes de formes.** Multipliée dans l'opacité des peintures du groupe (pas de calque isolé), comme lottie-web ; l'opacité et les modes de fusion **de calque** passent par une couche Vello isolée.
- **2026-12-09 — Trim Paths.** Sémantique AE/lottie-web : *Simultaneously* coupe chaque chemin avec la même plage, *Individually* les enchaîne sur la longueur totale. Longueur d'arc kurbo à 1e-6 près.
- **2026-12-09 — Tirets nuls.** Un tiret de longueur 0 avec terminaison ronde/carrée dessine un point (pointillés `[0, écart]`) ; kurbo/Vello les ignorant, ils reçoivent 1e-3 px pris sur l'écart suivant.
- **2026-12-09 — GPU obligatoire.** Rendu Vello sur wgpu (Vulkan, AA analytique `Area`), pas de repli CPU (`vello_cpu`) pour l'instant : la cible est une machine Arch avec un pilote Vulkan. Vello écrit la cible en alpha droit (vérifié par test).
- **2026-12-09 — Export H.264.** ffmpeg en sous-processus, RGBA sur stdin, CRF 16, `yuv420p`, `-tune animation`, dimensions paires forcées. Les métadonnées BT.709 passent par le filtre `setparams` : ffmpeg ≥ 7 ignore `-color_trc`/`-color_primaries` en sortie.
- **2026-12-09 — Golden tests.** 11 images via le vrai binaire `kinetik-cli render --frame` (`crates/kinetik-cli/tests/golden.rs`, projets dans `tests/golden/`) ; critères SSIM ≥ 0,995 **et** écart ≤ 3/255 (le SSIM seul ne voit pas un trait décalé d'un pixel sur une grande image). `KINETIK_BLESS=1` régénère.
- **2026-12-09 — Acceptation phase 2.** `examples/zigzag.kinetik` exporté en MP4 1080p30 (105 images, 61 img/s en release sur Radeon Renoir), lu par `mpv`, métadonnées `tv/bt709` complètes ; l'image 45 (50 %) décodée a un SSIM de 0,998 face au golden, couleurs à ±2 (FE7100 pour FF7300). 182 tests verts, clippy propre.
- **2026-12-09 — Texte, mise en page.** Parley 0.14 (fontique) pour l'horizontal, HarfRust en `TopToBottom` pour le vertical (formes `vert`, colonnes de droite à gauche, latin debout). Un « caractère » est un graphème ; ligatures `liga`/`clig` coupées pour animer chaque lettre. Origine d'un texte point = ligne de base de la première ligne (AE). Feature `complex-scripts` de Parley pour la coupure CJK par dictionnaire.
- **2026-12-09 — Polices déterministes.** Les polices livrées passent avant le système, avec des replis japonais (Zen Kaku / Shippori) et symboles (Noto Sans Mono, ajoutée pour les glyphes ▞░ du Glitch, OFL) explicites. `--no-system-fonts` (ou `KINETIK_SYSTEM_FONTS=0`) rend avec les seules polices livrées : utilisé par les golden tests. `--strict-glyphs` fait échouer le rendu sur un glyphe manquant (tofu).
- **2026-12-09 — Peinture du texte.** Comme `-webkit-text-stroke` : contour centré, par-dessus le remplissage (`over_fill`, désactivable pour ずっと). Dégradé CSS (angle, boîte du caractère par défaut). Un caractère semi-transparent ou flou est isolé dans sa propre couche. Pivot par défaut : centre de la chasse sur la ligne de base (AE) ; `char_origin` le place en fraction de la boîte (`(0.5, 0.7)` pour la référence).
- **2026-12-09 — Range Selector.** Square = couverture exacte (Smoothness 100 %) ou centre (0 %) ; autres formes évaluées au centre de l'unité, Ramp Up/Down prolongées hors plage. Ease High/Low = Hermite de pentes `1 − ease` (les deux à 100 % → smoothstep). Un premier sélecteur en Subtract sélectionne le complément. Les espaces sont exclues en Characters Excluding Spaces et en Words. Scale et Opacity interpolent vers la cible et se multiplient entre animators.
- **2026-12-09 — Presets.** Procéduraux, formules exactes de la référence (`rise`, `pop`, `slideIn`, `glitch`, `typeOn`, 今夜, ずっと, 揺れて), calculés en beats ; `rng(seed)` reproduit bit à bit. Typewriter, Decode, Wave et Kinetic hit (absents de la référence) suivent le même schéma. Les presets et les animators AE s'enchaînent dans l'ordre de la liste.
- **2026-12-09 — Flou par caractère.** Vello n'a pas de filtre de flou : gaussienne en copies décalées sommées (mode Plus) dans une couche isolée, jusqu'à 81 copies, variance exacte σ². Un vrai flou GPU séparable (rendu hors écran + compute) viendra avec les effets (phase 8) et remplacera ce noyau.
- **2026-12-09 — Acceptation phase 3.** Les 11 presets exportés sur « NIGHT DANCER » (Bodoni Moda) et 「今夜」 (Zen Kaku Gothic New) en MP4 1280×720, 120 images chacun à ~120 img/s en release, `--strict-glyphs` sans aucun tofu, polices système actives ; image 27 du Typewriter décodée : SSIM 0,9999 face au golden. 231 tests verts (dont 26 golden), clippy propre.
- **2026-12-10 — Lecture audio.** Décodage symphonia 0.6 (MP3, AAC/MP4, FLAC, WAV, Ogg Vorbis), gapless activé ; la liste d'éditions MP4 (`elst`), lue mais non appliquée par symphonia, est appliquée par Kinetik (sans elle, un M4A est décalé de ~21 ms). Lecture cpal avec rééchantillonnage hors ligne (sinc fenêtrée Blackman, 32 points) vers la cadence du périphérique ; le callback ne fait que des lectures atomiques.
- **2026-12-10 — Horloge maîtresse.** Le temps de lecture vient de l'audio : image écrite au dernier callback ÷ cadence + temps écoulé depuis ce callback − latence annoncée par cpal, borné aux images écrites et monotone entre deux `seek`. Sur PipeWire 48 kHz, écart audio − horloge murale constant à 0,3 ms près.
- **2026-12-10 — Analyse.** Enveloppes RMS 10 ms / pas 5 ms par bande (grave < 120 Hz, médium 1,5–5 kHz, large), flux log daté au **bord avant** de la fenêtre (une attaque franche y est vue d'abord). Tempo grossier par autocorrélation pondérée des multiples, fin par recherche exhaustive (pas 0,01 BPM × 5 ms de phase), puis moindres carrés sur les attaques nettes (départage les tempos voisins sur les extraits courts).
- **2026-12-10 — Premier temps fort.** Règle du contretemps : la caisse claire (flux médium) marque les temps 2 et 4, la grosse caisse (flux grave) départage dans l'autre paire ; repli sur le maximum du grave. Sans elle, NIGHT DANCER était décalé d'un temps.
- **2026-12-10 — Structure.** Énergie log par mesure et par bande, normalisée par l'écart-type de chaque bande ; nouveauté = écart moyen entre les 4 mesures avant et après ; pics par proéminence (> 0,75 écart-type au-dessus du plus haut des deux minima à ±4 mesures).
- **2026-12-10 — Mesures numérotées à partir de 1** (AE, DAW). La « mesure 36 » de la référence (comptée depuis 0) est notre mesure 37.
- **2026-12-10 — Export avec audio.** `-ss` avant `-i` (exact à l'échantillon pour l'audio), `adelay` si l'audio commence après la vidéo, `apad` + `atrim` à la durée exacte, `afade`, AAC 320 kb/s 48 kHz ; l'amorçage AAC est porté par la liste d'éditions MP4. Clic retrouvé à < 1 ms après aller-retour.
- **2026-12-10 — Sync report.** `kinetik-cli sync-report` : énergie de mouvement (écart absolu moyen de luminance, images réduites à 192×108), histogramme des hausses par phase sur 8 cases centrées. Tempo lu dans le projet ou donné par `--bpm`/`--first-beat`.
- **2026-12-10 — Acceptation phase 4.** NIGHT DANCER analysé en 0,6 s : 117,00 BPM, mesure 37 (refrain) à 74,037 s (3 ms de 74,040), section à 92,498 s, écart médian des attaques à la grille 1,6 ms. Export du refrain (Kinetic hit + Pop) avec audio : pic dominant en phase 0 (92 %). Test de bout en bout (`crates/kinetik-cli/tests/sync.rs`) : pic en phase 0 et audio exporté sur la grille à 5 ms près. 251 tests verts, clippy propre.
- **2026-12-10 — Rendu dans l'interface.** eframe 0.38 / egui_dock 0.23 sur wgpu 30, le même que Vello : un seul périphérique, Vello écrit directement dans une texture `Rgba8Unorm` enregistrée auprès d'egui (pas de relecture CPU). Vulkan demandé avec les limites complètes de l'adaptateur (les défauts d'egui visent WebGL2 et privent Vello du stockage en compute).
- **2026-12-10 — Cache d'images.** Textures GPU indexées par (révision du document, comp, taille, aperçu) et numéro d'image, LRU dans un budget de 1 Gio ; toute édition incrémente la révision. Les images en cache sont marquées sur la règle.
- **2026-12-10 — Annuler/rétablir.** Instantanés du projet entier (quelques Ko en RON-structures) ; un geste (glisser une valeur, une keyframe, une barre) est une seule étape. Autosave toutes les 2 min dans `$XDG_DATA_HOME/kinetik/autosave` (10 copies).
- **2026-12-10 — Édition musicale.** Avec un tempo, les keyframes créées dans l'interface sont stockées en beats, et les presets aussi (départ compté en beats depuis le début du calque). Magnétisme : 1/16 de temps, images, tête de lecture, keyframes, entrées/sorties, marqueurs, à 8 px. Mesures numérotées à partir de 1 sur la règle.
- **2026-12-10 — Pick whip** sans compensation de la transformation du parent (comportement d'AE avec Maj).
- **2026-12-10 — Polices de l'interface.** Polices d'egui + emoji monochromes (icônes), Zen Kaku Gothic New livrée en repli (noms japonais).
- **2026-12-10 — Capture de contrôle.** `KINETIK_SCREENSHOT=f.png` (+ `_ACTIONS`, `_FRAMES`) exécute des actions, écrit la fenêtre et quitte ; lancé dans un sway headless (`WLR_BACKENDS=headless`) car un compositeur Wayland ne donne pas d'images à une fenêtre masquée.
- **2026-12-10 — Acceptation phase 5.** Lecture d'une comp 1920×1080 à 60 img/s (Rise sur NIGHT DANCER + 今夜) : 59,7 img/s tenues, chaque image rendue hors cache (389 rendus, 1,1 ms de CPU par image), build release. Parcours texte + Rise sur le temps + zigzag Trim Paths + enregistrement + export H.264/AAC automatisé avec les opérations de l'interface (`crates/kinetik-ui/tests/acceptance.rs`, 3,7 s) ; interface vérifiée par captures. 273 tests verts, clippy propre.
- **2026-12-10 — Masques.** Sémantique AE (doc 01 §5) : Add, Subtract, Intersect, None, inversion, opacité, combinés dans l'ordre ; un premier masque actif en Subtract ou Intersect part du calque plein. Couverture composée puis appliquée en `DestIn` dans la couche isolée du calque.
- **2026-12-10 — Flou gaussien de calque.** σ = 0,3 × blurriness (`kBlurrinessToSigma` de lottie-web), plusieurs flous additionnent σ². Le calque est rendu hors écran dans sa boîte à l'écran élargie de 3σ + 2 px (bornée à la sortie), puis flou séparable en compute (passe horizontale vers un Rgba16F prémultiplié, passe verticale vers Rgba8), substitué à une image de remplacement de la scène principale par `override_image`. Plus de bandes, contrairement au noyau en copies (qui reste pour le flou par caractère).
- **2026-12-10 — Grain.** Effet `Turbulence` : algorithme de référence de `feTurbulence` (Filter Effects : Park–Miller, gradients de Perlin, raccord des tuiles, indices masqués après le raccord), généré en RVB linéaire puis encodé en sRGB, tuile mise en cache et répétée, décalage animable (`background-position`).
- **2026-12-10 — Arcs SVG.** `A`/`a` acceptés dans les chemins (annexe F.6.5 de SVG 1.1 : rayons agrandis si besoin), convertis en cubiques d'au plus 90° (billets à encoches, icône lune).
- **2026-12-10 — Générateur de la référence.** `examples/night-dancer.kinetik` n'est pas écrit à la main : `cargo run -p kinetik-cli --example night_dancer` traduit `night-dancer-motion.js` élément par élément (ordre du DOM inversé, le premier calque étant au-dessus). Scènes en précomps, avec un temps local `b − début` (A' : `b − 28`). Les `kf()` deviennent des keyframes en beats, avec l'easing nommé en entrée de clé. `camT` devient une chaîne de nulls (pulsation, rotation et échelle, x, y), pour garder les temps et easings propres à x et à y. La pulsation est une clé outExpo par temps (2^(−10u) ≈ e^(−7u)). Les mouvements procéduraux (oscillations, dérive repliée des formes floues, ellipse de B) sont échantillonnés aux images puis simplifiés (0,05 px, 0,02°). Les formes floues sont en précomp (opacité de conteneur). Le texte est placé comme la boîte CSS : ligne de base = haut + demi-interligne + ascendante, et l'interligne `normal` vient de `hhea`. Le « ✱ » du HUD est dessiné, aucune police livrée ne l'ayant. L'extrait audio n'est pas versionné (`examples/night-dancer.m4a`).
- **2026-12-10 — Acceptation phase 6.** Export complet (615 images, 1080p30, avec l'audio) comparé image par image. Contre `night_dancer_motion.mp4`, qui s'arrête à 16,87 s (506 images) : SSIM moyen 0,977 sur les scènes 2D (A 0,974, B 0,981, C 0,986, B' 0,981, A' 0,965). Contre `draft.mp4` (même moteur, sans sous-images, 615 images) : 0,987 (FIN 0,9996). Synchro au plus près : SSIM 0,980 au décalage 0, 0,947 à ±1 image ; audio AAC exporté calé sur celui de la référence (corrélation croisée : 0 ms). Export en 59 s (10,4 img/s, build debug). Aucun glyphe manquant (`--strict-glyphs`). 286 tests verts, clippy propre. Écart restant : le motion blur de la référence (4 sous-images et flou directionnel de caméra), qui relève de la phase 7, comme la 3D de la scène D (SSIM 0,93 avec ses seuls éléments à plat).
- **2026-12-10 — Calques 3D.** Champs 3D séparés et omis par défaut (`position_z`, `anchor_z`, `scale_z`, `orientation`, `rotation_x/y`) : un projet 2D ne change pas. Ordre AE `T · R(orientation) · Rx · Ry · Rz · S · T(−ancrage)`, règle de la main droite (X à droite, Y vers le bas, Z vers le fond) ; ignorés si le switch 3D est éteint. Caméra : calque `Camera` (zoom en px, point d'intérêt optionnel), la plus haute caméra visible est active, sinon caméra par défaut d'AE (zoom = largeur × 1,39, reculée de son zoom). En CSS, Z va vers le spectateur : `rotateX/Y(θ)` CSS = rotations de −θ.
- **2026-12-10 — Rendu 3D vectoriel.** Pas de texture déformée (floue sur un sol vu en rasant) : le dessin d'un calque 3D passe par un `Canvas` projeté qui aplatit les tracés à 0,05 px d'écran, les découpe dans le repère caméra (plan proche à 1 px, cadre élargi d'une comp de chaque côté ; Sutherland–Hodgman) et les projette. Les traits deviennent des contours remplis avant projection. Précomps, masques et flous de calques 3D suivent.
- **2026-12-10 — Dégradés en perspective.** Une homographie ne conserve pas les dégradés. Les tuiles à affine locale laissaient des joints d'anticrénelage (Vello multiplie la couverture d'une couche à sa couleur : `Copy` efface toute la boîte, `DestOut` puis redessin double l'atténuation). Solution exacte : couverture rendue par Vello hors écran, puis `paint.wgsl` évalue le dégradé par pixel en remontant au plan (arrêts sRGB, alpha prémultiplié comme peniko/CSS). Les tuiles restent en repli (images, dégradés coniques, 3D imbriquée, zone > 4096²).
- **2026-12-10 — Tri en profondeur.** Calques 3D consécutifs (un calque 2D les sépare, comme AE) : tests de plans de Newell sur les coins de leur boîte dans le repère caméra (un calque entièrement derrière le plan d'un autre passe avant), départage par distance du centre, coplanaires dans l'ordre de la pile, cycles rompus par le plus lointain. Le sol reste sous les cartes même quand leur centre est plus loin.
- **2026-12-10 — Motion blur.** Sous-image k sur N à `t + phase/360/fps + (k + ½)/N · angle/360/fps`. Seuls les calques au switch actif sont décalés (parents et caméra évalués au même instant). Une précomp au switch actif transmet le décalage à son contenu. Moyenne sur le GPU en float linéaire prémultiplié, puis sRGB. Mode adaptatif : 2 px de déplacement par échantillon (ancrage et 4 points à 100 px, précomps comprises), au plus `samples`, une seule image si rien ne bouge.
- **2026-12-10 — Flou de caméra.** Le flou directionnel des fouettés de la référence (`applyMB` : vitesse caméra sur une image, plafonnée à 10 px, nulle sous 1,2 px) est un flou gaussien anisotrope : deux effets Gaussian Blur, horizontal et vertical, sur une précomp « monde ». Les écarts types sont calculés par le générateur aux instants des sous-images (les expressions arrivent en phase 9).
- **2026-12-10 — Acceptation phase 7.** Scène D en 3D (ciel à Z = 6000, sol de 20 000 px, ombres elliptiques, 6 cartes en précomps qui tombent et basculent, 46 bâtons, 5 points). Caméra = chaîne de nulls 3D ; la perspective CSS (origine à 46 %) est une caméra AE dans une précomp plus haute, remontée de 87,2 px. Motion blur de `render.mjs` : 270°, 4 sous-images centrées. Export complet en 2 min (5 img/s, build debug). SSIM contre `night_dancer_motion.mp4` : 0,992 sur les scènes 2D (0,977 en phase 6 sans motion blur), 0,970 sur D, environ 0,990 sur les 506 images communes. Écart restant sur D : défauts de rendu 3D de Chrome dans la référence (cartes à moitié coupées, plan du ciel qui recouvre les étiquettes à l'écran), non reproduits. 300 tests verts (dont 31 golden), clippy propre.
- **2026-12-10 — Modificateurs de formes.** Formules de lottie-web (export bodymovin d'AE) : Round Corners (poignées 0,5519, rayon ≤ demi-segment), Zig Zag (`ridges` points par segment et sommets alternés le long de la normale ; segments droits paramétrés linéairement ; lisse : poignées tangentes), Pucker & Bloat (sommets vers le centre, poignées à l'opposé). Repeater : copie les chemins **et** les peintures au-dessus dans le groupe, copie k = `M^⌊k+offset⌋ · P(fraction)` avec `M = T(position)·T(ancrage)·R·S·T(−ancrage)`, opacité interpolée, « Below » (défaut d'AE) ou « Above ». Twist (rotation ∝ distance, après subdivision), Wiggle (bruit de valeur déterministe, corrélation entre sommets), Merge Paths et Offset Paths par i_overlay (polygones aplatis à 0,05 unité ; limite de miter L ↔ angle 2·asin(1/L)).
- **2026-12-10 — Masques avancés.** Lighten, Darken et Difference = union, intersection, ou exclusif des couvertures (exacts pour des masques opaques). Expansion : décalage du chemin, joints ronds. Contour progressif : couverture du masque floutée hors écran sur le GPU (σ = feather / 2 par axe), puis composée selon le mode. Sans effet dans un plan 3D projeté.
- **2026-12-10 — Caches de piste.** Alpha, alpha inversé, luma, luma inversé ; cache implicite = calque juste au-dessus (non dessiné lui-même, AE classique), ou calque désigné (dessiné normalement). Luma = luminance Rec. 601 × alpha (transparent = noir), convertie en alpha par `luma.wgsl`. Un cache hors de sa durée masque tout, sauf inversé. Stencil / Silhouette Alpha = `DestIn` / `DestOut` sur tout ce qui est dessous ; versions Luma par la même conversion.
- **2026-12-10 — Modes de fusion complets.** Ceux de Vello, plus 11 modes qui lisent l'arrière-plan (Linear Burn/Dodge, Vivid/Linear/Pin Light, Hard Mix, Subtract, Divide, Darker/Lighter Color, Dissolve) : l'arrière-plan (calques de la comp en dessous, fond compris au premier niveau, récursivement) et le calque sont rendus hors écran, puis `blend.wgsl` applique la formule et la composition du W3C. Le fond de la comp racine fait partie de la composition, comme le fond de page de la référence (le grain en Multiply en dépend). Une précomp n'est isolée que si un de ses calques a un mode de fusion : une couche pleine image de plus par précomp épuisait la mémoire de Vello, qui rend alors une image vide sans erreur (golden de bout en bout `night-dancer` ajouté).
- **2026-12-10 — Effets.** Pile évaluée en trois familles :
  - effets de contenu dans la couche isolée du calque : Fill (`SrcAtop`), Gradient Ramp, Linear Wipe (dégradé d'alpha) et Radial Wipe (dégradé conique, extension Repeat) ;
  - passes GPU enchaînées sur le calque rendu hors écran (`pass.wgsl`), puis flou gaussien : Tint, Directional Blur (σ = longueur / 2), Turbulent Displace (Perlin fractal en repère du canevas) ;
  - composition : Drop Shadow (silhouette `SrcIn`, floutée, décalée, dessous ; 0° = vers le haut) et Glow (seuil de luminance, flou σ = rayon / 2, ajouté en Plus, intensité répétée au-delà de 1) ; Echo redessine le calque à `t + k·time` avec son repère à cet instant.
  Fractal Noise = effet Turbulence.
- **2026-12-10 — Import SVG.** usvg 0.51 sans texte (aucune police chargée). Chaque chemin devient un groupe : sous-chemins, puis contour et fond dans l'ordre de peinture. Transformations appliquées aux coordonnées (un groupe AE ne cisaille pas), épaisseur et tirets à l'échelle moyenne, opacité des groupes reportée sur les peintures. Dégradés linéaire et radial en coordonnées absolues. Non importés : texte, images, motifs, masques, filtres. `kinetik-cli import-svg` et Fichier > Importer un SVG.
- **2026-12-10 — Acceptation phase 8.** Un golden par famille : `modifiers` (8 modificateurs), `masks-advanced`, `mattes`, `blend-modes` (11 modes GPU ; modes Vello dans `layers`), `effects` (9 effets ; Gaussian Blur dans `blur`, Fractal Noise dans `grain`), `svg-import`, plus le garde-fou `night-dancer`. 38 golden, 319 tests verts, clippy propre.
- **2026-12-10 — Expressions.** QuickJS (rquickjs 0.15, mode `parallel` pour que le rendu reste transférable entre fils), sans fichier ni réseau, 64 Mio et 200 ms au plus par évaluation (interruption : la valeur des keyframes est gardée, l'erreur affichée). AE applique `+ - * /` aux tableaux, que JavaScript n'a pas : le code est analysé par oxc puis réécrit **sur le texte**, aux positions des nœuds (`a + b` → `$add(a,b)`, `-v`, `+=`…), car l'API de construction d'arbre d'oxc change à chaque version. Évaluation non stricte (`s = 1` sans déclaration, comme AE), la dernière valeur est le résultat. API dans un prélude JS : `value`, `time`, `thisComp/thisLayer/thisProperty`, `layer().transform.*`, `effect()()` (contrôles Slider/Point/Checkbox), `valueAtTime`, `velocityAtTime`, `key`, `numKeys`, `nearestKey`, marqueurs, `loopIn/loopOut` (cycle, pingpong, offset, continue), `linear`, `ease*` (courbes de lottie-web), `wiggle`, `random` et `gaussRandom` déterministes, `noise`, maths vectorielles ; `beat`, `bar`, `beatPhase`, `bpm`, `onBeat(decay)`, `audio.amp(band)`, `stagger()`.
- **2026-12-10 — Expressions au rendu.** Table `expressions` par calque, chemin → code. Les transforms passent par une accroche de `kinetik-anim` (`TransformHook`) : parents, caméra 3D, opacité et motion blur voient les valeurs après expression. Les autres calques sont lus **avant** leurs propres expressions (pas de récursion). Les natives lisent un instantané de la comp pris une fois par image. `audio.amp()` lit les enveloppes RMS par bande de la musique de la comp, décodée et analysée une fois et normalisée par son maximum. Éditeur dans le panneau Propriétés ; actions « Pulser sur les basses » et « Pulser sur le temps ».
- **2026-12-10 — Templates et assistant.** Crate `kinetik-templates` (pure) : 5 styles (Editorial Night, Swiss Grid, Y2K Chrome, Brutalist Mono, Lyric Minimal) et 4 mises en page (collage, grille, pile, un mot par temps). Une précomp par ligne, sur des mesures entières, puis une carte titre d'une mesure. Mots entrés sur des quarts de temps, le plus long est le héros. Mise en page mesurée avec les vraies polices ; japonais découpé en groupes de deux caractères, ponctuation et caractère final rattachés. Caméra « snap & drift » à chaque mesure et pulsation en expression (`onBeat()`), éclairs aux coupes, grain, motion blur adaptatif. `kinetik-cli assistant` et Fichier > Assistant analysent la musique (tempo, grille) et démarrent sur la section la plus énergique, ou sur la mesure la plus proche de `--start`.
- **2026-12-10 — Acceptation phase 9.** NIGHT DANCER (MP3 complet) et 4 lignes : 117,00 BPM, montage à partir de la mesure 88 (178,65 s), projet généré en 1,2 s, export H.264 + AAC de 20,5 s en 59 s (build debug), soit environ une minute au total. Test automatisé (`crates/kinetik-cli/tests/assistant.rs`) : musique synthétique à 120 BPM, BPM retrouvé, départ sur la grille, 5 scènes rendues sans glyphe manquant. Suite d'expressions (`kinetik-expr`) et lien audio de bout en bout (`audio_link.rs`). 331 tests verts, clippy propre.
- **2026-12-10 — Formats d'export.** Le format suit l'extension : H.264 `.mp4`, ProRes 4444 `.mov` (alpha 16 bits, audio PCM), VP9 `.webm` (alpha, Opus), GIF (palette calculée sur la vidéo, tramage Sierra, transparence) et séquences PNG `img_####.png` en 8 ou 16 bits. Option « RVB + alpha » (`--alpha`) : le fond de la comp n'est pas rendu. Le rendu Vello est en 8 bits par canal : le PNG 16 bits élargit exactement (`v × 257`) mais n'ajoute pas de précision. Test : les quatre codecs décodés par ffmpeg gardent transparence et couleur.
- **2026-12-10 — Lottie.** Export structurel (bodymovin 5.12) : précomps en assets avec remappage temporel, solides, nuls, formes élément par élément, masques, caches, modes de fusion, parentage. Le texte est converti en contours, un groupe par caractère, animé par les text animators. Ressorts, beats et expressions n'existent pas en Lottie : chaque propriété est **échantillonnée image par image puis simplifiée** (clé gardée si l'interpolation linéaire s'écarte de plus de 0,05 px / 0,05 % / 0,02°), ce qui reproduit exactement les images entières. Vérifié dans lottie-web face au rendu Kinetik (formes, pointillés, dégradés, caches, masques, texte japonais du montage Editorial Night). Pour lottie-web, trois adaptations : noms de pointillés uniques (sinon le calque disparaît), premier masque Add inversé exporté en Subtract, cache désigné dupliqué juste au-dessus de sa cible. Ce que lottie-web ne lit pas (Merge Paths, Twist, luma inversé) ou que Lottie n'a pas (effets, flou, 3D) est signalé par des avertissements.
- **2026-12-10 — Formats prédéfinis et file de rendu.** `kinetik_export::render_comp`, commun à la CLI et à l'application, avec 11 formats prédéfinis (H.264, 1080p, 4K, vertical 1080×1920, carré, portrait 4:5, ProRes alpha, WebM alpha, GIF 720 px, PNG 16 bits, Lottie). Taille différente de la comp : mise à l'échelle Lanczos, image centrée sur le fond (comme le module de sortie d'AE ; régler la comp pour un rendu natif plus net). Application : Ctrl+M ajoute la comp à la file d'attente de rendu, Ctrl+Alt+0 l'ouvre ; rendu en tâche de fond, élément par élément, interruptible. CLI : `--preset`, `kinetik-cli presets`.
- **2026-12-10 — Paquet Arch.** `packaging/arch/PKGBUILD` (`kinetik-git`) : release, icônes PNG 16→512 par `rsvg-convert` (dessin 32 px jusqu'à 48 px), lanceur `.desktop` (app_id Wayland `kinetik`), type MIME `application/x-kinetik`, polices dans `/usr/share/kinetik/fonts` avec leurs licences OFL, exemples, `check()` sur `kinetik-core` et `kinetik-anim`. Plus aucun chemin de compilation dans les binaires : polices du dépôt cherchées au-dessus de l'exécutable, `--remap-path-prefix` et `-ffile-prefix-map` (QuickJS). Paquet construit en ~15 min sur la machine bridée (44 Mo). Paquet déballé hors du dépôt : NIGHT DANCER rendu avec `--strict-glyphs` sur les seules polices installées, GIF prédéfini exporté. 343 tests verts.
- **2026-12-10 — Résolution réduite.** La scène est mise à l'échelle à sa racine (`Affine::scale`) : rendus hors écran, flous et effets suivent. En Demie, Tiers et Quart, le SSIM face au rendu plein réduit par moyenne de blocs dépasse 0,995 sur toutes les scènes testées (formes, flous, effets, texte japonais, NIGHT DANCER). Viewer en Auto par défaut (la résolution suit le zoom, comme AE). Les formats prédéfinis d'une autre taille sont désormais rendus directement à l'échelle (net) au lieu d'un Lanczos.
- **2026-12-10 — Rendu parallèle.** Un `Renderer` jumeau par fil : même périphérique GPU, polices partagées sans relire le disque (`FontDb::fork`), moteur d'expressions propre. Images livrées dans l'ordre, octet pour octet identiques au rendu sur un fil (test). Viewer : pré-rendu des images suivantes pendant la lecture (RAM preview) ; une image en retard est remplacée par la précédente au lieu de bloquer. Fils par défaut : cœurs, 4 au plus, bornés par la mémoire libre (≈ 500 Mio de mémoire GPU par fil sur l'APU Renoir ; au-delà, OOM).
- **2026-12-10 — Mesures (release, Renoir bridé).** Export NIGHT DANCER 1080p : 88 s sur 1 fil, 84 s sur 2 ; en Demie, 39,5 s sur 1 fil et 33 s sur 3. Le goulot est le GPU intégré (flous, rendus hors écran, sous-images de motion blur), pas la construction des scènes. Lecture dans le viewer : 10,7 i/s en Intégrale, 22 en Auto (Demie au zoom ajusté), 58,7 en Quart. Piste d'optimisation : regrouper les rendus hors écran de Vello (un appel par flou aujourd'hui).
- **2026-12-10 — Ergonomie AE et débutants.** Barre d'outils, barre du bas du viewer, thème gris/bleu d'AE, en-têtes de colonnes, espaces de travail (Maj+F10/F11/F12), panneaux Aperçu et Info ; menus clic droit sur calques, keyframes, propriétés, viewer, timeline, règle et projet ; 28 actions nouvelles aux raccourcis d'AE. Espace Apprendre (guide en 6 étapes qui se cochent selon le projet) et « Mots sur le tempo » (un mot par ½ temps à 1 mesure, preset ou template : mot héros sur le premier temps de la mesure). Captures de contrôle dans un sway sans écran (`WLR_BACKENDS=headless`), la fenêtre de l'utilisateur masquant celle des tests.
- **2026-12-10 — Licence.** Passage de GPL-3.0-or-later à la **PolyForm Noncommercial 1.0.0** à la demande du détenteur des droits (« Required Notice: Copyright (c) 2026 ItzVyral », à conserver dans toute copie). Ce n'est plus une licence open source au sens de l'OSI (usage commercial interdit). Dépendances compatibles : toutes permissives, sauf symphonia (MPL-2.0, copyleft par fichier, non modifié). `NOTICE` recense les composants tiers ; licence et notice installées avec le paquet et l'AppImage.
- **2026-12-10 — AppImage.** AppDir assemblé à partir d'un arbre installé (ou d'un build release sans chemins de compilation), runtime type 2 et `appimagetool` officiels (non versionnés). Les binaires ne dépendent que de glibc, libgcc, fontconfig et alsa-lib ; Vulkan, Wayland et X11 viennent du système. `AppRun --install` copie l'AppImage dans `~/Applications` et installe lanceur, icônes et type MIME dans `~/.local/share`, sans sudo. 44 Mo. Vérifié hors du dépôt : rendu CLI de NIGHT DANCER avec les seules polices embarquées, interface lancée, installation et désinstallation dans un HOME temporaire.
- **2026-12-10 — Portrait et promo.** Le template collage gère le 9:16 (héros sur toute la largeur, soutiens empilés, décors en bas, dérive de caméra réduite) ; `kinetik-cli assistant --size 1080x1920`. Golden test `assistant-portrait`. Vidéo promo (`packaging/promo/make.sh`) : beat original généré en Python à 120 BPM (détecté à 120,00 BPM, écart médian 0 ms), 7 lignes, 18 s, rendue en 32 s.
- **2026-12-10 — Calques métrage.** `LayerKind::Footage` est enfin rendu : ffmpeg en sous-processus (RGBA sur stdout), image `⌊t·fps⌋` du temps de calque, lecture séquentielle et relance avec `-ss` exact (une demi-image avant) en arrière ou au-delà de 48 images ; 48 images en cache et 6 décodeurs au plus, partagés par les fils de rendu (le pré-rendu parallèle ne relance pas ffmpeg). `Asset.size` donne la boîte du calque : sans elle, les effets hors écran (flou directionnel, caches) ne dessinaient rien. Golden test `footage` (mire ffmpeg avec compteur d'images). Premier usage : un edit 9:16 de 34 plans sur 26,7 s. Constat au passage : `analyze` donne 143,00 BPM sur « her » (JVKE) alors que les caisses claires tombent à ±12 ms d'une grille à 144 BPM (écart médian annoncé : 31 ms) ; à reprendre.
- **2026-12-10 — Feuille de route « mieux qu'After Effects ».** Phases 12 à 21 ajoutées à la demande de l'utilisateur, après deux edits vidéo (9:16 et 16:9) faits avec Kinetik. Priorités de la phase 12 : import vidéo dans l'interface, calques d'effets (le modèle les a, le moteur les ignore), détourage automatique d'un personnage (texte derrière lui). Le détourage et le tracking, notés « hors périmètre » dans la matrice de parité, entrent au plan. Les phases 12+ ne dépendent pas de la phase 11 (facultative).
- **2026-12-10 — Correctifs du tempo au plan.** Phase 11 bis ajoutée avant la phase 12 : deux correctifs committés par la session dédiée (recherche fine élargie, score moyen par temps), la fenêtre de 40 ms des basses encore en cours, et la tempo map par segments rendue nécessaire par « her » (sections déphasées entre elles). Rien n'est poussé tant que ce travail n'est pas fini et vérifié.
- **2026-12-10 — Priorité aux ⭐.** À la demande de l'utilisateur, la phase 11 bis est mise de côté (essai de carte de tempo par segments dans `git stash`, « wip 11 bis » : la découpe aux sections d'énergie laissait trois segments au-dessus de 15 ms sur « her ») et les tâches ⭐ passent en premier.
- **2026-12-10 — Import de métrage.** Fichier › Importer (Ctrl+I, comme AE) et glisser-déposer reconnaissent le type : vidéo ou image → asset (`size` lue par ffprobe) et calque métrage au temps courant, ajusté pour tenir entier dans la comp, point d'ancrage au centre, durée de la vidéo (image fixe : jusqu'à la fin de la comp) ; musique → musique de la comp ; SVG → calque de forme ; `.kinetik` → ouverture. Chemin relatif au dossier du projet quand le média s'y trouve. « Importer une musique » garde son entrée de menu, sans raccourci.
- **2026-12-10 — Calques d'effets.** Rendus comme les modes de fusion GPU : tout ce qui est dessous est rendu hors écran, les effets du calque y sont appliqués (flou gaussien et directionnel, Tint, Turbulent Displace, Glow), puis le résultat est posé à travers la silhouette du calque (un solide de la taille de la comp avec son transform et ses masques) à son opacité ; sans effet, rendu identique au pixel près (test). Golden test `adjustment`. Interface : Ctrl+Alt+Y, menu Effet (12 effets, valeurs par défaut en RON), E affiche les paramètres d'effets dans la timeline (`PropId::Effect`, keyframes et graph editor compris), pile réordonnable dans le panneau Propriétés.
- **2026-12-10 — Détourage (IA locale).** Modèle ISNet entraîné sur l'anime (`skytnt/anime-seg`, Apache-2.0, 176 Mo, téléchargé au premier usage dans `~/.local/share/kinetik/models`), exécuté par tract (Rust pur) dans la nouvelle crate `kinetik-vision`. Le fichier ONNX a des tailles de redimensionnement figées : entrée 1024² obligatoire (image mise au carré avec bandes). 7,7 s par image sur un fil (Renoir bridé) ; 576 Mo par fil, d'où un fil par cœur borné par la mémoire libre (8 fils : 4× plus rapide). Images tenues de l'anime (écart moyen < 1/255) calculées une fois : 6 calculs pour 12 images sur un plan de Marin. Confiance nettoyée par un smoothstep 0,3–0,7 et médiane temporelle sur 3 images. Masque en FFV1 gris (lisible comme un métrage), copie détourée au-dessus du clip avec cache de luminance implicite. Dans l'interface, `kinetik-cli segment` tourne en sous-processus `nice -n 19`. Limite constatée : sur un fond très stylisé (pluie bleue dense en trame, plan de Gojo), le modèle prend le fond pour le personnage une image sur deux ; sur un décor ordinaire (Marin au téléphone), le texte passe proprement derrière elle, cheveux compris. Retouche manuelle : Roto Brush, phase 15.
- **2026-12-11 — Bibliothèque de clips (phase 13 ⭐).** Vignettes des clips dans la timeline (une image par position, extraites par ffmpeg en tâche de fond, 120 au plus par média) et forme d'onde de leur audio, normalisée au pic du clip (l'audio des épisodes est faible, ≈ −30 dB). Panneau Bibliothèque : cartes qui défilent au survol, moniteur source avec barre de lecture, points d'entrée et de sortie (I, O quand le pointeur est sur le panneau, comme le moniteur source de Premiere ; stockés dans `Asset.marks`), glisser vers la timeline (posé à l'instant visé, magnétisme compris) ou le viewer, import sans calque.
- **2026-12-11 — Temps et vitesse (phase 14 ⭐).** `Layer.time_remap` (Time Remap d'AE) : temps de calque → instant du contenu, pour les métrages et les précomps ; Ctrl+Alt+T l'active avec deux clés à vitesse normale, la courbe s'ouvre dans le graph editor. Ctrl+Alt+V pose une rampe sur le temps le plus proche : ralenti (0,35 temps de média sur le temps qui précède), frappe en accéléré (1,15 temps sur le demi-temps qui suit), retour au même point du média qu'à vitesse constante ; clés en beats, donc calées sur la grille quand le BPM change (test : à 60 BPM, la frappe passe de 2 s à 4 s). Fusion d'images (Frame Blending d'AE, `06-motion-blur-rendu.md` §5) : mélange ou mouvement des pixels, inactive à vitesse normale ; interpolation entre **dessins distincts** (images tenues de l'anime regroupées), sinon un ralenti d'un anime « en 2 » saccaderait encore. Pixel Motion par flux optique classique (blocs hiérarchiques à ≈ 960 px, projection des flux de Baker et al.), sans modèle à télécharger : ≈ 0,3 s de plus par image 1080p, flux en cache par paire de dessins. Les rampes l'activent d'office. Limite : une mèche **redessinée** (et non déplacée) se déchire un peu à mi-chemin ; un modèle type RIFE ferait mieux, à proposer plus tard.
- **2026-12-11 — Roto Brush (phase 15 ⭐).** Outil Alt+W (comme AE) sur un calque vidéo : coups verts sur le sujet, rouges avec Alt sur le décor, taille réglable, coups gardés dans le calque (`Layer.roto`, px et s du média). Sans modèle : segmentation par **distance géodésique** depuis les coups (un pas coûte 1 + 200 × écart de couleur : les traits de contour de l'anime font barrière), bord de l'image en arrière-plan supposé avec un handicap de 60 px (un sujet qui touche le cadre le garde) ; propagation image par image par **flux optique** (celui de Pixel Motion), masque érodé de 3 px en graines, bande incertaine re-segmentée sur la nouvelle image ; bords à la taille du média par **filtre guidé** (He et al.) ; images tenues reprises. Un coup posé plus loin corrige la suite. Masque FFV1 et copie détourée comme le détourage IA (`kinetik-cli roto`, priorité basse). Plan de Marin (104 images 1080p) : 12 s ; un coup rouge suffit à retirer le décor flou peu contrasté, le masque suit les cheveux sur tout le plan (mèches qui volent un peu crénelées en fin de plan).
- **2026-12-11 — Correction colorimétrique (phase 16 ⭐).** Niveaux, courbes, exposition, teinte/saturation, luminosité/contraste, formules dans `docs/after-effects/09-couleur.md` (valeurs de référence testées). Les quatre effets canal par canal sont compilés sur le CPU en une table de 65 points (maître + R, V, B), une seule passe GPU ; teinte/saturation passe en TSL. Valeurs encodées sRGB comme un projet AE 8/16 bits, exposition en lumière linéaire. Courbes en cubique monotone (Fritsch–Carlson, pas de dépassement, contrairement à la spline de Photoshop). AE ne publie pas sa courbe Luminosité/Contraste non « Legacy » : Kinetik utilise une puissance (luminosité) et une courbe en S symétrique (contraste) qui gardent noirs et blancs. Sur un calque d'effets, l'étalonnage s'applique à tout ce qui est dessous. Éditeur de courbes dans le panneau Propriétés (qui défile désormais). Golden `color-correction`.
- **2026-12-11 — Effets et transitions (phase 17 ⭐).** **Deep Glow** : six flous gaussiens de rayons doublés additionnés, cœur saturé et longue traîne, teinte et exposition (`06-motion-blur-rendu.md` §6) ; comme l'addition se fait sur des valeurs sRGB et non en lumière linéaire (le plugin d'origine), les grands rayons pèsent plus (√2 par octave) pour garder la traîne visible. **Aberration chromatique** : décalage du rouge et du bleu, directionnel ou radial depuis le centre (§7). **Secousse caméra sur les temps** : un nul au centre, parent des calques libres, dont position, rotation et échelle suivent `onBeat()` × `noise()` ; quatre curseurs (amplitude, rotation, zoom, amorti) animables. **Transitions** (clic droit › Transition sur la coupe, ½ ou 1 temps, clés en beats) : zoom, whip pan (les deux plans côte à côte glissent ensemble, sinon l'image de la coupe est noire), spin, flash (solide blanc), glitch (calque d'effets par à-coups maintenus), fondu lumineux (surexposition), encre et formes (cache alpha qui grandit, tache déformée par Turbulent Displace ou carré tournant ; le plan sortant est prolongé dessous). Démonstration : 9 plans, 8 transitions, 270 images 960×540 rendues en 7 s.
- **2026-12-11 — Synchro musicale avancée (phase 18 ⭐).** **Pistes séparées** sans modèle (`docs/engine/frappes-et-pistes.md`) : HPSS par filtres médians (Fitzgerald) pour la batterie, harmonique sous 250 Hz pour la basse, harmonique centrée en stéréo (Avendano) dans la bande vocale pour la voix, le reste en complément exact (somme = morceau). **Frappes** : grosse caisse, caisse claire et charleston classés par la hausse d'énergie linéaire de trois bandes de la piste batterie (le flux logarithmique seul prenait des fuites sur silence pour des frappes) ; basse et voix gardées seulement si le niveau monte durablement (une fuite de grosse caisse dans la basse retombe en 50 ms). Groove synthétique : rappel et précision ≥ 90 % à ±25 ms ; NIGHT DANCER entier en 3,7 s, 90 % des grosses caisses sur les temps de la grille. Pistes de frappes dans la comp, affichées sur la forme d'onde, magnétisme sur grosse caisse et caisse claire, `onKick()`, `onSnare()`, `onHat()`, `onBass()`, `onVoice()`, `onHit()`, `hitCount()`. **Montage auto** (bibliothèque) : clips en rotation reprenant où ils s'étaient arrêtés, plans de 4, 2 ou 1 temps selon l'énergie de la mesure (frappes de batterie), coupe sur la grosse caisse exacte quand ça s'emballe, dans une nouvelle comp. **Carte de tempo** : jusqu'à 16 changements de BPM (tableau fixe, `Tempo` reste `Copy`), suivie par la grille, le magnétisme, les in/out et marqueurs en beats, `beat`/`bpm`/`onBeat` des expressions ; éditeur dans les réglages de la comp. Limite : une durée relative sans position (`beats_to_duration`, clés d'un calque converties sans son point de départ) garde le tempo de base.
- **2026-12-11 — Particules (phase 19 ⭐).** Nouveau type de calque `Particles` (`docs/engine/particules.md`) : étincelles, pétales (qui balancent et se retournent), cœurs, éclats, points, étoiles. Rendu pur : naissances recalculées à chaque image (débit animable cumulé à pas fixe, rafales tous les N temps ou sur chaque frappe détectée), tirages par hachage (graine, numéro), mouvement intégré depuis la naissance à pas fixe de 1/120 s ; gravité et vent, résistance de l'air, turbulence sans divergence, attracteur. Émission depuis les **contours d'un autre calque** (texte, forme…) relevés par un enregistreur de tracés (le trait `Canvas`) au dixième de seconde. Préréglages (Calque › Nouvelles particules), réglages dans Propriétés, effets du calque applicables (Glow, Deep Glow). Acceptation : pétales qui éclatent sur chaque grosse caisse du refrain de NIGHT DANCER, derrière Marin détourée au Roto Brush (96 images 1080p en 5,4 s). Golden `particles`. Non exporté en Lottie (signalé).
