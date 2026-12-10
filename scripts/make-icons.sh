#!/usr/bin/env bash
# make-icons.sh — gera o ícone do gdown-click (extensão + app) sem dependências
# além do ImageMagick e do iconutil do macOS.
#
#   ./scripts/make-icons.sh
#
# Gera: extension/icon{16,32,48,128,256}.png, docs/icon.png,
#       app/static/favicon.png e docs/gdown-click.icns
set -euo pipefail
BASE="$(cd "$(dirname "$0")/.." && pwd)"
MAGICK="${MAGICK:-magick}"
command -v "$MAGICK" >/dev/null || { echo "ImageMagick (magick) não encontrado" >&2; exit 1; }
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT

# 1. fundo: azul Google chapado (sem gradiente)
"$MAGICK" -size 1024x1024 xc:'#1a73e8' "$TMP/bg2.png"

# 2. seta de download (haste + ponta num só path, com cantos arredondados) e a base
"$MAGICK" "$TMP/bg2.png" \
  -fill white -stroke white -strokewidth 40 -draw "stroke-linejoin round path 'M 460,210 H 564 V 500 H 704 L 512,692 L 320,500 H 460 Z'" \
  -strokewidth 112 -draw "stroke-linecap round line 296,792 728,792" \
  "$TMP/icon-square.png"

# 3. cantos arredondados (squircle) via máscara
"$MAGICK" -size 1024x1024 xc:none -fill white \
  -draw "roundrectangle 0,0 1023,1023 232,232" "$TMP/mask.png"
"$MAGICK" "$TMP/icon-square.png" "$TMP/mask.png" -alpha off \
  -compose CopyOpacity -composite "$TMP/icon.png"

# 4. tamanhos da extensão
for s in 16 32 48 128 256; do
  "$MAGICK" "$TMP/icon.png" -filter Lanczos -resize ${s}x${s} "$BASE/extension/icon${s}.png"
done
"$MAGICK" "$TMP/icon.png" -filter Lanczos -resize 512x512 "$BASE/docs/icon.png"
"$MAGICK" "$TMP/icon.png" -filter Lanczos -resize 512x512 "$BASE/app/static/favicon.png"

# 5. .icns para o app (~/Applications/gdown-click.app)
if command -v iconutil >/dev/null; then
  SET="$TMP/gdown-click.iconset"; mkdir -p "$SET"
  for s in 16 32 128 256 512; do
    "$MAGICK" "$TMP/icon.png" -filter Lanczos -resize ${s}x${s} "$SET/icon_${s}x${s}.png"
    d=$((s * 2)); [ "$d" -le 1024 ] && \
      "$MAGICK" "$TMP/icon.png" -filter Lanczos -resize ${d}x${d} "$SET/icon_${s}x${s}@2x.png"
  done
  iconutil -c icns "$SET" -o "$BASE/docs/gdown-click.icns"
fi

echo "ícones: $(ls "$BASE"/extension/icon*.png | tr '\n' ' ')"
echo "app:    $BASE/docs/gdown-click.icns"
