
#!/usr/bin/env bash
set -euo pipefail

REPO="GorkiyChocolate/DevInit-CLI"
BIN_NAME="devinit"
OS="$(uname -s)"
ARCH="$(uname -m)"

fail() {
  printf 'Error: %s\n' "$*" >&2
  exit 1
}

info() {
  printf '==> %s\n' "$*"
}

in_path() {
  case ":${PATH}:" in
    *":$1:"*) return 0 ;;
    *) return 1 ;;
  esac
}

for cmd in curl tar mktemp uname install mv grep; do
  command -v "$cmd" >/dev/null 2>&1 ||
    fail "Missing required command: $cmd"
done

case "$OS" in
  Linux)
    command -v sha256sum >/dev/null 2>&1 ||
      fail "sha256sum is required."

    command -v getconf >/dev/null 2>&1 ||
      fail "getconf is required."

    getconf GNU_LIBC_VERSION >/dev/null 2>&1 ||
      fail "This release requires glibc-based Linux."

    case "$ARCH" in
      x86_64|amd64)
        ARCHIVE="devinit-linux-x64.tar.gz"
        ;;
      *)
        fail "Unsupported Linux architecture: $ARCH"
        ;;
    esac

    CHECKSUM=(sha256sum)
    MOVE_ARGS=(-fT)
    ;;

  Darwin)
    command -v shasum >/dev/null 2>&1 ||
      fail "shasum is required."

    # Prefer native ARM64 on Apple Silicon,
    # including terminals running under Rosetta.
    if [[ "$ARCH" == "x86_64" ]] &&
       [[ "$(sysctl -in sysctl.proc_translated 2>/dev/null || true)" == "1" ]]; then
      ARCH="arm64"
    fi

    case "$ARCH" in
      arm64|aarch64)
        ARCHIVE="devinit-macos-arm64.tar.gz"
        ;;
      x86_64|amd64)
        ARCHIVE="devinit-macos-x64.tar.gz"
        ;;
      *)
        fail "Unsupported macOS architecture: $ARCH"
        ;;
    esac

    CHECKSUM=(shasum -a 256)
    MOVE_ARGS=(-fh)
    ;;

  *)
    fail "Unsupported operating system: $OS"
    ;;
esac

info "Platform: $OS / $ARCH"
info "Package: $ARCHIVE"

# Prefer a user installation without administrator privileges.
# If its directory is not in PATH, use the standard system path.
if in_path "${HOME}/.local/bin"; then
  INSTALL_DIR="${HOME}/.local/bin"
  USE_SUDO=false
elif in_path "/usr/local/bin" &&
     [[ -d "/usr/local/bin" ]]; then
  INSTALL_DIR="/usr/local/bin"

  if [[ -w "$INSTALL_DIR" ]]; then
    USE_SUDO=false
  else
    USE_SUDO=true
  fi
elif [[ "$OS" == "Darwin" ]]; then
  INSTALL_DIR="${HOME}/.local/bin"
  USE_SUDO=false
else
  fail "Neither ~/.local/bin nor /usr/local/bin is available in PATH."
fi

DEST="${INSTALL_DIR}/${BIN_NAME}"

# Detect another installation that would take priority in PATH.
if command -v devinit >/dev/null 2>&1; then
  CURRENT="$(command -v devinit)"

  if [[ "$CURRENT" != "$DEST" ]]; then
    fail "Another DevInit executable takes priority: $CURRENT. \
Refusing to create a conflicting installation."
  fi
fi

# Never replace symbolic links or unrelated executables.
if [[ -L "$DEST" || -d "$DEST" ]]; then
  fail "Installation target is not a regular file: $DEST"
fi

if [[ -e "$DEST" ]]; then
  CURRENT_VERSION="$("$DEST" --version 2>/dev/null || true)"

  if [[ ! "$CURRENT_VERSION" =~ ^devinit[[:space:]][0-9] ]]; then
    fail "Existing file is not recognized as DevInit: $DEST"
  fi

  info "Existing installation: $CURRENT_VERSION"
fi

