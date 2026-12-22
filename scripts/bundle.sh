#!/usr/bin/env bash
# Empaqueta el binario como .app y lo firma con un certificado estable.
#
# Por qué importa firmar con identidad estable: con firma ad-hoc ("-") el
# "designated requirement" cambia en cada build y macOS (TCC) olvida el
# permiso de Screen Recording => te lo vuelve a pedir en cada compilación.
#
# Uso: scripts/bundle.sh [bin]     (default: capturo)
set -euo pipefail

BIN="${1:-capturo}"
IDENTITY="${CAPTURO_SIGN_IDENTITY:-capturo-dev}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/target/capturo.app"

cargo build --release --manifest-path "$ROOT/Cargo.toml" --bin "$BIN"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$ROOT/target/release/$BIN" "$APP/Contents/MacOS/capturo"
cp "$ROOT/resources/Info.plist" "$APP/Contents/Info.plist"
cp "$ROOT/resources/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"

if security find-identity -v -p codesigning | grep -q "$IDENTITY"; then
  codesign --force --deep --sign "$IDENTITY" "$APP"
  echo "Firmado con '$IDENTITY'"
else
  echo "WARN: no existe la identidad '$IDENTITY' en el Keychain; firmo ad-hoc." >&2
  echo "      macOS te pedirá el permiso de pantalla en cada build." >&2
  echo "      Crear: Keychain Access > Certificate Assistant > Create a Certificate" >&2
  echo "      (nombre: $IDENTITY, tipo: Code Signing, self-signed)." >&2
  codesign --force --deep --sign - "$APP"
fi

echo "Listo: $APP"
