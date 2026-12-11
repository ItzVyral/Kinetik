# Particules

Calque `Particles` (phase 19), à la manière de Particular ou CC Particle World : étincelles,
pétales, cœurs, éclats, points, étoiles. Modèle : `kinetik-core/src/particles.rs` ; moteur :
`kinetik-render/src/particles.rs`.

## 1. Rendu pur
Le rendu reste `render(projet, comp, t)` sans état caché : à chaque image, on recalcule les
naissances encore vivantes, puis chaque particule depuis sa naissance.

- **Émission continue** : le débit (animable) est cumulé à pas fixe de 1/120 s depuis le début
  du calque ; la particule n naît à l'instant exact où le cumul atteint n.
- **Rafales** : `count` particules au même instant, tous les `every` temps (grille de tempo,
  carte comprise) ou sur chaque frappe d'un type (`Composition.hits` : grosse caisse…).
- **Tirages** : durée de vie, vitesse, direction, taille, couleur, rotation, phase de voletage
  viennent d'un hachage de (graine du calque, numéro de la particule, n° du tirage).
- **Mouvement** : Euler semi-implicite à pas fixe de 1/120 s depuis la naissance (le dernier
  pas est partiel) : la même image donne les mêmes particules quel que soit l'ordre de rendu.
  Au plus 5 000 particules vivantes (les plus récentes).

## 2. Forces
`a = gravité − drag·v + turbulence(x, t) + attracteur`.
- Gravité et vent : vecteur constant (px/s²).
- Résistance de l'air : la vitesse décroît en `e^(−drag·t)`.
- Turbulence : rotationnel d'un potentiel lisse (somme de deux produits sin·cos), tourbillons
  sans source ni puits de taille `turbulence_scale`, amplitude `turbulence`.
- Attracteur : vers un point, `force · d / (|d| + 20)` (négatif : répulsion).

## 3. Émetteurs
Point, rectangle, ou **contours d'un autre calque** : le calque émetteur (texte, forme,
solide, métrage : son cadre) est dessiné dans un enregistreur de tracés, à l'instant de la
naissance arrondi au dixième de seconde, ramené dans le repère du calque de particules ; le
point de naissance est tiré au hasard le long des contours, à longueur égale (un texte émet
des étincelles de toutes ses lettres).

## 4. Dessin
Opacité : apparition sur 5 % de la vie, extinction sur les 25 derniers ; taille en √(1 − âge)
si « rétrécir ». Étincelle : trait le long de la vitesse (30 ms de trajet, au moins la
taille). Pétale : ellipse qui balance (±35°) et se retourne (échelle horizontale |cos|).
Cœur, étoile, éclat (triangle irrégulier propre à chaque particule) tournent.
Les effets du calque (Glow, Deep Glow, flou) s'appliquent aux particules.
