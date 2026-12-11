# Expressions — automatisation des propriétés

AE permet d'attacher un script JS à n'importe quelle propriété. Kinetik fournit un équivalent sûr et rapide.

## 1. Choix technique recommandé
- Langage : **Rhai** (embarqué en Rust, sandboxé) ou **JavaScript via QuickJS** (`rquickjs`), pour la compatibilité avec les expressions AE copiées-collées.
- Recommandation : **QuickJS** avec une API compatible AE, compilée et mise en cache par propriété, sans aucun accès fichier ni réseau.

## 2. API minimale à fournir (compatible AE)
| Fonction / variable | Sens |
|---|---|
| `time`, `value`, `thisLayer`, `thisComp`, `index`, `inPoint`, `outPoint` | contexte |
| `thisComp.layer("Nom").transform.position` / `.effect("X")("Slider")` | lier des propriétés entre calques |
| `valueAtTime(t)`, `velocityAtTime(t)`, `speedAtTime(t)` | échantillonnage |
| `wiggle(freq, amp, octaves=1, amp_mult=.5, t=time)` | bruit continu |
| `loopIn/loopOut("cycle"|"pingpong"|"offset"|"continue")` | boucles |
| `linear/ease/easeIn/easeOut(t, tMin, tMax, v1, v2)` | interpolations |
| `seedRandom(seed, timeless)`, `random()`, `gaussRandom()`, `noise()` | aléatoire |
| `length()`, `normalize()`, `add/sub/mul/div`, `clamp`, `degreesToRadians` | maths vectorielles |
| `key(n)`, `numKeys`, `nearestKey(t)` | keyframes |
| `marker.key(n).time`, `marker.nearestKey(time)` | marqueurs (synchro audio) |

## 3. Extensions Kinetik (au-delà d'AE)
| Ajout | Sens |
|---|---|
| `beat`, `bar`, `beatPhase`, `bpm` | temps musicaux de la comp |
| `onBeat(decay=7)` | 1 sur le temps puis décroissance exponentielle (pulsations) |
| `onKick(decay=7)`, `onSnare()`, `onHat()`, `onBass()`, `onVoice()` | idem sur les frappes détectées (`docs/engine/frappes-et-pistes.md` §3) ; `onHit("kick", decay)`, `hitCount("snare")` |
| `audio.amp(band="low"|"mid"|"high")` | amplitude audio filtrée à l'instant courant |
| `stagger(i, n, step, order)` | décalage d'animation par index |

## 4. Expressions classiques à tester (suite de tests)
```js
wiggle(3, 20)
loopOut("pingpong")
value + [0, Math.sin(time*4)*10]
thisComp.layer("Null 1").transform.rotation * 2
s = 1 + 0.02*onBeat(); [value[0]*s, value[1]*s]
```
