#!/usr/bin/env bash
# Monta um .dmg de instalação do gdown-click.app com atalho para /Applications.
#   ./scripts/build-dmg.sh
#   OUT=/caminho/gdown-click.dmg ./scripts/build-dmg.sh
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
BASE="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$BASE/src-tauri/tauri.conf.json")"
OUT="${OUT:-$BASE/dist/gdown-click-$VERSION.dmg}"
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/gdown-click-dmg.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$(dirname "$OUT")"

echo "→ compilando o app no staging"
APP_DIR="$STAGE/gdown-click.app" "$BASE/scripts/build-app.sh"
ln -s /Applications "$STAGE/Applications"

# limpa xattrs locais antes de gerar o DMG
xattr -cr "$STAGE/gdown-click.app" 2>/dev/null || true

echo "→ criando $OUT"
rm -f "$OUT"
hdiutil create -quiet -volname "gdown-click" -srcfolder "$STAGE" \
  -fs HFS+ -format UDZO -imagekey zlib-level=9 -ov "$OUT"

echo "✓ pronto: $OUT ($(du -h "$OUT" | cut -f1))"
echo "  arraste gdown-click.app para Applications na janela que abrir."
