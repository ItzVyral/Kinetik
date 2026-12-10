#!/bin/bash
# Vidéo promo 9:16 de Kinetik, faite avec Kinetik : dist/kinetik-promo-9x16.mp4 (18 s, 1080×1920).
# Le beat est généré ici (libre de droits), puis l'assistant monte les paroles dessus.
# Copyright (c) 2026 ItzVyral — PolyForm Noncommercial 1.0.0.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$here/../.."
cli="${KINETIK_CLI:-$root/target/release/kinetik-cli}"
work="$root/target/promo"
mkdir -p "$work" "$root/dist"
python3 "$here/beat.py" "$work/beat.wav"
cd "$work"
"$cli" assistant --lyrics "$here/paroles.txt" --music beat.wav --start 2 --seconds 18 \
  --template editorial-night --size 1080x1920 --title KINETIK -o promo.kinetik
"$cli" render promo.kinetik --strict-glyphs --crf 18 -o "$root/dist/kinetik-promo-9x16.mp4"
