# Polices embarquées

Toutes ces polices sont sous **SIL Open Font License 1.1** (fichier `OFL.txt` dans chaque dossier).
Elles proviennent du dépôt officiel [google/fonts](https://github.com/google/fonts) (`ofl/<famille>/`),
récupérées le 2026-12-09.

| Dossier | Famille | Fichiers | Usage (cf. `docs/product/style-kinetic-guide.md`) |
|---|---|---|---|
| `ShipporiMincho/` | Shippori Mincho | Regular, SemiBold, Bold | Serif élégant JP |
| `DelaGothicOne/` | Dela Gothic One | Regular | Display gras JP |
| `ZenKakuGothicNew/` | Zen Kaku Gothic New | Regular, Bold, Black | Sans / contour (900) |
| `BodoniModa/` | Bodoni Moda | variable `opsz,wght`, romain + italique | Serif élégant latin, chiffres « #01. » |
| `Inter/` | Inter | variable `opsz,wght`, romain + italique | Micro-légendes |
| `ArchivoBlack/` | Archivo Black | Regular | Display gras latin |
| `NotoSansMono/` | Noto Sans Mono | Regular | Repli des symboles (blocs ▚▞▒░, formes ◢◆●) : glyphes du preset Glitch |

Notes :
- Noto Sans Mono vient du paquet Arch `noto-fonts` 1:2026.12.01 (amont : notofonts/latin-greek-cyrillic,
  v2.014), licence OFL 1.1 sans nom réservé.
- Les fontes variables ont été renommées (`Inter[opsz,wght].ttf` → `Inter-VF.ttf`) pour éviter
  les crochets et virgules dans les chemins.
- Seules les graisses utilisées par la référence et les templates sont incluses, pour limiter la
  taille du dépôt (Shippori Mincho pèse ~8,6 Mo par graisse). Les autres graisses (Shippori Medium/
  ExtraBold, Zen Kaku Light/Medium) peuvent être ajoutées depuis la même source si besoin.
