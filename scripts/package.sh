#!/usr/bin/env bash
# Empaqueta Grabalo para publicarlo:
#
#   dist/Grabalo-X.Y.Z-macos-arm64.zip          la app, lista para descomprimir
#   dist/Grabalo-X.Y.Z-macos-arm64.zip.sha256   su suma (la usa el cask de Homebrew)
#
# Lo usa scripts/release.sh. Todo ocurre en este Mac: el certificado y las
# credenciales de notarización no salen del llavero.
#
# Para que la app abra con doble clic en cualquier Mac, sin advertencias, hace
# falta un certificado «Developer ID Application» en el llavero y credenciales de
# notarytool guardadas en un perfil (por defecto «grabalo»; ver docs/RELEASING.md).
# Con eso la app se firma con hardened runtime, se notariza y se grapa. Si falta
# algo, el paquete se genera igual pero SIN notarizar y release.sh se niega a
# publicarlo.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
PROFILE="${GRABALO_NOTARY_PROFILE:-grabalo}"
DIST="$ROOT/dist"
APP="$DIST/Grabalo.app"
ZIP="$DIST/Grabalo-$VERSION-macos-arm64.zip"

[ "$(uname -m)" = arm64 ] || { echo "Error: este script empaqueta para Apple Silicon y necesita un Mac arm64." >&2; exit 1; }

# Compila en release y arma target/grabalo.app (con la firma de desarrollo).
./scripts/bundle.sh

rm -rf "$DIST"
mkdir -p "$DIST"
ditto "$ROOT/target/grabalo.app" "$APP"

# La versión sale de Cargo.toml: así no hay dos números que se desincronicen.
PLIST="$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VERSION" -c "Set :CFBundleVersion $VERSION" "$PLIST"

DEVID=$(security find-identity -v -p codesigning | sed -n 's/^ *[0-9]*) \([0-9A-F]\{40\}\) "Developer ID Application.*/\1/p' | head -1)
NOTARIZED=no

if [ -n "$DEVID" ] && xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1; then
  codesign --force --options runtime --timestamp \
    --entitlements "$ROOT/resources/entitlements.plist" --sign "$DEVID" "$APP"
  codesign --verify --strict --deep "$APP"

  SUBMIT="$DIST/notarize.zip"
  ditto -c -k --keepParent "$APP" "$SUBMIT"
  echo "Notarizando (Apple tarda unos minutos)…"
  RESULT=$(xcrun notarytool submit "$SUBMIT" --keychain-profile "$PROFILE" --wait --output-format json)
  STATUS=$(echo "$RESULT" | plutil -extract status raw -o - - 2>/dev/null || true)
  ID=$(echo "$RESULT" | plutil -extract id raw -o - - 2>/dev/null || true)
  if [ "$STATUS" != Accepted ]; then
    echo "Error: Apple no aceptó la notarización ($STATUS). Su informe:" >&2
    [ -z "$ID" ] || xcrun notarytool log "$ID" --keychain-profile "$PROFILE" >&2 || true
    exit 1
  fi
  rm -f "$SUBMIT"
  xcrun stapler staple "$APP"
  spctl --assess --type execute --verbose "$APP"
  NOTARIZED=yes
else
  echo "AVISO: sin certificado «Developer ID Application» o sin credenciales en el perfil" >&2
  echo "       «${PROFILE}» de notarytool, la app NO va notarizada (macOS mostrará una advertencia)." >&2
  # Cambiar el Info.plist invalidó la firma de bundle.sh: se firma de nuevo.
  IDENTITY="${GRABALO_SIGN_IDENTITY:-grabalo-dev}"
  if security find-identity -v -p codesigning | grep -q "$IDENTITY"; then
    codesign --force --sign "$IDENTITY" "$APP"
  else
    codesign --force --sign - "$APP"
  fi
fi

ditto -c -k --keepParent "$APP" "$ZIP"
(cd "$DIST" && shasum -a 256 "$(basename "$ZIP")" > "$(basename "$ZIP").sha256")

echo
echo "Versión:    $VERSION"
echo "Notarizada: $NOTARIZED"
echo "Paquete:    $ZIP"
echo "Suma:       $(cut -d' ' -f1 "$ZIP.sha256")"
