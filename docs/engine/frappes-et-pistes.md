# Pistes séparées et frappes

Complète `audio-sync.md` (tempo, grille, synchro) pour la phase 18 : séparer la musique en
pistes et y repérer les frappes, pour caler l'animation sur la grosse caisse plutôt que sur
une grille régulière.

## 1. Pistes séparées (`kinetik-audio/src/stems.rs`)
Sans modèle d'IA : masques sur la STFT (2048 points, pas de 512, Hann, synthèse par
addition-recouvrement pondérée, inverse exacte).

| Piste | Masque |
|---|---|
| batterie | percussive de la séparation harmonique/percussive par filtres médians (Fitzgerald 2010 : 17 trames en temps, 17 canaux en fréquence, Wiener au carré) |
| basse | harmonique × passe-bas 250 Hz (pente d'ordre 8) |
| voix | harmonique × (1 − passe-bas) × bande vocale 150 Hz – 7 kHz × similarité stéréo⁴ (Avendano : `2|L·R̄| / (|L|² + |R|²)`, 1 au centre) |
| autre | le complément exact |

Les quatre pistes font le morceau (test : écart < 10⁻³). Limites : une voix décentrée ou une
voix doublée en stéréo large tombe dans « autre » ; un instrument harmonique au centre dans
la bande vocale (synthé lead) tombe dans « voix ». En mono, tout l'harmonique au-dessus de
250 Hz est « voix ». Commande : `kinetik-cli stems musique.mp3 -o dossier/` (WAV flottants).

## 2. Frappes (`kinetik-audio/src/hits.rs`)
Enveloppes RMS (10 ms tous les 5 ms) des bandes des pistes, flux d'attaque (hausse du log de
l'énergie) et pics : maximum local sur ±30 ms, au-dessus de la moyenne locale (±0,4 s) plus
½ écart type, et de 8 % du flux maximal.

- **Batterie** : candidats = pics du flux de trois bandes de la piste batterie (< 120 Hz,
  1,5–5 kHz, > 8 kHz), fusionnés à 20 ms. Classement par la hausse d'énergie **linéaire** de
  chaque bande (maximum des 40 ms qui suivent moins la moyenne des 20 ms d'avant), rapportée
  au 95ᵉ centile du morceau : grosse caisse si basses ≥ 30 %, caisse claire si médiums ≥ 35 %,
  sinon charleston si aigus ≥ 30 %. Le flux logarithmique seul, insensible au niveau, prend la
  fuite d'une bande voisine sur un silence pour une frappe.
- **Basse et voix** : enveloppe lissée (40 / 30 ms) ; une attaque n'est gardée que si le
  niveau monte **durablement** : 50 ms puis 150 ms après, il dépasse celui des 50 ms d'avant
  de 25 % du niveau fort du morceau (une fuite de grosse caisse dans la basse retombe
  aussitôt). Intervalles minimaux : 120 ms (basse), 150 ms (voix), appliqués après ce tri.

Test : groove synthétique à 120 BPM (grosse caisse, caisse claire sur 2 et 4, charleston sur
les contretemps, basse, voix) : rappel et précision ≥ 90 % à ±25 ms pour chaque type.

## 3. Dans le projet et les expressions
`Composition.hits` : une piste par type, instants en temps de comp. Les expressions lisent
`onKick(decay)`, `onSnare()`, `onHat()`, `onBass()`, `onVoice()` : 1 sur la frappe, puis
`exp(−decay × temps écoulés)` (en temps musicaux comme `onBeat`, 0,5 s par temps sans tempo),
0 avant la première ; `onHit("kick", decay)` et `hitCount("snare")` (frappes passées).
