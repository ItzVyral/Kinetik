# After Effects — concepts fondamentaux (modèle à reproduire)

Ce document décrit le **modèle mental d'After Effects (AE)** que Kinetik doit reproduire quasiment 1:1. Chaque concept est suivi de sa traduction dans Kinetik.

---

## 1. Projet → Compositions → Calques

| AE | Rôle | Kinetik |
|---|---|---|
| **Projet** (`.aep`) | Conteneur : compositions, médias importés (footage), dossiers | `Project` (fichier `.kinetik`, JSON/RON versionné) |
| **Composition** (comp) | Une timeline avec taille (px), fps, durée, couleur de fond | `Composition { width, height, fps, duration, bg }` |
| **Calque** (layer) | Élément temporel dans une comp (texte, forme, média, null, caméra, lumière, ajustement, précomposition) | `Layer` (enum `LayerKind`) |
| **Précomposition** (precomp) | Une comp utilisée comme calque dans une autre comp | `LayerKind::Comp(CompId)` — rendu récursif avec remappage temporel |
| **Footage** | Fichier importé (image, vidéo, audio, SVG) | `Asset` |

### Propriétés communes d'un calque
- **In point / Out point** : début/fin de visibilité dans la comp.
- **Start time** : décalage du temps local du calque (le temps 0 du calque).
- **Stretch** (étirement temporel) : vitesse de lecture du calque.
- **Parent** : un calque peut être enfant d'un autre → hérite de sa transformation (pas de l'opacité).
- **Switches** : visible, solo, verrou, shy, motion blur, 3D, collapse transformations, qualité.
- **Blending mode** : normal, multiply, screen, overlay, add, difference…
- **Track matte** : le calque utilise le calque au-dessus comme masque (alpha, alpha inversé, luma, luma inversé).

### Ordre d'empilement
Le calque **en haut** de la liste est dessiné **par-dessus**. Les calques 3D sont triés par profondeur entre eux (dans un même bloc 3D), les 2D restent dans l'ordre de liste.

---

## 2. Transform (le groupe de propriétés de base)

Tout calque visuel possède :

| Propriété | Type | Notes |
|---|---|---|
| Anchor Point | `Vec2` / `Vec3` | Point de pivot, en coordonnées **du calque** |
| Position | `Vec2` / `Vec3` | En coordonnées **de la comp** (ou du parent). Peut être « séparée » en X/Y/Z indépendants |
| Scale | `Vec2` / `Vec3` en % | 100 % = taille réelle |
| Rotation | `f32` degrés (2D) ; X/Y/Z Rotation + Orientation (3D) | Rotation > 360 = tours (AE affiche `1x+30°`) |
| Opacity | `f32` 0–100 % | Non héritée par les enfants |

**Ordre de la matrice (à respecter pour un rendu identique à AE) :**
```
M = Translate(position) · Rotate(orientation) · RotateX · RotateY · RotateZ · Scale(scale) · Translate(-anchor)
```
puis `M_monde = M_parent · M`.

---

## 3. Temps et images clés (keyframes)

- Le temps est continu (secondes, `f64`), l'affichage est en **frames** ou **timecode**.
- Chaque propriété est soit **statique**, soit **animée** (liste de keyframes triées).
- Une keyframe = `{ time, value, in_interp, out_interp, in_ease, out_ease, spatial_in, spatial_out, roving }`.

### Interpolations temporelles
| Type | Comportement |
|---|---|
| **Linear** | Vitesse constante |
| **Bezier / Continuous / Auto Bezier** | Courbe cubique contrôlée par *influence* (%) et *vitesse* des poignées |
| **Hold** | Valeur gelée jusqu'à la keyframe suivante (marches d'escalier, effets « stop-motion ») |

### Easy Ease (F9) — l'outil le plus important
AE : Easy Ease = vitesse 0 aux keyframes, **influence 33,33 %**. Les motion designers montent l'influence à **70–90 %** pour obtenir le look « smooth » : départ sec puis très longue décélération.

