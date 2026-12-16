#!/usr/bin/env bash
# Prepara o runtime embutido que deixa o .app autossuficiente:
#   vendor/python  → CPython standalone (python-build-standalone), sem depender do Python do macOS
#   vendor/wheels  → wheels do gdown + dependências, para instalar offline no primeiro uso
#
# Roda automaticamente pelo build-app.sh; rode na mão só para atualizar as versões:
#   PY_VERSION=3.12.16 PBS_TAG=20261208 GDOWN_VERSION=6.5.2 ./scripts/fetch-runtime.sh
set -euo pipefail
BASE="$(cd "$(dirname "$0")/.." && pwd)"
PY_VERSION="${PY_VERSION:-3.12.16}"
PBS_TAG="${PBS_TAG:-20261208}"
GDOWN_VERSION="${GDOWN_VERSION:-6.5.2}"
VENDOR="$BASE/vendor"

case "$(uname -s)" in
  Darwin) PBS_OS="apple-darwin" ;;
  Linux) PBS_OS="unknown-linux-gnu" ;;
  *) echo "sistema não suportado: $(uname -s)" >&2; exit 1 ;;
esac

case "$(uname -m)" in
  arm64|aarch64) PBS_ARCH="aarch64" ;;
  x86_64|amd64) PBS_ARCH="x86_64" ;;
  *) echo "arquitetura não suportada: $(uname -m)" >&2; exit 1 ;;
esac

mkdir -p "$VENDOR"

if [ ! -x "$VENDOR/python/bin/python3" ] || ! "$VENDOR/python/bin/python3" --version >/dev/null 2>&1; then
  echo "→ baixando CPython $PY_VERSION ($PBS_ARCH-$PBS_OS) para o bundle"
  URL="https://github.com/astral-sh/python-build-standalone/releases/download/${PBS_TAG}/cpython-${PY_VERSION}%2B${PBS_TAG}-${PBS_ARCH}-${PBS_OS}-install_only.tar.gz"
  TMP_TGZ="$(mktemp "${TMPDIR:-/tmp}/pbs.XXXXXX.tar.gz")"
  curl -fL --retry 3 --retry-delay 2 -o "$TMP_TGZ" "$URL"
  rm -rf "$VENDOR/python"
  mkdir -p "$VENDOR/python"
  tar -xzf "$TMP_TGZ" -C "$VENDOR/python" --strip-components=1
  rm -f "$TMP_TGZ"
fi
echo "✓ python: $("$VENDOR/python/bin/python3" --version 2>&1)"

# Enxuga o runtime: o app só precisa de stdlib + pip. tkinter/idle/lib2to3/pydoc_data não entram
# no bundle (economiza ~7 MB) e nada do gdown depende deles.
for extra in \
  "$VENDOR/python/lib/python"*/tkinter \
  "$VENDOR/python/lib/python"*/idlelib \
  "$VENDOR/python/lib/python"*/lib2to3 \
  "$VENDOR/python/lib/python"*/pydoc_data \
  "$VENDOR/python/lib/libtcl"*.dylib \
  "$VENDOR/python/lib/libtk"*.dylib \
  "$VENDOR/python/lib/libtcl"*.so* \
  "$VENDOR/python/lib/libtk"*.so*; do
  [ -e "$extra" ] && rm -rf "$extra"
done

if ! ls "$VENDOR/wheels/"*.whl >/dev/null 2>&1; then
  echo "→ baixando wheels do gdown $GDOWN_VERSION"
  mkdir -p "$VENDOR/wheels"
  "$VENDOR/python/bin/python3" -m pip install --quiet --upgrade pip >/dev/null 2>&1 || true
  "$VENDOR/python/bin/python3" -m pip download --quiet --only-binary=:all: \
    --dest "$VENDOR/wheels" "gdown==$GDOWN_VERSION"
fi

echo "✓ runtime pronto:"
du -sh "$VENDOR/python" "$VENDOR/wheels" | sed 's/^/  /'
ls "$VENDOR/wheels" | sed 's/^/  · /'
