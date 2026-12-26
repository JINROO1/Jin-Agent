#!/usr/bin/env bash
set -euo pipefail

# Jin Agent direct installer from GitHub Releases
# Usage:
#   JIN_REPO="usuario/jin-agent" bash install.sh
#   curl -fsSL https://raw.githubusercontent.com/<TU_USUARIO>/<TU_REPO>/main/install.sh | JIN_REPO="<TU_USUARIO>/<TU_REPO>" bash

JIN_REPO="${JIN_REPO:-<TU_USUARIO>/<TU_REPO>}"
JIN_VERSION="${JIN_VERSION:-latest}"
JIN_INSTALL_DIR="${JIN_INSTALL_DIR:-$HOME/.local/bin}"
JIN_LIBC="${JIN_LIBC:-musl}"

while [ $# -gt 0 ]; do
  case "$1" in
    --repo)
      JIN_REPO="${2:?missing value for --repo}"
      shift 2
      ;;
    --version)
      JIN_VERSION="${2:?missing value for --version}"
      shift 2
      ;;
    --dir)
      JIN_INSTALL_DIR="${2:?missing value for --dir}"
      shift 2
      ;;
    -h|--help)
      cat <<'EOF'
Jin Agent installer

Environment variables or flags:
  JIN_REPO / --repo <owner/repo>       GitHub repository (e.g. myuser/jin-agent)
  JIN_VERSION / --version <tag|latest> Release tag (e.g. v0.91.0) or "latest"
  JIN_INSTALL_DIR / --dir <path>       Target bin directory (default: ~/.local/bin)
  JIN_LIBC=musl|gnu                    Linux x86_64 libc variant (default: musl)
EOF
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 1
      ;;
  esac
done

if [[ "$JIN_REPO" == *"<TU_USUARIO>"* || "$JIN_REPO" != */* ]]; then
  echo "Error: especifica tu repositorio de GitHub usando JIN_REPO=\"tu_usuario/tu_repo\" o --repo tu_usuario/tu_repo" >&2
  exit 1
fi

need_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Error: comando requerido no encontrado: $1" >&2
    exit 1
  fi
}

need_cmd curl
need_cmd tar

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Linux)
    case "$ARCH" in
      x86_64|amd64)
        if [ "$JIN_LIBC" = "gnu" ]; then
          TARGET="x86_64-unknown-linux-gnu"
        else
          TARGET="x86_64-unknown-linux-musl"
        fi
        ;;
      aarch64|arm64)
        TARGET="aarch64-unknown-linux-gnu"
        ;;
      *)
        echo "Arquitectura Linux no soportada: $ARCH" >&2
        exit 1
        ;;
    esac
    ;;
  Darwin)
    case "$ARCH" in
      x86_64)
        TARGET="x86_64-apple-darwin"
        ;;
      arm64|aarch64)
        TARGET="aarch64-apple-darwin"
        ;;
      *)
        echo "Arquitectura macOS no soportada: $ARCH" >&2
        exit 1
        ;;
    esac
    ;;
  *)
    echo "Sistema operativo no soportado por install.sh ($OS). En Windows usa install.ps1." >&2
    exit 1
    ;;
esac

if [ "$JIN_VERSION" = "latest" ]; then
  API_URL="https://api.github.com/repos/${JIN_REPO}/releases/latest"
  TAG="$(curl -fsSL "$API_URL" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)"
  if [ -z "$TAG" ]; then
    echo "Error: no se pudo resolver el último release de https://github.com/${JIN_REPO}/releases" >&2
    exit 1
  fi
else
  TAG="$JIN_VERSION"
fi

ARCHIVE="jin-${TAG}-${TARGET}.tar.gz"
BASE_URL="https://github.com/${JIN_REPO}/releases/download/${TAG}"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Descargando Jin Agent ${TAG} (${TARGET}) desde ${JIN_REPO}..."
curl -fL --progress-bar "${BASE_URL}/${ARCHIVE}" -o "${TMP_DIR}/${ARCHIVE}"

if curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "${TMP_DIR}/SHA256SUMS.txt"; then
  EXPECTED="$(grep " ${ARCHIVE}\$" "${TMP_DIR}/SHA256SUMS.txt" | awk '{print $1}' | head -n1 || true)"
  if [ -n "$EXPECTED" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL="$(sha256sum "${TMP_DIR}/${ARCHIVE}" | awk '{print $1}')"
    elif command -v shasum >/dev/null 2>&1; then
      ACTUAL="$(shasum -a 256 "${TMP_DIR}/${ARCHIVE}" | awk '{print $1}')"
    else
      ACTUAL=""
    fi
    if [ -n "$ACTUAL" ] && [ "$EXPECTED" != "$ACTUAL" ]; then
      echo "Error: verificación SHA-256 fallida para ${ARCHIVE}" >&2
      exit 1
    fi
    echo "SHA-256 verificado correctamente."
  fi
fi

mkdir -p "${TMP_DIR}/extract" "${JIN_INSTALL_DIR}"
tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "${TMP_DIR}/extract"
install -m 0755 "${TMP_DIR}/extract/jin" "${JIN_INSTALL_DIR}/jin"

echo "Jin Agent instalado en ${JIN_INSTALL_DIR}/jin"
if ! echo ":$PATH:" | grep -q ":${JIN_INSTALL_DIR}:"; then
  echo "Añade ${JIN_INSTALL_DIR} a tu PATH:"
  echo "  export PATH=\"${JIN_INSTALL_DIR}:\$PATH\""
fi

"${JIN_INSTALL_DIR}/jin" --version
