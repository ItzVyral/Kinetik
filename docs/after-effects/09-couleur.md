# Correction colorimétrique

Effets de la catégorie *Color Correction* d'AE repris par Kinetik (phase 16). Ils agissent
sur le calque rendu hors écran, ou sur tout ce qui est dessous pour un calque d'effets. Comme
dans un projet AE 8/16 bits sans espace de travail linéaire, les valeurs sont **encodées sRGB**
(0–1), sauf l'exposition qui travaille en lumière linéaire. L'alpha n'est jamais modifié
(couleurs non prémultipliées).

## 1. Effets canal par canal : une table
Courbes, niveaux, exposition et luminosité/contraste transforment chaque canal
indépendamment : le moteur les compile en une table de 65 points (courbe maître et courbes
rouge, vert, bleu), interpolée linéairement sur le GPU. Plusieurs de ces effets à la suite
restent des passes distinctes, dans l'ordre de la pile.

## 2. Niveaux (Levels)
Valeurs en niveaux 0–255 comme l'interface 8 bits d'AE ; `gamma` > 1 éclaircit les
tons moyens.

```
v   = clamp((x − input_black) / (input_white − input_black), 0, 1)
out = output_black + v^(1 / gamma) × (output_white − output_black)
```
(x et les niveaux ramenés à 0–1.) Références : niveaux (0, 255, 1, 0, 255) = identité ;
(50, 200, 1, 0, 255) envoie 125/255 sur 0,5 ; gamma 2 envoie 0,25 sur 0,5.

## 3. Courbes (Curves)
Points (entrée, sortie) dans 0–1 pour la courbe RVB et pour chaque canal ; sans point, la
courbe est l'identité. Interpolation **cubique monotone** (Fritsch–Carlson) : la courbe passe
par les points sans dépasser (Photoshop et AE utilisent une spline qui peut dépasser, ici la
sortie reste ordonnée). Avant le premier point et après le dernier, la sortie est constante.
Ordre : courbe du canal, puis courbe RVB.

## 4. Exposition (Exposure)
`exposure` en diaphragmes (stops), `offset` ajouté, `gamma` (correction gamma, 1 = neutre),
en lumière linéaire :

```
L   = srgb_vers_lineaire(x)
L'  = max(L × 2^exposure + offset, 0) ^ (1 / gamma)
out = lineaire_vers_srgb(min(L', 1))
```
Référence : +1 stop double la lumière (0,5 linéaire → 1,0, soit 188/255 → 255/255).

## 5. Luminosité et contraste (Brightness & Contrast)
Version non « Legacy » d'AE : noirs et blancs conservés. AE ne publie pas sa courbe ; Kinetik
utilise :

- **Luminosité** `b` ∈ [−150, 150] : `out = x^(2^(−b / 150))` (b = 150 : racine carrée).
- **Contraste** `c` ∈ [−50, 100] : courbe en S symétrique autour de 0,5, d'exposant
  `k = 2^(c / 50)` : `out = ½ (2x)^k` sous 0,5, `1 − ½ (2(1 − x))^k` au-dessus
  (c = 100 : k = 4 ; c = −50 : k = 0,5, contraste adouci).

Luminosité puis contraste. Référence : 0,5 est invariant au contraste ; 0 et 1 sont invariants.

## 6. Teinte et saturation (Hue/Saturation)
Canal maître seulement. Conversion TSL (HSL) :

- **Teinte** : rotation de `hue` degrés (−180 à 180).
- **Saturation** `s` ∈ [−100, 100] : `S' = S × (1 + s/100)` borné à 1 (−100 : niveaux de gris).
- **Luminosité** `l` ∈ [−100, 100], appliquée ensuite en RVB comme Photoshop :
  `c + (1 − c)·l/100` si `l` > 0, `c × (1 + l/100)` sinon (100 : blanc, −100 : noir).

Référence : teinte +120° envoie le rouge pur sur le vert pur.
