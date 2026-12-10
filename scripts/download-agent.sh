#!/usr/bin/env bash
# download-agent.sh — roda (e mantém) um download do Drive como agente do launchd,
# totalmente independente da sessão que o criou.
#
#   ./download-agent.sh start "<url>" "<destino>"   # cria/ativa o agente
#   ./download-agent.sh status "<destino>"          # mostra o estado
#   ./download-agent.sh stop   "<destino>"          # para (mantém o que já baixou)
#   ./download-agent.sh remove "<destino>"          # para e apaga o agente
#
# O agente: roda scripts/continue-download.sh com caffeinate (o Mac não dorme),
# sobrevive a fechar o terminal, e volta a rodar no login se tiver falhado.
set -uo pipefail
BASE="$(cd "$(dirname "$0")/.." && pwd)"
ACTION="${1:?use: start|status|stop|remove}"
DEST="${3:-$2}"
[ -n "${DEST:-}" ] || { echo "informe o destino" >&2; exit 1; }
SLUG="$(basename "$DEST" | tr ' /' '__')"
LABEL="com.lulamov.gdown-download.${SLUG}"
PLIST="$HOME/Library/LaunchAgents/${LABEL}.plist"
UID_N="$(id -u)"

case "$ACTION" in
  start)
    URL="${2:?informe a url}"
    LOGDIR="$HOME/.config/gdown-click/logs"; mkdir -p "$LOGDIR"
    RUNLOG="$LOGDIR/agent-${SLUG}.log"
    cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/bin/caffeinate</string>
    <string>-i</string>
    <string>/bin/bash</string>
    <string>$BASE/scripts/agent-run.sh</string>
    <string>$URL</string>
    <string>$DEST</string>
    <string>500</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>StandardOutPath</key><string>$RUNLOG</string>
  <key>StandardErrorPath</key><string>$RUNLOG</string>
  <key>ProcessType</key><string>Background</string>
</dict>
</plist>
EOF
    launchctl bootout "gui/$UID_N/$LABEL" 2>/dev/null || true
    if launchctl bootstrap "gui/$UID_N" "$PLIST"; then
      echo "agente ativo: $LABEL"
      echo "download: $URL"
      echo "destino:  $DEST"
      echo "log:      $RUNLOG  (o log detalhado fica em logs/manual-*.log)"
      echo "acompanhe: gdown-click watch -f"
    else
      echo "falhou ao ativar; rode: launchctl bootstrap gui/$UID_N \"$PLIST\"" >&2
      exit 1
    fi
    ;;
  status)
    launchctl list | grep -F "$LABEL" || echo "agente não está carregado ($LABEL)"
    [ -f "$PLIST" ] && echo "plist: $PLIST"
    ;;
  stop)
    launchctl bootout "gui/$UID_N/$LABEL" 2>/dev/null && echo "agente parado: $LABEL" || echo "agente não estava rodando"
    ;;
  remove)
    launchctl bootout "gui/$UID_N/$LABEL" 2>/dev/null || true
    rm -f "$PLIST"
    echo "agente removido: $LABEL"
    ;;
  *)
    echo "use: start|status|stop|remove" >&2; exit 2;;
esac
