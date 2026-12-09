# Interface et raccourcis — reproduire l'ergonomie d'AE

L'utilisateur d'AE doit se sentir chez lui dans Kinetik. On reprend la disposition et les raccourcis principaux.

## 1. Panneaux (disposition par défaut)
```
┌───────────────┬────────────────────────────────────┬──────────────┐
│ Projet        │            Viewer (comp)           │ Propriétés / │
│ (assets,      │  - zoom, safe zones, grille        │ Effets &     │
│  comps)       │  - poignées de transform/chemins   │ Presets /    │
│               │  - trajectoires de position        │ Caractères   │
├───────────────┴────────────────────────────────────┴──────────────┤
│ Timeline : liste des calques (switches, parent, mode)  │ pistes,    │
│ propriétés dépliables, keyframes ◆, forme d'onde audio │ Graph Ed.  │
│ GRILLE DE TEMPS MUSICAUX (mesures/temps) + marqueurs    │            │
└────────────────────────────────────────────────────────────────────┘
```
Panneaux ancrables (docking), sauvegarde des espaces de travail, thème sombre par défaut.

## 2. Raccourcis AE à reproduire à l'identique
| Touche | Action |
|---|---|
| Espace | Lecture/pause |
| 0 (pavé num.) / Shift+Espace | Aperçu |
| J / K | Keyframe précédente / suivante |
| I / O | Aller au in/out point du calque |
| B / N | Début / fin de la zone de travail |
| Alt+[ / Alt+] | Couper le in / out du calque au temps courant |
| [ / ] | Déplacer le calque pour qu'il commence / finisse au temps courant |
| Ctrl+Shift+D | Diviser le calque |
| P / S / R / T / A | Afficher Position / Scale / Rotation / Opacité / Anchor |
| U / UU | Propriétés animées / modifiées |
| E | Effets |
| M / MM | Masques |
| LL | Forme d'onde audio |
| F9 | Easy Ease |
| Shift+F3 | Graph Editor |
| Alt+clic chrono | Ajouter une expression |
| Ctrl+D | Dupliquer |
| Ctrl+Alt+Shift+C | Nouvelle caméra |
| Ctrl+Alt+Y | Nouveau calque d'ajustement |
| Ctrl+Y | Nouveau solide |
| Ctrl+T | Outil texte |
| Q | Outils de forme (rectangle/ellipse/étoile) |
| G | Plume (pen tool) |
| V / W / Y / H | Sélection / rotation / pan-behind (anchor) / main |
| * (pavé num.) | Marqueur |
| Ctrl+K | Réglages de comp |
| Ctrl+M | Ajouter à la file de rendu |

## 3. Améliorations UX propres à Kinetik
- **Mode « Beat »** : la timeline affiche mesures et temps ; magnétisme par défaut sur le 1/16.
- **Tap tempo** (touche `T` maintenue sur la forme d'onde) + détection automatique du BPM.
- **Palette de commandes** (Ctrl+P) : toutes les actions par recherche floue.
- **Presets glisser-déposer** sur un calque texte, prévisualisés en survol.
- **Annuler/rétablir illimité** + historique visuel.
- **Sauvegarde automatique** toutes les 2 minutes, avec versions.
