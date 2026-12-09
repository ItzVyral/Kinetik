# 3D, caméra et profondeur

La scène des cartes de la vidéo de référence (sol, ciel, cartes qui tombent, bâtons orange qui volent, caméra qui plonge) est du **2,5D façon AE** : des plans plats placés dans l'espace 3D. Kinetik doit le reproduire. Les vrais modèles 3D ne sont pas nécessaires.

---

## 1. Calques 3D
- Switch 3D → le calque gagne Position Z, Scale Z, **Orientation** (X/Y/Z) et X/Y/Z Rotation.
- Repère AE : **X à droite, Y vers le bas, Z vers l'avant de l'écran (vers le fond = +Z)**. À garder pour la compatibilité des valeurs.
- Le calque reste un plan (texte, forme, image) placé dans l'espace.
- Tri par profondeur (painter's algorithm par centre du calque) + gestion des intersections : AE découpe les plans qui se coupent ; Kinetik peut s'en passer en v1 (tri simple) puis utiliser un depth buffer GPU en v2.

## 2. Caméra
| Propriété | Notes |
|---|---|
| Type | One-node (libre) / Two-node (avec **Point of Interest**) |
| Position, Orientation, Rotation | Animables |
| **Zoom** | Distance focale en px. Champ de vision : `fov = 2·atan(height / (2·zoom))` |
| Preset | 15 mm … 200 mm (50 mm ≈ zoom = largeur de comp × 1.39) |
| Depth of Field | Focus Distance, Aperture, Blur Level, forme du diaphragme |

Matrice de projection : perspective avec `f = zoom`, centre = milieu de la comp. Un point à la profondeur `z'` (relative à la caméra) est mis à l'échelle par `zoom / z'`.

## 3. Rigs indispensables (presets Kinetik)
- **Dolly** (avance/recul), **truck** (latéral), **pedestal** (vertical), **orbit** (autour d'un null), **whip pan** (rotation rapide + flou).
- Caméra parentée à un **null** (le pro anime le null, pas la caméra).
- **Camera shake** procédural (bruit de Perlin, amplitude/fréquence, synchronisable aux temps forts).

## 4. Sol, ombres et ambiance « fake 3D »
- Plan de sol rotationX = 90°, dégradé radial clair au centre, grille légère.
- **Ombres de contact** : ellipse floue noire à 28 % projetée sous chaque carte (pas de vrai éclairage).
- Ciel : plan lointain (z = −6000) en dégradé gris, avec des formes floues.
- Brouillard de profondeur : opacité/couleur interpolée selon z (option).

## 5. Lumières (priorité basse)
Point, spot, ambient, parallel ; ombres portées. Pas nécessaire pour l'esthétique flat/vectorielle ciblée.
