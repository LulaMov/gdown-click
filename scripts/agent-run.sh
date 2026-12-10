#!/usr/bin/env bash
# agent-run.sh — roda o continue-download.sh e avisa quando terminar.
# É o que os agentes do launchd chamam (ver scripts/download-agent.sh).
# SEM popup do macOS: o aviso vai para DENTRO da janela do gdown-click
# (POST /api/notice). Se o app estiver fechado, fica só o log.
set -uo pipefail
BASE="$(cd "$(dirname "$0")/.." && pwd)"
URL="${1:?url}"; DEST="${2:?destino}"; TRIES="${3:-500}"
CONFIG_DIR="${GDOWN_CLICK_HOME:-$HOME/.config/gdown-click}"

notify() {  # $1 mensagem, $2 (opcional) "err" p/ marcar como erro
  local port
  port="$(python3 -c "import json,sys;print(json.load(open('$CONFIG_DIR/config.json')).get('port') or 8765)" 2>/dev/null || echo 8765)"
  python3 - "$port" "$1" "${2:-}" <<'PY' >/dev/null 2>&1 || true
import json, sys, time, urllib.request
port, text, err = sys.argv[1], sys.argv[2], sys.argv[3]
body = json.dumps({"text": text, "error": err == "err"}).encode()
req = urllib.request.Request("http://127.0.0.1:%s/api/notice" % port, data=body,
                             headers={"Content-Type": "application/json"})
for _ in range(3):
    try:
        urllib.request.urlopen(req, timeout=3).read()
        break
    except Exception:
        time.sleep(0.5)
PY
}

"$BASE/scripts/continue-download.sh" "$URL" "$DEST" "$TRIES"
rc=$?

nome="$(basename "$DEST")"
if [ "$rc" -eq 0 ]; then
  arqs=$(find "$DEST" -type f ! -name '._*' ! -name '*.part' 2>/dev/null | wc -l | tr -d ' ')
  tam=$(du -sh "$DEST" 2>/dev/null | cut -f1)
  restantes=$(find "$DEST" -name '*.part' 2>/dev/null | wc -l | tr -d ' ')
  notify "Download concluído: $nome — $arqs arquivos, $tam"
  echo "CONCLUIDO $nome arquivos=$arqs tamanho=$tam partes_pendentes=$restantes"
else
  notify "Download incompleto: $nome — veja os logs em $CONFIG_DIR/logs" err
  echo "INCOMPLETO $nome (exit $rc)"
fi
exit "$rc"
