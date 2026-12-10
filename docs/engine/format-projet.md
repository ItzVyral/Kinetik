# Format de projet `.kinetik`

- Fichier texte **RON** (lisible, diffable), extension `.kinetik`, ou dossier `.kinetikproj/` (projet + `assets/` copiés) pour la portabilité.
- Champ `version` + migrations automatiques à l'ouverture.
- Les médias sont référencés par chemin relatif + empreinte SHA-256 (relocalisation automatique).
- Les temps sont stockés **en secondes** ; si la comp a un `tempo`, les keyframes peuvent porter `t_beats` (source de vérité), et les secondes sont recalculées quand le BPM change.

## Exemple minimal
```ron
(
  version: 1,
  comps: {
    "main": (
      name: "NIGHT DANCER — refrain", size: (1920, 1080), fps: (30, 1), duration: 20.513,
      bg: "#EFEEF1",
      tempo: Some((bpm: 117.0, offset: 0.0, beats_per_bar: 4)),
      audio: Some((asset: "night_dancer", start_in_file: 74.040, fade_out: 1.6)),
      motion_blur: (enabled: true, shutter_angle: 270.0, shutter_phase: -135.0, samples: 8),
      layers: [
        (
          name: "ねえ、", kind: Text((
            text: "ねえ、", font: "Dela Gothic One", size: 190.0, fill: "#111113",
            animators: [ Preset(Pop(start_beats: 0.5, stagger_beats: 0.25, overshoot: 2.4)) ],
          )),
          transform: ( position: Static((1100.0, 120.0)) ),
          in_beats: 0.0, out_beats: 9.25,
        ),
        (
          name: "zigzag", kind: Shape((
            groups: [ ( items: [
              Path(points: "M20 40 C 140 10, 300 0, 330 30 C 350 60, 60 100, 40 130 C 20 160, 320 120, 340 150"),
              Stroke(color: "#FF7300", width: 44.0, cap: Round, join: Round),
              TrimPaths(end: Animated([ (t_beats: 5.0, v: 0.0, ease_out: Named(InOutCubic)), (t_beats: 5.7, v: 100.0) ])),
            ]) ],
          )),
          in_beats: 0.0, out_beats: 9.25,
        ),
      ],
    ),
  },
)
```

## Métrage (vidéo, image)
Un calque `Footage("id")` affiche l'asset `id` : vidéo (décodée par ffmpeg) ou image fixe. Son
image est posée au coin haut gauche du calque, en pixels du média ; le temps du calque est le
temps dans le média (`start` choisit le point d'entrée : `start = entrée dans la comp − entrée
dans le clip`). Avant le début du média : première image ; après la fin : dernière image. La
taille de l'asset (`size`) donne la boîte du calque (effets, caches, sélection) ; absente, c'est
celle de la comp.

```ron
assets: {
  "clip": (path: "clips/plan-12.mp4", size: (1920, 1080)),
},
// …
(
  name: "plan 12", kind: Footage("clip"),
  // Cadrage 9:16 d'une source 16:9 : remplir la hauteur, centré sur x = 1200 de la source.
  transform: ( anchor: (1200.0, 540.0), position: (540.0, 960.0), scale: (177.78, 177.78) ),
  in_point: 4.0, out_point: 5.67, start: 1.5,   // clip lu à partir de 2,5 s
),
```

## Import de la référence
`reference/night-dancer-motion.js` contient toutes les scènes de la vidéo de référence : positions, temps en beats, easings et textes. **Premier test d'acceptation de Kinetik : reconstruire ce montage dans un `.kinetik` et obtenir un rendu visuellement identique** (voir `PLAN.md`, phase 6).