Voir `03-graph-editor-easing.md` pour les maths exactes.

### Interpolation spatiale (trajectoires)
La position suit une **courbe de Bézier dans l'espace** (poignées visibles dans le viewer). Indépendant de l'interpolation temporelle : on peut avoir une trajectoire courbe avec une vitesse linéaire.

### Roving keyframes
Keyframes « itinérantes » dont le temps est recalculé pour lisser la vitesse sur toute la trajectoire.

---

## 4. Les types de calques à reproduire

1. **Text layer** — texte, Source Text animable, **Text Animators** (voir `02-texte-et-animators.md`).
2. **Shape layer** — formes vectorielles : groupes, chemins, rectangle, ellipse, polystar, fill, stroke, gradient, **Trim Paths**, Repeater, Offset Paths, Wiggle Paths, Zig Zag, Twist, Round Corners, Merge Paths (voir `04-shape-layers.md`).
3. **Solid** — rectangle de couleur.
4. **Null object** — invisible, sert de parent/contrôleur.
5. **Camera** — caméra 3D (voir `05-3d-camera.md`).
6. **Light** — lumière (option, priorité basse pour un outil « flat/vectoriel »).
7. **Adjustment layer** — applique ses effets à tout ce qui est en dessous.
8. **Footage** — image, vidéo, audio, SVG.
9. **Precomp** — comp imbriquée.

---

## 5. Masques

Chaque calque peut avoir N masques (chemins Bézier) avec : mode (add, subtract, intersect, lighten, darken, difference, none), **feather** (adoucissement), **opacity**, **expansion**, inversé. Le chemin du masque est animable (morphing de forme).

---

## 6. Effets (pile d'effets par calque)

Les indispensables pour la typo cinétique :
- **Gaussian Blur**, **Directional Blur**, **Fast Box Blur**
- **Glow**
- **Drop Shadow**
- **Fill**, **Tint**, **Tritone**, **Gradient Ramp**, **4-Color Gradient**
- **Turbulent Displace**, **Wave Warp**
- **Fractal Noise** (grain, textures)
- **Echo** (traînées)
- **Venetian Blinds / Linear Wipe / Radial Wipe / Block Dissolve** (transitions)
- **CC Radial Fast Blur**, **Lens distortion** (optionnel)
- **Posterize Time** (effet saccadé)

Ordre : la pile s'applique de haut en bas, après les masques, avant le transform (sauf effets « post-transform »).

---

## 7. Motion blur

Switch par calque + interrupteur global de comp. Paramètres de comp : **Shutter Angle** (180° par défaut), **Shutter Phase** (−90°), **Samples per frame** (16 en 3D) et **Adaptive sample limit** (128). Voir `06-motion-blur-rendu.md`.

---

## 8. Expressions

Langage JS appliqué à une propriété : `wiggle(freq, amp)`, `loopOut("cycle")`, `time`, `valueAtTime(t)`, `linear(t, tMin, tMax, v1, v2)`, `ease()`, `thisComp.layer("x").transform.position`, `index`, `seedRandom`, `random()`. Voir `07-expressions.md`.

---

## 9. Audio

- Forme d'onde dans la timeline (touche `LL`).
- **Marqueurs** de comp et de calque (`*` sur le pavé numérique) posés en écoutant → base du calage rythmique.
- *Convert Audio to Keyframes* : amplitude → keyframes (pilotage d'animations par le son).

Kinetik doit **dépasser AE** sur ce point : détection automatique du BPM et de la grille de temps, magnétisme des keyframes sur les temps (voir `../engine/audio-sync.md`).

---

## 10. Rendu

File d'attente de rendu (Render Queue) / Adobe Media Encoder : un rendu = comp + réglages (résolution, qualité, motion blur on/off, plage de temps) + module de sortie (codec, alpha, audio). Kinetik : export via **ffmpeg** (H.264, H.265, ProRes 4444, PNG séquence, WebM VP9 alpha, GIF).
