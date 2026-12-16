#!/usr/bin/env bash
# Instala/atualiza o gdown-click no Ubuntu/Debian:
#   1. instala dependências de sistema (build/runtime) se necessário
#   2. compila o .deb (com gdown-click-host + runtime Python embutidos) e instala via apt
#   3. cria config padrão (preservando config existente)
#   4. registra o Native Messaging Host no Brave, Google Chrome e Chromium
set -euo pipefail

if [ "$(uname -s)" != "Linux" ]; then
  echo "erro: install-ubuntu.sh deve ser executado no Ubuntu/Debian Linux." >&2
  exit 1
fi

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

CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/gdown-click"
CONFIG="$CONFIG_DIR/config.json"
HOST_BIN="/usr/bin/gdown-click-host"

chmod +x "$BASE/install-ubuntu.sh" "$BASE/scripts/build-linux.sh" "$BASE/scripts/fetch-runtime.sh"

# 1. Dependências de build/runtime no Ubuntu
if command -v apt-get >/dev/null 2>&1; then
  echo "→ verificando dependências do Ubuntu (pode pedir senha sudo)"
  sudo apt-get update -qq
  sudo apt-get install -y \
    build-essential \
    ca-certificates \
    curl \
    file \
    libayatana-appindicator3-dev \
    libgtk-3-dev \
    libnotify-bin \
    librsvg2-dev \
    libssl-dev \
    libwebkit2gtk-4.1-dev \
    patchelf \
    pkg-config \
    python3
fi

# 1b. Rust (rustup) se não estiver instalado
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if ! command -v cargo >/dev/null 2>&1; then
  echo "→ instalando Rust (rustup)"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  . "$HOME/.cargo/env"
fi

# 1c. Node.js 18+ e npm (Vite 6 requer Node >= 18)
NODE_MAJOR=0
if command -v node >/dev/null 2>&1; then
  NODE_MAJOR="$(node -v | sed 's/^v\([0-9]*\).*/\1/')"
fi
if [ "${NODE_MAJOR:-0}" -lt 18 ] || ! command -v npm >/dev/null 2>&1; then
  echo "→ instalando Node.js 22 LTS (via NodeSource)"
  curl -fsSL https://deb.nodesource.com/setup_22.x | sudo -E bash -
  sudo apt-get install -y nodejs
fi

# 2. Compila e instala o .deb
"$BASE/scripts/build-linux.sh"
DEB_PKG="$(ls -t "$BASE/target/release/bundle/deb/"*.deb | head -n 1)"
if [ -z "$DEB_PKG" ] || [ ! -f "$DEB_PKG" ]; then
  echo "erro: pacote .deb não encontrado." >&2
  exit 1
fi

echo "→ instalando $DEB_PKG"
sudo apt-get install -y "$DEB_PKG"

# 3. Config padrão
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

# 4. Registra o Native Messaging Host (Brave, Chrome, Chromium, Chromium Snap)
XDG_CFG="${XDG_CONFIG_HOME:-$HOME/.config}"
for dir in \
  "$XDG_CFG/BraveSoftware/Brave-Browser/NativeMessagingHosts" \
  "$XDG_CFG/google-chrome/NativeMessagingHosts" \
  "$XDG_CFG/chromium/NativeMessagingHosts" \
  "$HOME/snap/chromium/common/chromium/NativeMessagingHosts"; do
  parent="$(dirname "$dir")"
  if [ -d "$parent" ]; then
    mkdir -p "$dir"
    cat > "$dir/com.lulamov.gdownhost.json" <<EOF
{
  "name": "com.lulamov.gdownhost",
  "description": "gdown-click: recebe link + cookies do Drive e entrega ao app",
  "path": "$HOST_BIN",
  "type": "stdio",
  "allowed_origins": ["chrome-extension://$EXT_ID/"]
}
EOF
    echo "✓ host registrado em $dir/com.lulamov.gdownhost.json"
  fi
done

echo
echo "Extensão ID : chrome-extension://$EXT_ID/"
echo "Binário     : /usr/bin/gdown-click"
echo "Host Rust   : $HOST_BIN"
echo "Config      : $CONFIG"
echo
echo "Para abrir:  gdown-click   (ou pelo menu de aplicativos do Ubuntu)"