if [[ -n "${DEVINIT_VERSION:-}" ]]; then
  VERSION="$DEVINIT_VERSION"

  [[ "$VERSION" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] ||
    fail "Invalid version: $VERSION"

  BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
  EXPECTED_VERSION="${VERSION#v}"
else
  BASE_URL="https://github.com/${REPO}/releases/latest/download"
  EXPECTED_VERSION=""
fi

TMP_DIR="$(mktemp -d)"
STAGED=""

cleanup() {
  if [[ -n "$STAGED" ]]; then
    if [[ "$USE_SUDO" == true ]]; then
      sudo rm -f -- "$STAGED" || true
    else
      rm -f -- "$STAGED"
    fi
  fi

  rm -rf -- "$TMP_DIR"
}

trap cleanup EXIT

info "Downloading DevInit..."

curl -fsSL --retry 3 \
  "${BASE_URL}/${ARCHIVE}" \
  -o "${TMP_DIR}/${ARCHIVE}"

curl -fsSL --retry 3 \
  "${BASE_URL}/${ARCHIVE}.sha256" \
  -o "${TMP_DIR}/${ARCHIVE}.sha256"

info "Checking SHA-256..."

(
  cd "$TMP_DIR"
  "${CHECKSUM[@]}" -c "${ARCHIVE}.sha256"
) || fail "SHA-256 verification failed."

info "Extracting DevInit..."

# Extract the executable to a known path rather than
# unpacking arbitrary archive paths into the filesystem.
tar -xOzf "${TMP_DIR}/${ARCHIVE}" devinit \
  > "${TMP_DIR}/devinit" ||
  fail "Cannot extract DevInit executable."

chmod 700 "${TMP_DIR}/devinit"

info "Verifying executable..."

DOWNLOADED_VERSION="$(
  "${TMP_DIR}/devinit" --version 2>/dev/null
)" || fail "Downloaded binary cannot execute."

[[ "$DOWNLOADED_VERSION" =~ ^devinit[[:space:]][0-9] ]] ||
  fail "Downloaded executable is not recognized as DevInit."

if [[ -n "$EXPECTED_VERSION" ]]; then
  [[ "$DOWNLOADED_VERSION" == "devinit $EXPECTED_VERSION" ]] ||
    fail "Version mismatch: expected $EXPECTED_VERSION, \
got $DOWNLOADED_VERSION"
fi

info "Downloaded: $DOWNLOADED_VERSION"

if [[ "$USE_SUDO" == false ]]; then
  mkdir -p -- "$INSTALL_DIR"

  [[ -w "$INSTALL_DIR" ]] ||
    fail "Cannot write to $INSTALL_DIR"

  STAGED="$(mktemp "${INSTALL_DIR}/.devinit-install.XXXXXXXX")"

  install -m 0755 "${TMP_DIR}/devinit" "$STAGED"

  "$STAGED" --version >/dev/null ||
    fail "Staged executable failed verification."

  [[ ! -L "$DEST" && ! -d "$DEST" ]] ||
    fail "Unsafe installation destination: $DEST"

  mv "${MOVE_ARGS[@]}" -- "$STAGED" "$DEST"
else
  command -v sudo >/dev/null 2>&1 ||
    fail "sudo is required for system installation."

  sudo test -d "$INSTALL_DIR" ||
    fail "System installation directory does not exist."

  STAGED="$(
    sudo mktemp "${INSTALL_DIR}/.devinit-install.XXXXXXXX"
  )"

  sudo install -m 0755 "${TMP_DIR}/devinit" "$STAGED"

  "$STAGED" --version >/dev/null ||
    fail "Staged executable failed verification."

  [[ ! -L "$DEST" && ! -d "$DEST" ]] ||
    fail "Unsafe installation destination: $DEST"

  sudo mv "${MOVE_ARGS[@]}" -- "$STAGED" "$DEST"
fi

STAGED=""

info "DevInit installed successfully."

"$DEST" --version

info "Installation path: $DEST"


if ! in_path "$INSTALL_DIR"; then
  info "Installation directory is not in PATH."
  printf 'Add this line to your shell profile:\n'
  printf 'export PATH="$HOME/.local/bin:$PATH"\n'
fi
