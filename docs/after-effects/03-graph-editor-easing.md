# Graph Editor et easing — ce qui rend une animation « smooth »

La différence entre une animation amateur et une animation pro tient presque entièrement aux **courbes de vitesse**. Ce document donne les maths exactes.

---

## 1. Deux vues du Graph Editor AE

- **Value Graph** : valeur de la propriété en fonction du temps.
- **Speed Graph** : vitesse (dérivée) en fonction du temps. C'est la vue des pros.

Kinetik doit proposer les deux, avec : poignées Bézier déplaçables, sélection multiple de keyframes, zoom/pan, « fit to view », séparation X/Y des dimensions, affichage de la courbe de référence des autres propriétés en grisé.

---

## 2. Modèle Bézier temporel d'AE

Entre deux keyframes K0 (t0, v0) et K1 (t1, v1), AE décrit chaque poignée par :
- **Influence** `inf` (0,1–100 %) : longueur de la poignée en proportion de la durée du segment.
- **Speed** `spd` (unités/s) : pente de la poignée.

Conversion en courbe de Bézier cubique 2D (temps, valeur) :
```
dt = t1 - t0
P0 = (t0, v0)
P1 = (t0 + dt * inf_out0,  v0 + spd_out0 * dt * inf_out0)
P2 = (t1 - dt * inf_in1,   v1 - spd_in1  * dt * inf_in1)
P3 = (t1, v1)
```
Pour évaluer la valeur à l'instant t : résoudre `x(u) = t` (Newton-Raphson, 8 itérations, puis repli par dichotomie), puis `v = y(u)`.

Pour les propriétés multidimensionnelles (position), AE applique la courbe de vitesse au **chemin spatial** paramétré par la longueur d'arc : l'easing contrôle la *distance parcourue le long de la trajectoire*.

### Équivalences utiles (style CSS `cubic-bezier(x1,y1,x2,y2)`)
| Nom | Bézier normalisée |
|---|---|
| Linear | (0, 0, 1, 1) |
| Easy Ease AE (33 %) | (0.333, 0, 0.667, 1) |
| Easy Ease « pro » (80 %) | (0.8, 0, 0.2, 1) |
| Ease out fort (« snap ») | (0.16, 1, 0.3, 1) |
| Ease in fort | (0.7, 0, 0.84, 0) |

---

## 3. Bibliothèque d'easings analytiques (utilisée dans la vidéo de référence)

À livrer dans Kinetik en presets nommés (`u` ∈ [0,1]) :

```text
linear      u
inCubic     u³
outCubic    1 − (1−u)³
inOutCubic  u<.5 ? 4u³ : 1 − (−2u+2)³/2
outQuart    1 − (1−u)⁴
inOutQuart  u<.5 ? 8u⁴ : 1 − (−2u+2)⁴/2
outQuint    1 − (1−u)⁵
inOutQuint  u<.5 ? 16u⁵ : 1 − (−2u+2)⁵/2
inExpo      u=0 ? 0 : 2^(10u−10)
outExpo     u=1 ? 1 : 1 − 2^(−10u)                ← LE plus utilisé en typo cinétique
inOutExpo   symétrique de outExpo
outBack     1 + c3(u−1)³ + c1(u−1)²   (c1 = 1.70158, c3 = c1+1)   ← « pop » avec dépassement
outBackStrong  idem avec c1 = 2.4
outElastic  2^(−9u)·sin((8u − .75)·2π/3) + 1
snap        outQuart(u^1.35)        ← mouvement de caméra « à-coup » : départ franc, longue décélération
```

### Ressorts physiques (en plus d'AE)
`spring(stiffness, damping, mass, v0)` résolu analytiquement (oscillateur amorti) : plus naturel qu'`outElastic` pour les rebonds. Durée effective calculée automatiquement (seuil 0,1 %).

---

## 4. Règles d'or du « smooth » (à intégrer comme valeurs par défaut)

1. **Entrées en `outExpo` / `outQuint`** : départ très rapide, arrivée très douce. Jamais de linéaire pour une entrée.
2. **Mouvements de caméra : alterner à-coup et dérive.** Un « snap » court (½ temps) suivi d'une dérive lente et linéaire (un temps et plus). L'œil a le temps de lire, et le rythme reste nerveux.
3. **Départs SUR le temps musical.** Avec `outExpo`, l'essentiel du mouvement se fait dans les premières images : c'est donc le *début* de la keyframe qui doit tomber sur le temps.
4. **Chevauchement (overlap)** : les éléments d'un même groupe démarrent décalés de 1/8 à 1/4 de temps.
5. **Flou de mouvement** systématique sur les déplacements rapides (voir `06`).
6. **Dépassement (overshoot) léger** pour les apparitions par échelle (`outBack`) ; jamais sur le texte long.
7. **Micro-mouvements continus** : rotation ±4° en sinus lent sur les décorations, dérive lente du fond, pour que l'image ne soit jamais figée.
8. **Pulsation sur les temps** : échelle de caméra ×1,009 sur chaque temps et ×1,018 sur le temps fort, avec décroissance exponentielle `exp(−7·phase)`.

---

## 5. Outils d'édition à fournir

- **Easy Ease** (F9), Ease In (Shift+F9), Ease Out (Ctrl+Shift+F9).
- Champ « Influence / Speed » numérique (comme *Keyframe Velocity* d'AE).
- Bibliothèque de courbes en un clic (façon plugin **Flow** / **Motion Tools Pro**) avec copier-coller de courbe.
- Inversion temporelle des keyframes, étirement de groupe (Alt+glisser).
- **Magnétisme** sur : frames, marqueurs, temps musicaux, keyframes des autres calques.
