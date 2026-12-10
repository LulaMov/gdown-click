#!/usr/bin/env bash
# Compila o gdown-click.app (Tauri v2 + Rust) e embute o gdown-click-host dentro do bundle.
#   ./scripts/build-app.sh            → compila e instala em ~/Applications/gdown-click.app
#   APP_DIR=/caminho/gdown-click.app ./scripts/build-app.sh
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
BASE="$(cd "$(dirname "$0")/.." && pwd)"
APP="${APP_DIR:-$HOME/Applications/gdown-click.app}"
VERSION="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$BASE/src-tauri/tauri.conf.json")"

cd "$BASE"

if [ ! -d "$BASE/node_modules" ]; then
  echo "→ instalando dependências frontend (npm install)"
  npm install
fi

echo "→ compilando Native Messaging Host (gdown-click-host --release)"
cargo build --release -p gdown-click-host

# runtime embutido: CPython standalone + wheels do gdown (primeiro uso offline)
if [ ! -x "$BASE/vendor/python/bin/python3" ] || ! ls "$BASE/vendor/wheels/"*.whl >/dev/null 2>&1; then
  "$BASE/scripts/fetch-runtime.sh"
fi

echo "→ compilando gdown-click.app (tauri build)"
npm run tauri build -- --bundles app

BUILT_APP="$BASE/target/release/bundle/macos/gdown-click.app"
HOST_BIN="$BASE/target/release/gdown-click-host"

if [ ! -d "$BUILT_APP" ]; then
  echo "erro: bundle não encontrado em $BUILT_APP" >&2
  exit 1
fi

echo "→ montando bundle final em $APP"
mkdir -p "$(dirname "$APP")"
rm -rf "$APP"
cp -R "$BUILT_APP" "$APP"
cp "$HOST_BIN" "$APP/Contents/MacOS/gdown-click-host"
chmod +x "$APP/Contents/MacOS/gdown-click" "$APP/Contents/MacOS/gdown-click-host"

# runtime embutido: o app cria o venv do gdown sozinho no primeiro uso
mkdir -p "$APP/Contents/Resources/wheels"
rm -rf "$APP/Contents/Resources/python"
cp -R "$BASE/vendor/python" "$APP/Contents/Resources/python"
cp "$BASE/vendor/wheels/"*.whl "$APP/Contents/Resources/wheels/"
echo "→ runtime embutido: $(du -sh "$APP/Contents/Resources/python" | cut -f1) de Python + $(ls "$APP/Contents/Resources/wheels" | wc -l | tr -d ' ') wheels"

# assinatura ad-hoc para o Gatekeeper/macOS aceitar o bundle com o binário auxiliar embutido
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP" 2>/dev/null || true
touch "$APP"

echo "✓ pronto: $APP (v$VERSION)"
