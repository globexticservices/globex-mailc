#!/usr/bin/env bash
# Compila Globex MailC para macOS y genera Globex MailC.app y el instalador .dmg.
#
# Uso (en un Mac):   ./build-macos.sh            → binario universal (Apple Silicon + Intel)
#                    ./build-macos.sh --native   → solo para la arquitectura de este Mac (más rápido)
#
# Firma opcional: si se define APPLE_SIGNING_IDENTITY (p. ej. "Developer ID Application: Globex (XXXXXXXXXX)")
# Tauri firma la app; con APPLE_ID, APPLE_PASSWORD y APPLE_TEAM_ID además la notariza. Sin firma, la
# primera vez hay que abrirla con clic derecho → Abrir (ver README).
set -euo pipefail
cd "$(dirname "$0")"

if [[ "$(uname)" != "Darwin" ]]; then
  echo "Este script debe ejecutarse en macOS." >&2
  exit 1
fi

# Herramientas de línea de comandos de Xcode (compilador, SDK de macOS)
if ! xcode-select -p >/dev/null 2>&1; then
  echo "Instalando las herramientas de línea de comandos de Xcode; vuelva a ejecutar el script cuando terminen."
  xcode-select --install || true
  exit 1
fi

if ! command -v cargo >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  source "$HOME/.cargo/env"
fi
cargo tauri --version >/dev/null 2>&1 || cargo install tauri-cli --version '^2' --locked

cd src-tauri
cargo test

if [[ "${1:-}" == "--native" ]]; then
  cargo tauri build --bundles app,dmg
  OUT=target/release/bundle
else
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  cargo tauri build --target universal-apple-darwin --bundles app,dmg
  OUT=target/universal-apple-darwin/release/bundle
fi

echo
echo "Generado:"
find "$OUT" -maxdepth 2 \( -name '*.app' -o -name '*.dmg' \) -print | sed 's/^/  /'
