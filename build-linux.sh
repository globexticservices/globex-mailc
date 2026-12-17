#!/usr/bin/env bash
# Compila Globex MailC para Linux y genera los paquetes .deb y .AppImage.
set -euo pipefail
cd "$(dirname "$0")"

if command -v apt-get >/dev/null; then
  sudo apt-get update
  sudo apt-get install -y build-essential curl wget file pkg-config libssl-dev \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev
elif command -v dnf >/dev/null; then
  sudo dnf install -y gcc gcc-c++ make curl wget file pkgconf-pkg-config openssl-devel \
    webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel librsvg2-devel dbus-devel
else
  echo "Instale manualmente: webkit2gtk 4.1, gtk3, librsvg2, dbus (paquetes de desarrollo)." >&2
fi

if ! command -v cargo >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  source "$HOME/.cargo/env"
fi
cargo tauri --version >/dev/null 2>&1 || cargo install tauri-cli --version '^2' --locked

cd src-tauri
cargo test
cargo tauri build
echo
echo "Paquetes generados:"
find target/release/bundle -maxdepth 2 \( -name '*.deb' -o -name '*.AppImage' -o -name '*.rpm' \) -print | sed 's/^/  /'
