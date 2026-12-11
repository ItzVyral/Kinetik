# Motion blur, qualité de rendu et export

## 1. Motion blur — comme AE
AE échantillonne la scène plusieurs fois **dans la fenêtre d'obturation** de chaque image et fait la moyenne.

```
shutter_angle = 180°   → fenêtre = (angle/360) / fps
shutter_phase = −90°   → la fenêtre commence à phase/360 /fps avant l'instant de l'image
image(t) = moyenne_k  rendu( t + phase/360/fps + (k+0.5)/N · angle/360/fps ) ,  k = 0..N−1
```
- **Samples per frame** N : 16 en 3D, adaptatif jusqu'à 128 en 2D (AE adapte selon la vitesse).
- Kinetik : N adaptatif selon la vitesse maximale en px/image des calques animés (1 si immobile, jusqu'à 32).
- **Optimisation** : n'échantillonner que les calques qui bougent ; composer le reste une seule fois.
- Accumulation en **float linéaire** (pas en sRGB 8 bits), puis conversion.

La vidéo de référence utilise 4 sous-échantillons par image, fenêtre ≈ 270°, plus un **flou directionnel procédural** proportionnel à la vitesse caméra (plafonné à 10 px), pour les fouettés.

## 2. Qualité d'image
- Rendu vectoriel **anti-aliasé analytique** (couverture exacte, pas de MSAA ×4 qui « bave »).
- Espace de travail en **linéaire 16 bits/float**, sortie en sRGB ; option « blending in linear ».
- **Grain** final (bruit fractal à 5 %, multiply, animé à 15 img/s) pour éviter le banding des dégradés.
- Dithering à la conversion 8 bits.

## 3. Aperçu (preview)
AE : RAM preview, résolution Full/Half/Third/Quarter, *Fast Draft*.
Kinetik : **aperçu temps réel GPU à 60 img/s** pour une comp 1080p typique, audio synchronisé, résolution dynamique pendant le scrubbing, cache des images rendues (barre verte comme AE).

## 4. Export (via ffmpeg)
| Format | Usage |
|---|---|
| H.264 MP4 (CRF 14–18, `-tune animation`, yuv420p, AAC 320k) | Réseaux sociaux |
| H.265 / AV1 | Petits fichiers |
| ProRes 4444 / 422 HQ (.mov) | Montage pro, alpha |
| WebM VP9 + alpha | Web, OBS, overlays |
| Séquence PNG 16 bits / EXR | Compositing |
| GIF (palettegen) / APNG | Partage rapide |
| Lottie JSON | Web, apps |

Formats verticaux prédéfinis : 1080×1920 (TikTok/Reels/Shorts), 1080×1080, 1920×1080, 3840×2160.

Export de l'audio coupé à la plage de la comp, avec fondu configurable. Point vigilant : l'encodeur AAC ajoute un délai (*priming*, 1024 échantillons). Il faut le compenser pour une synchro parfaite.

## 5. Fusion d'images (Frame Blending)
Quand un métrage est ralenti (étirement > 100 %, remappage temporel), plusieurs images de
comp tombent sur la même image source : le mouvement saccade. AE propose, par calque
(commutateur Frame Blending), deux modes :
- **Mélange (Frame Mix)** : fondu des deux images source qui encadrent l'instant demandé,
  pondéré par la position entre elles (`(1 − α)·A + α·B`).
- **Mouvement des pixels (Pixel Motion)** : flux optique entre les deux images, chaque pixel
  est déplacé à la fraction `α` de son trajet ; images nettement meilleures, calcul plus lent.

Règles reprises d'AE :
- La fusion ne s'applique qu'aux calques dont la vitesse diffère de la vitesse normale ; à
  100 %, l'image source exacte est affichée (pas d'interpolation sur un clip non ralenti).
- Elle s'applique aux métrages (pas aux précomps, dont le contenu est rendu à l'instant exact).

Ajouts de Kinetik pour l'anime (animé « en 2 » ou « en 3 », un dessin tenu 2 ou 3 images) :
l'interpolation se fait entre **dessins distincts** et non entre images voisines, sinon la
moitié des images intermédiaires serait une copie de la précédente. Deux images sont le même
dessin si leur écart absolu moyen (niveaux de gris réduits) est sous 1/255. `α` est la
position de l'instant dans la plage du dessin tenu.

Pixel Motion de Kinetik (`kinetik-render/src/interp.rs`) : flux par appariement de blocs
hiérarchique (pyramide jusqu'à 32 px, recherche ±8 px au sommet puis ±3 px par niveau,
raffinement sous-pixel parabolique, filtre médian), dans les deux sens. Les deux flux sont
projetés vers l'instant `α` (Baker et al., *A Database and Evaluation Methodology for Optical
Flow*, §3.2 : le pixel le mieux apparié gagne, trous comblés par les voisins), puis chaque
pixel de sortie lit les deux images le long de ce trajet ; une image n'est retenue que si son
pixel suit le même trajet (sinon il est masqué ou découvert). Fondus en lumière linéaire.
Fonction pure des deux images (déterministe).

Limite connue : un dessin **redessiné** d'une image à l'autre (mèche qui change de forme, et
pas seulement de place) n'a pas de flux cohérent ; ses bords se déchirent un peu à mi-chemin.
Les panoramiques, déplacements et rotations de dessins restent nets. Un modèle appris (type
RIFE, téléchargement à part) ferait mieux sur ce cas.

## 6. Deep Glow
Le Glow d'AE ajoute **une** version floutée des zones claires : le halo s'arrête net. Une
lueur réelle (diffusion dans l'objectif et l'œil) décroît lentement, avec un cœur intense et
une longue traîne. Le plugin Deep Glow (Plugin Everything), devenu la norme des edits, la
reproduit en additionnant des flous de rayons croissants. Kinetik fait de même :

- zones plus claires que `threshold` (%, transition douce de 5 %) ;
- six flous gaussiens de rayons `radius`/32, /16, /8, /4, /2, `radius` (σ = rayon / 2) ;
- le flou k (0 = le plus serré) est ajouté (mode Add) avec le poids `½ × 2^exposure × √2^k` :
  le cœur cumule tous les flous (il sature, comme une source surexposée), la traîne seulement
  les plus larges. Le plugin additionne en lumière linéaire, où une lumière faible reste
  visible ; Kinetik additionne des valeurs sRGB, d'où le poids croissant des grands rayons ;
- teinte : la lumière va du noir à `color` (Tint), mélangée à `tint` %.

## 7. Aberration chromatique
Décalage des canaux, comme un objectif qui ne focalise pas toutes les longueurs d'onde au même
endroit : rouge en `x + d`, bleu en `x − d`, vert inchangé (alpha : maximum des trois).
- Directionnel : `d = amount · (cos angle, sin angle)` (0° = horizontal).
- Radial : `d = amount · (x − centre) / demi-diagonale`, nul au centre, `amount` aux coins.
