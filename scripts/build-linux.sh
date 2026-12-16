#!/usr/bin/env bash
# Compila o gdown-click para Linux/Ubuntu (.deb por padrão) com gdown-click-host
# e o runtime Python + wheels embutidos para funcionamento offline.
#
# Uso:
#   ./scripts/build-linux.sh              → gera .deb em target/release/bundle/deb/
#   BUNDLES=deb,appimage ./scripts/build-linux.sh
set -euo pipefail

if [ "$(uname -s)" != "Linux" ]; then
  echo "erro: este script precisa rodar em Linux (ou use um container Ubuntu via Docker)." >&2
  exit 1
fi

export PATH="$HOME/.cargo/bin:$PATH"
BASE="$(cd "$(dirname "$0")/.." && pwd)"
BUNDLES="${BUNDLES:-deb}"

cd "$BASE"

if [ ! -d "$BASE/node_modules" ]; then
  echo "→ instalando dependências frontend (npm install)"
  npm install
fi

echo "→ compilando Native Messaging Host (gdown-click-host --release)"
cargo build --release -p gdown-click-host

# runtime embutido: CPython standalone + wheels do gdown (primeiro uso offline)
if [ ! -x "$BASE/vendor/python/bin/python3" ] || ! "$BASE/vendor/python/bin/python3" --version >/dev/null 2>&1 || ! ls "$BASE/vendor/wheels/"*.whl >/dev/null 2>&1; then
  "$BASE/scripts/fetch-runtime.sh"
fi

BUNDLE_CFG="$BASE/target/tauri.linux.bundle.json"
mkdir -p "$BASE/target"
cat > "$BUNDLE_CFG" <<'JSON'
{
  "bundle": {
    "resources": {
      "../vendor/python": "python",
      "../vendor/wheels": "wheels"
    },
    "linux": {
      "deb": {
        "files": {
          "/usr/bin/gdown-click-host": "../target/release/gdown-click-host"
        }
      }
    }
  }
}
JSON

echo "→ compilando pacote Linux ($BUNDLES)"
npm run tauri build -- --bundles "$BUNDLES" --config "$BUNDLE_CFG"

echo "✓ pacotes gerados:"
find "$BASE/target/release/bundle" -maxdepth 2 -type f \( -name "*.deb" -o -name "*.AppImage" \) | sed 's/^/  · /'
