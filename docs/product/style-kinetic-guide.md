# Guide de style — ce qui rend une typo cinétique « vraiment stylée »

Kinetik ne doit pas être un After Effects vide. Il doit livrer des **templates et presets** qui produisent d'emblée ce niveau de rendu. Ce guide décrit le langage visuel de la vidéo de référence (style éditorial japonais orange/noir/bleu), à décliner en templates.

## 1. Palette et typographies (template « Editorial Night »)
| Rôle | Valeur |
|---|---|
| Fond | `#EFEEF1` (blanc cassé froid) |
| Encre | `#111113` |
| Accent principal | `#FF7300` (orange) ; dégradés `#FF8A00 → #FFB347 → #C24B00`, or `#F7B441 → #FFD58A → #FF9B30` |
| Accents secondaires | bleu `#1236FF`, jaune `#FFD20A`, rouge `#E23B2E` (soulignés ondulés) |
| Gris | lignes `#C9C8CE`, légendes `#55555C` |
| Display gras | Dela Gothic One (JP), Archivo Black (latin) |
| Serif élégant | Shippori Mincho (JP), Bodoni Moda (latin, chiffres « #01. ») |
| Sans / contour | Zen Kaku Gothic New 900 en contour 2,5–3 px |
| Micro-légendes | Inter 11–13 px, gris |

Règle : **3 familles maximum par écran**, contrastes extrêmes de taille (230 px contre 11 px).

## 2. Grammaire de composition
- **Collage éditorial** : carrés jaune/noir/bleu superposés et décalés, ticket à encoches, grille, code-barres, mini-égaliseurs, flèches ↗, paires de points noir/orange, petits tirets orange. Ce sont les « sprinkles », environ 30 par écran, qui apparaissent quantifiés au 1/16.
- **Un mot héros par temps fort**, les autres en soutien. Mélange gras / contour / serif dans une même phrase.
- **Formes-gestes** : zigzag orange épais (44 px, bouts ronds) qui se dessine, parenthèses orange autour d'un mot, gribouillis noir manuscrit, souligné ondulé rouge.
- **Blocs image** : petite « photo » (ciel de nuit, lune, collines) sur laquelle un mot géant en dégradé orange déborde.
- **Coin orange** courbe qui pousse dans un angle à la fin d'une section.
- **Fond vivant** : formes floues (tickets) qui dérivent lentement, et grain à 5 %.

## 3. Grammaire de mouvement
- Caméra en **« snap & drift »** : à-coup de ½ temps sur le temps (`snap = outQuart(u^1.35)`), puis dérive lente. Légère rotation (±1,5°) et zoom (1,0–1,16) à chaque à-coup.
- **Pulsation** de la caméra sur chaque temps (+0,9 %) et sur le temps fort (+1,8 %).
- Lettres : Rise (texte serif), Pop (gras), Slide (italique gras), Glitch (mots courts), Color flicker (contours).
- **Transitions** : coupe franche + flash blanc à 55 % qui décroît sur ⅓ de temps ; flou directionnel sur les fouettés ; morphing (l'ellipse noire devient la pupille d'un œil) ; cadre gris qui s'élargit et blanchit pour entrer dans la scène suivante.
- **Section 3D** : cartes sombres à liseré orange qui tombent sur un sol clair avec ombre de contact, caméra qui plonge, puis explosion de bâtons orange/bleus.
- **Fin** : flou de sortie (0 → 40 px) + zoom de 8 %, puis carte titre sombre (`#1C1B1F`), texte qui se défloute lettre par lettre.

## 4. Structure type d'un montage de 20 s (10 mesures)
| Mesures | Scène |
|---|---|
| 1–2,5 | Collage d'ouverture + pan |
| 2,5–4 | Mot entouré (œil + parenthèses), bloc image |
| 4–4,5 | Duo de mots reliés par des icônes |
| 4,5–5 | Cadre gris + écriture manuscrite |
| 5–6 | Scène 3D de cartes |
| 6–8 | Reprise de la scène 2 avec d'autres mots |
| 8–9,5 | Reprise du collage (refrain) |
| 9,5–10 | Carte titre, posée sur le changement de section |

## 5. Templates à livrer en v1
1. **Editorial Night** (ce style).
2. **Swiss Grid** : noir/blanc/rouge, Helvetica-like, grille stricte.
3. **Y2K Chrome** : dégradés chromés, étoiles, contours.
4. **Brutalist Mono** : monospace, blocs, glitch.
5. **Lyric Minimal** : un mot par temps, plein écran, serif.

Chaque template est un projet `.kinetik` avec des **champs de paroles** (une ligne par phrase, horodatage au temps près) et des **emplacements** pour les mots. L'utilisateur colle ses paroles, choisit sa musique, et Kinetik place tout sur la grille.
