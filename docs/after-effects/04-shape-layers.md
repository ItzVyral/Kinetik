# Shape layers — le vectoriel

Les calques de forme d'AE sont un mini-moteur vectoriel procédural. Kinetik doit les reproduire, car ils fournissent tous les éléments graphiques de la typo cinétique (barres, zigzags, parenthèses, losanges, étoiles…).

---

## 1. Structure

```
Shape Layer
└── Contents
    ├── Group 1                     ← a son propre Transform (anchor, position, scale, skew, rotation, opacité)
    │   ├── Path / Rectangle / Ellipse / Polystar   (générateurs de chemins)
    │   ├── Trim Paths / Repeater / ...              (modificateurs, appliqués aux chemins AU-DESSUS)
    │   ├── Stroke / Fill / Gradient Fill / Gradient Stroke   (peintures)
    │   └── Transform: Group 1
    └── Group 2 ...
```
**Règle d'évaluation AE :** de haut en bas, chaque modificateur agit sur tous les chemins listés au-dessus de lui dans le même groupe. Chaque peinture dessine tous les chemins au-dessus d'elle. L'ordre de la liste détermine l'ordre de dessin (le haut est au-dessus).

---

## 2. Générateurs de chemins

| Élément | Paramètres animables |
|---|---|
| **Path** | Chemin Bézier libre (sommets + tangentes in/out), fermé/ouvert ; morphing entre deux chemins (même nombre de sommets, sinon rééchantillonnage) |
| **Rectangle** | Size, Position, **Roundness** |
| **Ellipse** | Size, Position |
| **Polystar** | Type (étoile/polygone), Points, Rotation, Inner/Outer Radius, Inner/Outer Roundness |

## 3. Peintures

| Élément | Paramètres |
|---|---|
| **Fill** | Couleur, opacité, règle (non-zero / even-odd), blending |
| **Stroke** | Couleur, opacité, **largeur**, **Line Cap** (butt/round/square), **Line Join** (miter/round/bevel), miter limit, **Dashes** (dash/gap/offset animables), **Taper** (start/end length, ease) et **Wave** (amplitude, longueur d'onde, phase) |
| **Gradient Fill/Stroke** | Linéaire/radial, start/end point, highlight length/angle, stops de couleur ET d'opacité |

## 4. Modificateurs

| Modificateur | Rôle | Priorité Kinetik |
|---|---|---|
| **Trim Paths** | Start / End / **Offset** (%/degrés), mode *Simultaneously / Individually*. **L'effet « le tracé se dessine »** : gribouillis, zigzag, parenthèses, flèches, écriture manuscrite | ★★★ indispensable |
| **Repeater** | Copies + Offset + transform par copie (position, échelle, rotation, opacité début/fin) | ★★★ |
| **Offset Paths** | Grossit/rétrécit le chemin, joints | ★★ |
| **Round Corners** | Arrondit les sommets | ★★ |
| **Wiggle Paths** | Bruit sur le chemin (taille, détail, wiggles/s, correlation) | ★★ |
| **Zig Zag** | Dents en zigzag (taille, ridges, smooth/corner) | ★★ |
| **Pucker & Bloat** | Creuse/gonfle | ★ |
| **Twist** | Torsion autour du centre | ★ |
| **Merge Paths** | Booléens : add, subtract, intersect, exclude | ★★ |

### Trim Paths — maths
Pour un chemin de longueur L (calcul de la longueur d'arc par subdivision adaptative des Bézier, table de correspondance u ↔ longueur) :
```
a = (start + offset/360) mod 1 ; b = (end + offset/360) mod 1
→ ne garder que la portion [a·L, b·L] (en deux morceaux si on dépasse la fin)
```
Implémentation simple (celle de la vidéo de référence) : `stroke-dasharray = L L` et `stroke-dashoffset = L·(1 − progression)`.

## 5. Formes utiles fournies en bibliothèque (cf. vidéo de référence)
Ticket à encoches avec code-barres, grille, astérisque à 6 branches, étoile-éclat 16/18 branches, œil (ellipse + pupille animée), fleur, rangée de pastilles, flèche ↗, mini-égaliseur, coin courbe orange, losange avec double contour, parenthèses épaisses, zigzag épais à bouts ronds, gribouillis manuscrit.

## 6. Import / export vectoriel
- Import **SVG** (chemins, groupes, dégradés, styles) → shape layers éditables.
- Import des calques **Illustrator/AI/PDF** : priorité basse (via conversion PDF → SVG avec `pdftocairo`).
- Export **Lottie** (`.json`, bodymovin) : priorité moyenne, très demandé pour le web.
