#!/usr/bin/env bash
# continue-download.sh — continua (ou faz) o download de uma pasta do Drive com gdown,
# em loop, sobrevivendo a: queda de rede, bloqueio temporário de listagem e cookies velhos.
#
# Uso: ./continue-download.sh <url-drive> <destino> [tentativas]
#
# - `-O <destino>` SEM barra final: se o destino já é a pasta do Drive (mesmo nome),
#   baixa direto nele e pula o que já existe (sem criar pasta dentro de pasta).
# - cookies: usa o arquivo do app, mas copia os cookies frescos do navegador a cada
#   tentativa (`--cookies-from-browser`), que é o que destrava a listagem quando
#   a sessão salva envelhece.
# - log: ~/.config/gdown-click/logs/manual-<destino>-<data>.log
set -uo pipefail
URL="${1:?informe a url do drive}"
DEST="${2:?informe a pasta de destino}"
TRIES="${3:-40}"
BROWSER="${GDOWN_CLICK_BROWSER:-brave}"
# gdown 6.x só reconhece pasta em /drive/folders/<id>: o /u/<n>/ do link
# multi-conta do navegador faz ele tratar a pasta como arquivo e baixar o HTML.
URL="$(printf '%s' "$URL" | sed -E 's#(drive\.google\.com)/drive/u/[0-9]+/#\1/drive/#')"
FOLDER_FLAG=()
case "$URL" in *"/folders/"*) FOLDER_FLAG=(--folder);; esac
GD="${GDOWN_CLICK_GDOWN:-$HOME/.local/share/gdown-click/venv/bin/gdown}"
[ -x "$GD" ] || GD="$(command -v gdown)"
LOGDIR="$HOME/.config/gdown-click/logs"
CKDIR="$HOME/.config/gdown-click/cookies"
mkdir -p "$DEST" "$LOGDIR" "$CKDIR"
SLUG="$(basename "$DEST" | tr ' /' '__')"
LOG="$LOGDIR/manual-${SLUG}-$(date +%Y%m%d-%H%M%S).log"
CK="$CKDIR/${SLUG}.txt"

# Cookie: usa o arquivo do app (ou o compartilhado) e só tenta copiar do navegador
# quando pedido — dentro do launchd o macOS bloqueia a leitura da pasta do Brave.
if [ ! -f "$CK" ]; then
  for cand in "$CKDIR/_shared.txt" "$CKDIR/779047da2d.txt"; do
    [ -f "$cand" ] && cp "$cand" "$CK" && break
  done
fi
# arquivo do job velho e _shared.txt mais novo (regravado por 'gdown-click cookies'):
# o cookie de sessão expira e a listagem volta vazia, então preferimos o mais novo.
if [ -f "$CK" ] && [ -f "$CKDIR/_shared.txt" ] && [ "$CK" -ot "$CKDIR/_shared.txt" ]; then
  cp "$CKDIR/_shared.txt" "$CK"
fi
COOKIE_ARGS=(--cookies "$CK")
if [ "${GDOWN_USE_BROWSER_COOKIES:-0}" = "1" ]; then
  COOKIE_ARGS+=(--cookies-from-browser "$BROWSER")
fi
if [ ! -f "$CK" ]; then
  echo "aviso: sem arquivo de cookies ($CK) — links privados podem falhar." | tee -a "$LOG"
  echo "       rode 'gdown-click cookies' (fora do launchd) para gerar." | tee -a "$LOG"
fi

echo "url:    $URL" | tee -a "$LOG"
echo "destino: $DEST" | tee -a "$LOG"
echo "gdown:  $GD" | tee -a "$LOG"
echo "log:    $LOG" | tee -a "$LOG"

for i in $(seq 1 "$TRIES"); do
  BEFORE=$(wc -c < "$LOG" 2>/dev/null || echo 0)
  echo "=== TENTATIVA $i — $(date '+%Y-%m-%d %H:%M:%S') ===" >> "$LOG"
  "$GD" "$URL" --continue --retries 3 --timeout 120 -O "$DEST" \
        "${COOKIE_ARGS[@]}" >> "$LOG" 2>&1
  rc=$?
  NOVO=$(tail -c "+$((BEFORE + 1))" "$LOG" | tr '\r' '\n' \
         | grep -cE '^(Processing file|Skipping already downloaded file)' || true)
  if [ "$rc" -eq 0 ] && [ "${NOVO:-0}" -gt 0 ]; then
    echo "=== CONCLUÍDO na tentativa $i (arquivos processados: $NOVO) ===" >> "$LOG"
    echo "CONCLUIDO rc=0 processados=$NOVO"
    exit 0
  fi
  if [ "$rc" -eq 0 ]; then
    # listagem vazia quase sempre é cookie velho: se existe um arquivo mais novo
    # (o _shared.txt, regravado por 'gdown-click cookies'), usa ele e tenta já.
    SHARED_CK="$CKDIR/_shared.txt"
    if [ -f "$SHARED_CK" ] && [ "$SHARED_CK" -nt "$CK" ]; then
      cp "$SHARED_CK" "$CK"
      echo "=== listagem vazia — copiei cookies mais novos de $SHARED_CK" | tee -a "$LOG"
      continue
    fi
    echo "=== listagem vazia (cookies velhos ou bloqueio do Drive) — aguardando 180s; rode 'gdown-click cookies' se persistir ===" | tee -a "$LOG"
    sleep 180
  else
    echo "=== falhou (rc=$rc) — aguardando 30s ===" >> "$LOG"
    sleep 30
  fi
done
echo "=== FIM: $TRIES tentativas sem concluir ===" >> "$LOG"
echo "INCOMPLETO url=$URL log=$LOG"
exit 1
