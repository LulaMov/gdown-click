#!/usr/bin/env bash
# Empacota a extensão para distribuição:
#   dist/gdown-click-extension-<versão>.zip        → store (sem "key"; a store define o ID)
#   dist/gdown-click-extension-<versão>-dev.zip    → unpacked local (com "key", ID atual)
#   dist/gdown-click-extension-<versão>.crx        → instalação local, se houver a chave privada
#
#   ./scripts/build-extension.sh
#   KEY_PEM=/caminho/key.pem ./scripts/build-extension.sh
set -euo pipefail
BASE="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="$(python3 - "$BASE/extension/manifest.json" <<'PY'
import json, sys
print(json.load(open(sys.argv[1]))["version"])
PY
)"
DIST="$BASE/dist"
KEY_PEM="${KEY_PEM:-$HOME/.config/gdown-click/private/key.pem}"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/gdown-ext.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$DIST" "$TMP/dev"

cp -R "$BASE/extension/." "$TMP/dev/"
find "$TMP/dev" -name '.DS_Store' -delete

# pacote de desenvolvimento: mantém a chave pública e o ID khhj...
(cd "$TMP/dev" && zip -qr "$DIST/gdown-click-extension-$VERSION-dev.zip" .)

# pacote da Chrome Web Store: sem "key"; a store gera e mantém o ID do item
cp -R "$TMP/dev" "$TMP/store"
python3 - "$TMP/store/manifest.json" <<'PY'
import json, sys
p = sys.argv[1]
d = json.load(open(p))
d.pop("key", None)
with open(p, "w") as fh:
    json.dump(d, fh, ensure_ascii=False, indent=2)
    fh.write("\n")
PY
(cd "$TMP/store" && zip -qr "$DIST/gdown-click-extension-$VERSION.zip" .)

# CRX local opcional (Chrome/Brave pode exigir modo desenvolvedor para instalar)
if [ -f "$KEY_PEM" ]; then
  cp -R "$TMP/dev" "$TMP/crx-src"
  # o Chromium exige PKCS#8; o key.pem histórico é PKCS#1
  openssl pkcs8 -topk8 -nocrypt -in "$KEY_PEM" -out "$TMP/key-pkcs8.pem" 2>/dev/null || true
  if [ -f "$TMP/key-pkcs8.pem" ]; then
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" \
      --pack-extension="$TMP/crx-src" --pack-extension-key="$TMP/key-pkcs8.pem" \
      >/dev/null 2>&1 || true
    if [ -f "$TMP/crx-src.crx" ]; then
      cp "$TMP/crx-src.crx" "$DIST/gdown-click-extension-$VERSION.crx"
    fi
  fi
fi

echo "✓ extensão $VERSION:"
ls -lh "$DIST"/gdown-click-extension-"$VERSION"* | awk '{print "  " $9 " (" $5 ")"}'
