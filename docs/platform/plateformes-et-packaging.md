# Plateformes et packaging

**Priorité absolue : Arch Linux.** Les autres plateformes sont optionnelles, dans cet ordre : Windows, macOS, Debian, Fedora.

## 1. Arch Linux (cible principale)
- **Dépendances système** : `vulkan-icd-loader` + le pilote Vulkan (`vulkan-radeon` / `vulkan-intel` / `nvidia-utils`), `ffmpeg`, `fontconfig`, `pipewire` (ou `alsa-lib`), `libxkbcommon`, `wayland`, `libx11` (XWayland).
- **Build** : `rust` et `cargo` (paquet `rust` ou `rustup`), `pkgconf`.
- Support **Wayland natif** (winit) et X11, HiDPI fractionnaire.
- Intégration bureau : fichier `.desktop`, icône SVG dans `/usr/share/icons/hicolor/scalable/apps/`, type MIME `application/x-kinetik` (`.kinetik`) avec association de fichier.
- **PKGBUILD** dans `packaging/arch/` (paquet `kinetik-git` pour l'AUR) :

```bash
pkgname=kinetik-git
pkgver=0.1.0
pkgrel=1
pkgdesc="Kinetic typography & vector motion design"
arch=('x86_64' 'aarch64')
url="https://example.invalid/kinetik"
license=('GPL-3.0-or-later')
depends=('vulkan-icd-loader' 'ffmpeg' 'fontconfig' 'libxkbcommon' 'wayland' 'pipewire-alsa')
makedepends=('cargo' 'git' 'pkgconf')
source=("$pkgname::git+file://$HOME/Documents/Code/Kinetik")
sha256sums=('SKIP')
build() { cd "$pkgname"; cargo build --release --locked -p kinetik-ui -p kinetik-cli; }
package() {
  cd "$pkgname"
  install -Dm755 target/release/kinetik      "$pkgdir/usr/bin/kinetik"
  install -Dm755 target/release/kinetik-cli  "$pkgdir/usr/bin/kinetik-cli"
  install -Dm644 packaging/linux/kinetik.desktop "$pkgdir/usr/share/applications/kinetik.desktop"
  install -Dm644 assets/branding/kinetik.svg     "$pkgdir/usr/share/icons/hicolor/scalable/apps/kinetik.svg"
  install -Dm644 packaging/linux/kinetik.xml     "$pkgdir/usr/share/mime/packages/kinetik.xml"
  cp -r assets "$pkgdir/usr/share/kinetik"
}
```
Installation locale : `makepkg -si` depuis `packaging/arch/`.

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
