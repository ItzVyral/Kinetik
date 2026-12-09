# Texte et Text Animators — le cœur de Kinetik

Les **Text Animators** d'AE sont LA fonctionnalité qui rend la typo cinétique possible. Kinetik doit les reproduire fidèlement, puis aller plus loin avec des presets.

---

## 1. Calque texte

Propriétés :
- **Source Text** : chaîne + style (police, graisse, taille, interlettrage/tracking, interligne/leading, couleur de fond, contour, alignement, majuscules, sens vertical). Animable uniquement en **Hold** (changement de texte instantané).
- **Point text** vs **Paragraph text** (boîte avec retour à la ligne).
- **Path Options** : le texte suit un chemin (masque) — First/Last Margin animables.
- **More Options** : Anchor Point Grouping (Character / Word / Line / All), Grouping Alignment, Fill & Stroke order, Inter-Character Blending.

### Exigences typographiques Kinetik
- Mise en forme complète avec **HarfBuzz** (ligatures, crénage, scripts complexes).
- **CJK obligatoire** (japonais, chinois, coréen) : texte vertical (`writing-mode: vertical-rl`), ponctuation japonaise 「」、。
- Polices variables (axes `wght`, `wdth`, `slnt`… **animables**).
- Contour et fond par caractère, contour seul (« outline text »).
- Remplissage **dégradé par caractère** (cf. ずっと dans la vidéo de référence).

---

## 2. Anatomie d'un Text Animator

```
Text
└── Animator 1
    ├── Range Selector 1        ← QUELS caractères sont affectés, et à quel point
    ├── Wiggly Selector (opt.)
    ├── Expression Selector (opt.)
    └── Properties              ← CE qu'on change (valeurs « cibles »)
        ├── Position, Anchor Point, Scale, Skew, Skew Axis
        ├── Rotation (X/Y/Z en 3D par caractère), Opacity
        ├── Fill Color (RGB / Hue / Saturation / Brightness / Opacity)
        ├── Stroke Color / Stroke Width
        ├── Tracking (interlettrage), Line Anchor, Line Spacing
        ├── Character Offset (décale le code de la lettre : A→B→C…, effet « décodage »)
        ├── Character Value / Character Range
        └── Blur (flou par caractère)
```

**Principe :** chaque propriété de l'animator est un **décalage** appliqué à chaque caractère, multiplié par l'**influence** (0–100 %) que lui donne le sélecteur.

```
valeur_finale(char) = valeur_de_base(char) + propriété_animator × influence(char)
```
(Pour Scale et Opacity : interpolation entre la valeur de base et la valeur de l'animator selon l'influence.)

---

## 3. Range Selector (sélecteur de plage) — maths exactes

Paramètres :
- **Start**, **End** (0–100 %, ou en index si *Units = Index*)
- **Offset** (décale la plage — c'est souvent LA propriété qu'on anime)
- **Units** : Percentage / Index
- **Based On** : Characters / Characters Excluding Spaces / Words / Lines
- **Mode** : Add, Subtract, Intersect, Min, Max, Difference (combinaison avec les autres sélecteurs)
- **Amount** (−100 à 100 %)
- **Shape** : Square, Ramp Up, Ramp Down, Triangle, Round, Smooth
- **Smoothness** (pour Square)
- **Ease High / Ease Low** (−100 à 100 %)
- **Randomize Order** + **Random Seed**

### Calcul de l'influence (Square, cas le plus courant)
Pour N unités (caractères), l'unité i couvre l'intervalle `[i/N, (i+1)/N]` en pourcentage.
```
s = (Start + Offset) / 100 ; e = (End + Offset) / 100     (s ≤ e après tri)
couverture(i) = longueur( [i/N,(i+1)/N] ∩ [s,e] ) × N      → 0..1
influence(i)  = Amount × couverture(i)
```

### Shape (forme de la rampe)
Avec `u` = position normalisée du centre de l'unité dans la plage `[s, e]` :
| Shape | influence(u) |
|---|---|
| Square | 1 dans la plage (bords adoucis par Smoothness) |
| Ramp Up | `u` |
| Ramp Down | `1 − u` |
| Triangle | `1 − |2u − 1|` |
| Round | `sqrt(1 − (2u − 1)²)` |
| Smooth | `smoothstep` : `3u² − 2u³` |

**Ease High / Ease Low** déforment la courbe près de 1 et près de 0 (adoucissement de la rampe).

### Le « reveal » classique lettre par lettre
- Animator : Opacity 0 %, Position Y +50 px, Blur 10.
- Range Selector : Offset animé de 0 % → 100 %, Shape Ramp Up, Ease Low 100 %.
- Résultat : les lettres apparaissent une à une avec un décalage (stagger).

**Kinetik — preset « Rise » (vidéo de référence) :** chaque lettre monte de 0,55 × taille de police, flou 10 px → 0, inclinaison −8° → 0, easing `outExpo`, stagger 1/8 de temps musical, durée 0,9 temps.

---

## 4. Wiggly Selector

Influence aléatoire variant dans le temps : *Max/Min Amount*, *Wiggles/Second*, *Correlation* (0 % = chaque lettre indépendante, 100 % = toutes ensemble), *Temporal/Spatial Phase*, *Lock Dimensions*. Base de l'effet **glitch** et des tremblements.

## 5. Expression Selector

`amount` calculé par expression avec `textIndex`, `textTotal`, `selectorValue`. Ex. : `ease(time, textIndex*0.05, textIndex*0.05+0.4, 100, 0)`. Kinetik : remplacer par des **fonctions de stagger** visuelles (voir ci-dessous) plus une option script.

---

## 6. Presets indispensables (à livrer avec Kinetik)

Tous paramétrables en **temps musicaux** (beats) quand un BPM est défini :

| Preset | Description | Paramètres clés |
|---|---|---|
| **Rise** | Lettres montent + défloutage | distance, blur, skew, stagger, easing |
| **Pop** | Échelle 0 → 1 avec dépassement (`outBack`), légère rotation | overshoot, rotation |
| **Slide** | Entrée latérale + flou directionnel | direction, distance |
| **Glitch** | Glyphes aléatoires puis lettre finale, décalages, flash de couleur | jeu de glyphes, fréquence, couleurs |
| **Typewriter** | Apparition instantanée une à une (+ curseur) | vitesse, curseur |
| **Decode** | Character Offset aléatoire qui converge | jeu de caractères |
| **Color flicker** | Orange → bleu → contour (cf. 今夜) | couleurs, durées |
| **Fill wipe** | Contour puis remplissage dégradé qui balaie (cf. ずっと) | direction, dégradé |
| **Block reveal** | Un bloc noir balaie et révèle le mot (cf. 揺れて) | couleur, direction |
| **Wave** | Ondulation sinusoïdale continue | amplitude, fréquence, phase |
| **Kinetic scale hit** | Mot qui « tape » sur le temps fort (scale 1.15 → 1) | intensité |
| **Split & shatter** | Lettres qui partent en éclats 3D | force, rotation |

Stagger : ordre **gauche→droite, droite→gauche, centre→bords, bords→centre, aléatoire (seed)**, et courbe de répartition (linéaire, ease-in, ease-out).

---

## 7. Texte → formes

AE : *Create Shapes from Text* transforme chaque glyphe en chemin éditable. Kinetik doit le permettre (glyphes en chemins Bézier via `ttf-parser`/`skrifa`), pour appliquer Trim Paths sur le contour d'une lettre (effet « écriture à la main »).
