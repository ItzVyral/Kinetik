# Kinetik

Logiciel de **motion design vectoriel spécialisé dans la typographie cinétique**, sur le modèle
d'After Effects (compositions, calques, keyframes, text animators, shape layers, caméra 3D,
expressions), avec une **synchro musicale native** : BPM, grille de temps, magnétisme sur les
temps, keyframes en beats, expressions liées au son.

Cible principale : **Arch Linux** (Wayland et X11, rendu Vulkan).

## Installation sur Arch Linux

Prérequis : un pilote Vulkan (`vulkan-radeon`, `vulkan-intel` ou `nvidia-utils`) et `base-devel`.

```bash
git clone https://github.com/ItzVyral/Kinetik.git
cd Kinetik/packaging/arch
makepkg -si
```

`makepkg` compile Kinetik en release (plusieurs minutes), installe `ffmpeg` et les autres
dépendances, puis le paquet `kinetik-git`. Il contient :

- `kinetik` : l'application (menu des applications, catégorie Vidéo) ;
- `kinetik-cli` : le rendu en ligne de commande ;
- l'association des fichiers `.kinetik` (double-clic pour les ouvrir), les icônes ;
- les polices livrées (Inter, Bodoni Moda, Archivo Black, Shippori Mincho, Zen Kaku Gothic New,
  Dela Gothic One, Noto Sans Mono : rendu identique sur toutes les machines) ;
- des projets d'exemple dans `/usr/share/kinetik/examples`.

Mise à jour : `git pull` puis `makepkg -si` à nouveau. Désinstallation :

```bash
sudo pacman -R kinetik-git
```

Pour les boîtes de dialogue Ouvrir et Enregistrer, il faut `xdg-desktop-portal` et un backend
(installé d'office avec KDE et GNOME). Pour le son par PipeWire, il faut `pipewire-alsa`.

## Premiers pas

### Une animation à partir de paroles (le plus rapide)

1. **Fichier › Assistant paroles → animation** (Ctrl+Maj+L).
2. Collez les paroles, une ligne par phrase. Le japonais et le latin sont tous deux pris en charge.
3. **Musique…** : choisissez le morceau. Kinetik détecte le tempo et démarre sur la section la
   plus énergique.
4. Choisissez un template : Editorial Night, Swiss Grid, Y2K Chrome, Brutalist Mono ou
   Lyric Minimal. Choisissez ensuite la durée, puis cliquez sur **Générer le montage**.

Chaque ligne devient une scène calée sur les mesures, et les mots entrent sur les temps. Tout
reste modifiable : chaque scène est une précomposition, qu'un clic ouvre dans le panneau Projet.

### Composer à la main

- **Ctrl+I** importe une musique. Le tempo est détecté et la timeline affiche mesures et temps.
  Le magnétisme (**Ctrl+Maj+;**) aimante les keyframes et les calques sur la grille.
- Pour créer des calques : **Ctrl+Alt+Maj+T** (texte), **Ctrl+Y** (solide),
  **Ctrl+Alt+Maj+Y** (nul). Les formes passent par l'outil forme (**Q**) ou la plume (**G**).
  Un SVG s'importe en calque de forme par **Fichier › Importer un SVG**.
- Pour animer une propriété : cliquez sur le chronomètre d'une propriété, déplacez la tête de
  lecture, puis modifiez la valeur. **F9** applique un Easy Ease et **Maj+F3** ouvre le Graph
  editor.
- Pour animer un texte : le panneau **Effets & presets** applique les presets (Rise, Pop, Slide,
  Typewriter, Decode, Glitch, Kinetic hit…), réglables ensuite comme des text animators d'AE.
- Les expressions se trouvent dans le panneau Propriétés, en JavaScript compatible AE. Kinetik
  ajoute des fonctions liées à la musique : `wiggle(2, 30)`, `loopOut("cycle")`,
  `value + [0, 40 * onBeat()]` ou `40 + 140 * audio.amp("low")`. Les actions « Pulser sur les
  basses » et « Pulser sur le temps » les créent pour vous.
- **Ctrl+P** ouvre la palette de commandes, qui permet de retrouver toutes les actions.

Les raccourcis sont ceux d'After Effects : Espace (lecture), P/S/R/T/A/U (propriétés), J/K
(keyframe précédente/suivante), I/O, B/N, [ et ], Alt+[ et Alt+], Ctrl+D, Ctrl+Maj+D, Ctrl+K…
La liste complète est dans `docs/after-effects/08-interface-et-raccourcis.md`.

### Exporter

**Ctrl+M** ajoute la composition à la **file d'attente de rendu**. Choisissez-y un format
prédéfini et le fichier de sortie, puis cliquez sur **Rendre**.

| Format | Fichier | Usage |
|---|---|---|
| H.264 (taille de la comp, 1080p, 4K) | `.mp4` | YouTube, partage |
| Vertical 1080×1920, carré 1080×1080, portrait 1080×1350 | `.mp4` | Reels, TikTok, Shorts, Instagram |
| ProRes 4444 + alpha | `.mov` | Montage, compositing |
| WebM VP9 + alpha | `.webm` | Web, OBS, incrustations |
| GIF animé | `.gif` | Partage rapide |
| Séquence PNG 16 bits + alpha | `.png` | Compositing |
| Lottie JSON | `.json` | Web et applications (lottie-web, Skottie, rlottie) |

Les vidéos incluent la musique de la composition, coupée et fondue comme dans la timeline.

Pour Lottie, la structure (calques, formes, précomps, masques, caches) est conservée. Le texte
est converti en contours et les animations sont échantillonnées image par image, puis
simplifiées. Les effets sans équivalent Lottie (flous, effets de calque, 3D) sont signalés.

### En ligne de commande

```bash
kinetik-cli render projet.kinetik -o video.mp4                    # H.264 + musique
kinetik-cli render projet.kinetik --preset vertical -o reel.mp4   # format prédéfini
kinetik-cli render projet.kinetik --alpha -o incrustation.mov     # ProRes 4444 + alpha
kinetik-cli render projet.kinetik --depth 16 -o rendu/img_####.png
kinetik-cli render projet.kinetik -o animation.json               # Lottie
kinetik-cli render projet.kinetik --frame 2.5 -o image.png        # une image
kinetik-cli presets                                               # formats prédéfinis
kinetik-cli assistant --lyrics paroles.txt --music morceau.mp3 -o montage.kinetik
kinetik-cli info projet.kinetik
```

## Développement

```bash
cargo run -p kinetik-ui                 # application (option : chemin d'un .kinetik)
cargo run -p kinetik-cli -- render examples/minimal.kinetik -o out.mp4
cargo test --workspace                  # tests unitaires + golden images (GPU requis)
cargo clippy --workspace -- -D warnings
```

L'organisation du code et les règles sont décrites dans `CLAUDE.md`, et l'avancement dans
`PLAN.md`. Les spécifications se trouvent dans `docs/` :

- `docs/after-effects/` : le modèle d'After Effects à reproduire ;
- `docs/engine/` : l'architecture, le format de projet et la synchro musicale ;
- `docs/product/` : le style et la matrice de parité ;
- `docs/platform/` : le packaging.

`reference/` contient le moteur de la vidéo de référence NIGHT DANCER, qui sert de vérité
terrain pour les timings et les easings.

Licence : GPL-3.0-or-later. Les polices livrées sont sous SIL Open Font License 1.1
(`assets/fonts/*/OFL.txt`).
