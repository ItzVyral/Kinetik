# Plateformes et packaging

**Priorité absolue : Arch Linux.** Les autres plateformes sont optionnelles, dans cet ordre : Windows, macOS, Debian, Fedora.

## 1. Arch Linux (cible principale)
- **Dépendances système** : `vulkan-icd-loader` + le pilote Vulkan (`vulkan-radeon` / `vulkan-intel` / `nvidia-utils`), `ffmpeg`, `fontconfig`, `pipewire` (ou `alsa-lib`), `libxkbcommon`, `wayland`, `libx11` (XWayland).
- **Build** : `rust` et `cargo` (paquet `rust` ou `rustup`), `pkgconf`.
- Support **Wayland natif** (winit) et X11, HiDPI fractionnaire.
- Intégration bureau : fichier `.desktop`, icône SVG dans `/usr/share/icons/hicolor/scalable/apps/`, type MIME `application/x-kinetik` (`.kinetik`) avec association de fichier.
- **PKGBUILD** : `packaging/arch/PKGBUILD` (paquet `kinetik-git`, prêt pour l'AUR en remplaçant la
  source `git+file://` par l'URL publique). Il compile `kinetik` et `kinetik-cli` en release, génère
  les icônes PNG 16→512 avec `rsvg-convert` (version 32 px jusqu'à 48 px), installe le lanceur
  `packaging/linux/kinetik.desktop`, le type MIME `packaging/linux/kinetik.xml`
  (`application/x-kinetik`, icône `application-x-kinetik`), les polices livrées dans
  `/usr/share/kinetik/fonts` avec leurs licences OFL, et les exemples. Les hooks pacman de
  `desktop-file-utils`, `shared-mime-info` et `gtk-update-icon-cache` mettent à jour les caches.
- Installation locale : `makepkg -si` depuis `packaging/arch/` ; désinstallation : `sudo pacman -R kinetik-git`.
- **AppImage** : `packaging/appimage/build.sh` assemble `Kinetik.AppDir` (binaires, polices,
  exemples, licences, lanceur, MIME, icônes) et le passe à `appimagetool` avec le runtime type 2
  (`APPIMAGETOOL`, `RUNTIME` ; `PREFIX` réutilise un arbre déjà compilé, sinon `cargo build
  --release` sans chemins de compilation). Les binaires n'ont besoin que de glibc, libgcc,
  fontconfig et alsa-lib, présents sur tout bureau Arch ; Vulkan, Wayland et X11 sont chargés à
  l'exécution depuis le système (le pilote GPU doit être celui de la machine). `AppRun` trouve
  les polices dans l'image, lance `kinetik-cli` avec l'argument `cli`, et `--install` /
  `--uninstall` gèrent l'intégration bureau dans `~/.local/share` (copie dans
  `~/Applications`), sans `sudo`. Lancement : `fuse2`, ou `APPIMAGE_EXTRACT_AND_RUN=1`.

## 2. Windows (option 1)
wgpu → DX12/Vulkan. Installeur **MSI via `cargo-wix`** ou Inno Setup. ffmpeg embarqué (build LGPL de gyan.dev) dans `bin/`. Polices : DirectWrite via fontique.

## 3. macOS (option 2)
wgpu → Metal. Bundle `.app` via `cargo-bundle`, signature et notarisation (compte Apple Developer requis). ffmpeg embarqué. Universal binary (x86_64 + arm64).

## 4. Debian (option 3)
Paquet `.deb` via `cargo-deb`. Dépendances : `libvulkan1`, `ffmpeg`, `libfontconfig1`, `libxkbcommon0`, `libwayland-client0`.

## 5. Fedora (option 4)
`.rpm` via `cargo-generate-rpm`. ffmpeg via RPM Fusion (`ffmpeg-free` ne contient pas H.264).

## 6. Bonus universels (faible coût)
**AppImage** et **Flatpak** (Flathub) couvrent Debian, Fedora et les autres distributions d'un coup. Ils peuvent remplacer les points 4 et 5 si le temps manque.
