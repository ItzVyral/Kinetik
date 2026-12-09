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
