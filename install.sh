#!/usr/bin/env bash
# Instala/atualiza o gdown-click v3 (Tauri v2 + Rust):
#   1. checa o venv do gdown (o .app provisiona sozinho no primeiro uso — runtime embutido)
#   2. config padrão (preservando config existente) + remove LaunchAgent legado
#   3. compila e instala ~/Applications/gdown-click.app (com gdown-click-host + runtime embutidos)
#   4. registra o Native Messaging Host em Rust no Brave e Google Chrome
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
BASE="$(cd "$(dirname "$0")" && pwd)"

if [ -n "${GDOWN_CLICK_EXTENSION_ID:-}" ]; then
  EXT_ID="$GDOWN_CLICK_EXTENSION_ID"
else
  EXT_ID="$(python3 - "$BASE/extension/manifest.json" <<'PY'
import base64, hashlib, json, sys
key = json.load(open(sys.argv[1]))["key"]
h = hashlib.sha256(base64.b64decode(key)).hexdigest()[:32]
print("".join(chr(ord("a") + int(c, 16)) for c in h))
PY
)"
fi

NMH_DIR="$HOME/Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts"
CHROME_NMH="$HOME/Library/Application Support/Google/Chrome/NativeMessagingHosts"
CONFIG_DIR="$HOME/.config/gdown-click"
CONFIG="$CONFIG_DIR/config.json"
VENV="$HOME/.local/share/gdown-click/venv"
APP="${APP_DIR:-/Applications/gdown-click.app}"
HOST_BIN="$APP/Contents/MacOS/gdown-click-host"

chmod +x "$BASE/install.sh" "$BASE/scripts/build-app.sh" "$BASE/scripts/build-dmg.sh" "$BASE/scripts/build-extension.sh"

# 1. venv do gdown: quem cria agora é o próprio .app (runtime Python embutido no bundle).
#    Aqui só reportamos o estado — se faltar, o app provisiona sozinho no primeiro uso.
if [ -x "$VENV/bin/gdown" ]; then
  echo "✓ gdown: $("$VENV/bin/gdown" --version 2>/dev/null | tail -1)"
else
  echo "• venv do gdown ausente — o app cria sozinho (offline, runtime embutido) na primeira execução"
fi

# 2. config padrão + limpeza de artefatos antigos
mkdir -p "$CONFIG_DIR" "$CONFIG_DIR/logs" "$CONFIG_DIR/cookies"
if [ ! -f "$CONFIG" ]; then
  cat > "$CONFIG" <<EOF
{
  "destination": "$HOME/Downloads",
  "tries": 8,
  "wait_secs": 10,
  "timeout": 120,
  "port": 8765,
  "gdown_path": "",
  "recent": [],
  "focus_on_request": true,
  "auto_resume": true,
  "cookies_from_browser": "brave"
}
EOF
fi

# Remove symlink do CLI legado caso aponte para este repositório
if [ -L "$HOME/bin/gdown-click" ]; then
  rm -f "$HOME/bin/gdown-click"
fi

# 3. compila e instala o app Tauri + host Rust
if [ -e "$APP" ]; then
  read -r -p "Já existe um app em $APP. Substituir? [s/N] " reply
  case "$reply" in
    [sSyY]|[sS][iI][mM]|[yY][eE][sS]) ;;
    *)
      echo "Instalação cancelada."
      exit 0
      ;;
  esac
fi
APP_DIR="$APP" "$BASE/scripts/build-app.sh"

# 4. registra o Native Messaging Host (Brave + Chrome) apontando para o binário Rust dentro do .app
mkdir -p "$NMH_DIR" "$CHROME_NMH"
for dir in "$NMH_DIR" "$CHROME_NMH"; do
  cat > "$dir/com.lulamov.gdownhost.json" <<EOF
{
  "name": "com.lulamov.gdownhost",
  "description": "gdown-click: recebe link + cookies do Drive e entrega ao app",
  "path": "$HOST_BIN",
  "type": "stdio",
  "allowed_origins": ["chrome-extension://$EXT_ID/"]
}
EOF
done

echo
echo "Extensão ID : chrome-extension://$EXT_ID/"
echo "App         : $APP"
echo "Host Rust   : $HOST_BIN"
echo "Manifest    : $NMH_DIR/com.lulamov.gdownhost.json"
echo "Config      : $CONFIG"
echo
echo "Para abrir:  open -a \"$APP\"   (ou duplo clique / arraste pro Dock)"
