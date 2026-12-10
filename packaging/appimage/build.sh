#!/bin/bash
# Construit dist/Kinetik-<version>-x86_64.AppImage.
#
#   APPIMAGETOOL=…/appimagetool-x86_64.AppImage RUNTIME=…/runtime-x86_64 packaging/appimage/build.sh
#
# Binaires : ceux de PREFIX (un arbre installé, par exemple packaging/arch/pkg/kinetik-git/usr),
# sinon compilés ici en release, sans chemins de compilation (comme le PKGBUILD).
# Copyright (c) 2026 ItzVyral — PolyForm Noncommercial 1.0.0.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
: "${APPIMAGETOOL:?chemin de appimagetool-x86_64.AppImage}"
: "${RUNTIME:?chemin du runtime AppImage (runtime-x86_64)}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
out="$root/dist/Kinetik-$version-x86_64.AppImage"
app="$root/target/appimage/Kinetik.AppDir"
rm -rf "$app"
mkdir -p "$app/usr/bin" "$root/dist"

if [ -n "${PREFIX:-}" ]; then
  install -m755 "$PREFIX/bin/kinetik" "$PREFIX/bin/kinetik-cli" "$app/usr/bin/"
else
  export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$root=/build/kinetik --remap-path-prefix=$HOME/.cargo=/build/cargo"
  export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$root=/build/kinetik -ffile-prefix-map=$HOME/.cargo=/build/cargo"
  cargo build --locked --release -p kinetik-ui -p kinetik-cli
  install -m755 target/release/kinetik target/release/kinetik-cli "$app/usr/bin/"
fi
strip "$app/usr/bin/kinetik" "$app/usr/bin/kinetik-cli" 2>/dev/null || true

# Polices, exemples, licences.
for family in assets/fonts/*/; do
  family=$(basename "$family")
  install -Dm644 -t "$app/usr/share/kinetik/fonts/$family" assets/fonts/"$family"/*.[ot]tf assets/fonts/"$family"/OFL.txt
done
install -Dm644 -t "$app/usr/share/kinetik/examples" examples/*.kinetik
install -Dm644 -t "$app/usr/share/kinetik/examples/presets" examples/presets/*.kinetik
install -Dm644 -t "$app/usr/share/licenses/kinetik" LICENSE.md NOTICE
install -Dm644 README.md "$app/usr/share/doc/kinetik/README.md"

# Intégration bureau : entrée de menu, type MIME, icônes.
install -Dm644 packaging/linux/kinetik.xml "$app/usr/share/mime/packages/kinetik.xml"
install -Dm644 packaging/linux/kinetik.desktop "$app/usr/share/applications/kinetik.desktop"
sed -i 's/^Categories=.*/&\nX-AppImage-Version='"$version"'/' "$app/usr/share/applications/kinetik.desktop"
cp "$app/usr/share/applications/kinetik.desktop" "$app/kinetik.desktop"
hicolor="$app/usr/share/icons/hicolor"
install -Dm644 assets/branding/kinetik.svg "$hicolor/scalable/apps/kinetik.svg"
install -Dm644 assets/branding/kinetik.svg "$hicolor/scalable/mimetypes/application-x-kinetik.svg"
for size in 16 32 48 64 128 256 512; do
  svg=assets/branding/kinetik.svg
  [ "$size" -le 48 ] && svg=assets/branding/Icon/32.svg
  mkdir -p "$hicolor/${size}x${size}/apps" "$hicolor/${size}x${size}/mimetypes"
  rsvg-convert -w "$size" -h "$size" "$svg" -o "$hicolor/${size}x${size}/apps/kinetik.png"
  cp "$hicolor/${size}x${size}/apps/kinetik.png" "$hicolor/${size}x${size}/mimetypes/application-x-kinetik.png"
done
cp "$hicolor/256x256/apps/kinetik.png" "$app/kinetik.png"
ln -sf kinetik.png "$app/.DirIcon"
install -m755 packaging/appimage/AppRun "$app/AppRun"

# appimagetool est lui-même une AppImage : extraite à la volée si FUSE manque.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$APPIMAGETOOL" --no-appstream --runtime-file "$RUNTIME" "$app" "$out"
echo "$out"
