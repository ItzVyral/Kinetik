# Synchro musicale — la fonctionnalité phare de Kinetik

After Effects n'a aucune notion de tempo. Kinetik en fait une fonctionnalité de premier plan. Tout ce qui suit a été validé en pratique sur la vidéo de référence (NIGHT DANCER).

## 1. Leçons apprises sur la vidéo de référence (à ne pas répéter)
- Une première estimation donnait **117,5 BPM** au lieu de **117,0**. Le décalage atteignait **+80 ms** après 40 temps, ce qui est nettement perceptible. Il faut **affiner le BPM au 1/100** sur une longue fenêtre (> 30 s), pas sur 16 s.
- Un faux « break » avait été détecté parce que la grille dérivait : avec un mauvais BPM, les attaques sortent de la fenêtre de recherche. Il faut toujours **ré-estimer la phase** après avoir affiné le tempo.
- Des débuts d'animation à 0,2 ou 0,28 temps « flottent » visuellement. Il faut **tout quantifier au 1/16** par défaut.
- Avec un easing `outExpo`, l'essentiel du mouvement se fait au début. Le **début** de la keyframe doit donc tomber sur le temps.
- Une section accélérée (compression temporelle ×1,07) désynchronise tous ses événements. Il ne faut **jamais étirer une section en dehors de la grille**.

## 2. Algorithme de détection (implémenté dans `kinetik-audio`)
1. Décodage → mono 44,1 kHz → enveloppes RMS par fenêtre de 10 ms, dans 3 bandes : **basses** (< 120 Hz, kick), **médiums** (1,5–5 kHz, caisse claire/hi-hat), **large bande**.
2. **Flux d'attaque** = `max(0, e[n] − e[n−1])` par bande (ou flux spectral via FFT 2048/512).
3. **Tempo grossier** : autocorrélation du flux pour des BPM de 60 à 200, pas de 0,5. On garde les pics et on résout l'ambiguïté double/moitié (préférer 90–180).
4. **Tempo fin + phase** : recherche conjointe BPM (pas de 0,01) × phase (pas de 5 ms) qui maximise `Σ flux(t_k)` sur la grille, sur toute la piste.
5. **Temps fort de la mesure** (downbeat) : la phase modulo 4 dont les temps portent le plus d'énergie de basses, plus les changements de section.
6. **Carte de structure** : énergie par mesure et par bande → segmentation (intro, couplet, refrain, break) par détection de ruptures. Affichée en couleurs sur la timeline.
7. **Vérification** : pour chaque temps, décalage de l'attaque la plus proche. L'interface signale une dérive dès qu'elle dépasse 15 ms.

Contrôles manuels : tap tempo, déplacement de la grille, BPM variable par segments (tempo map).

## 3. Fonctions de timeline
- Règle en **mesures.temps.double-croches** (`12.3.2`), commutable avec le timecode.
- **Magnétisme** des keyframes et des in/out points sur la grille (1/1, 1/2, 1/4, 1/8, 1/16, triolets).
- **Quantification** d'une sélection de keyframes (Q).
- Durées de keyframes exprimées en temps (« 0,5 temps ») : changer le BPM recalcule l'animation.
- **Marqueurs automatiques** sur les attaques fortes (kick, caisse claire), éditables.
- **Pistes d'enveloppe audio** (basses/médiums/aigus) liables à n'importe quelle propriété, avec gain, lissage et seuil.
- **Pulsation sur les temps** en un clic sur la caméra ou un calque (cf. `onBeat()`).

## 4. Outil de vérification de synchro (repris de la référence)
Après rendu, on mesure l'énergie de mouvement à l'image (différence entre images successives), et on trace un histogramme des hausses de mouvement selon la phase dans le temps (8 cases). Une vidéo bien calée a un pic dominant en phase 0 et des pics secondaires en 0,5 et 0,25/0,75. À exposer dans l'interface : panneau « Sync report ».
