#!/usr/bin/env bash
# Installs or updates the Claude app. Anthropic only publishes it for Debian and Ubuntu,
# so this takes their package, checks their signature and turns it into an Arch one.
#
#   build.sh              build and install the newest version, if it is not there yet
#   build.sh --only-build DIR   leave the package in DIR without installing it
set -euo pipefail
here="$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")"
base="${CLAUDE_REPO:-https://downloads.claude.ai/claude-desktop}"
# Published at https://code.claude.com/docs/en/desktop-linux.md
fingerprint="${CLAUDE_FINGERPRINT:-31DDDE24DDFAB679F42D7BD2BAA929FF1A7ECACE}"
index=main/binary-amd64/Packages

fail() { echo "claude-desktop: $*" >&2; exit 1; }
get() { curl -fsSL --retry 3 --max-time 600 -o "$2" "$1" || fail "cannot download $1"; }

work="$(mktemp -d)"
export GNUPGHOME="$work/gnupg"
trap 'gpgconf --kill all 2>/dev/null || true; rm -rf "$work"' EXIT
mkdir -m 700 "$GNUPGHOME"

# 1. The key is the one Anthropic publishes, and it signs the list of files.
get "$base/key.asc" "$work/key.asc"
gpg --quiet --batch --import "$work/key.asc" 2>/dev/null || fail "the key cannot be read"
# Not InRelease, which has both in one file: on 2026-12-26 its signature was broken.
get "$base/apt/stable/dists/stable/Release" "$work/Release"
get "$base/apt/stable/dists/stable/Release.gpg" "$work/Release.gpg"
gpg --batch --status-fd 3 --verify "$work/Release.gpg" "$work/Release" 3>"$work/status" 2>/dev/null || fail "the signature is not valid"
# The last field is the main key, also when a subkey signs.
awk -v f="$fingerprint" '$2 == "VALIDSIG" && $NF == f { ok = 1 } END { exit !ok }' "$work/status" || fail "the signature is not Anthropic's"

# 2. The list of files says what the list of packages must be, and that one, the .deb.
sum="$(awk -v f="$index" '/^[^ ]/ { on = ($1 == "SHA256:") } on && $3 == f { print $1; exit }' "$work/Release")"
[[ "$sum" =~ ^[0-9a-f]{64}$ ]] || fail "the list of packages is not in the signed file"
get "$base/apt/stable/dists/stable/$index" "$work/Packages"
echo "$sum  $work/Packages" | sha256sum --check --quiet >/dev/null 2>&1 || fail "the list of packages does not match its signature"
newest="$(awk 'BEGIN { RS = ""; FS = "\n" } {
    p = v = f = s = ""
    for (i = 1; i <= NF; i++) {
      if ($i ~ /^Package: /) p = substr($i, 10)
      if ($i ~ /^Version: /) v = substr($i, 10)
      if ($i ~ /^Filename: /) f = substr($i, 11)
      if ($i ~ /^SHA256: /) s = substr($i, 9)
    }
    if (p == "claude-desktop") print v, f, s
  }' "$work/Packages" | sort -V | tail -n1)"
read -r CLAUDE_VERSION file CLAUDE_SHA256 <<<"$newest" || true
[[ "${CLAUDE_VERSION:-}" =~ ^[0-9][0-9A-Za-z.+~-]*$ ]] || fail "I do not understand the version \"${CLAUDE_VERSION:-}\""
[[ "${file:-}" =~ ^pool/[A-Za-z0-9._+~/-]+\.deb$ && "$file" != *..* ]] || fail "I do not understand the address of the package"
[[ "${CLAUDE_SHA256:-}" =~ ^[0-9a-f]{64}$ ]] || fail "the package has no checksum"
CLAUDE_DEB="$base/apt/stable/$file"
export CLAUDE_VERSION CLAUDE_SHA256 CLAUDE_DEB

installed="$(pacman -Q claude-desktop 2>/dev/null | cut -d' ' -f2 || true)"
if [[ "${1:-}" != --only-build && "$installed" == "${CLAUDE_VERSION//-/_}-1" ]]; then
  echo "Claude $CLAUDE_VERSION is already installed."
  exit 0
fi

# 3. makepkg checks the .deb against that sum and builds the package.
mkdir "$work/package"
cp "$here/PKGBUILD" "$work/package/"
cd "$work/package"
if [[ "${1:-}" == --only-build ]]; then
  PKGDEST="$(realpath "$2")" makepkg --nodeps --noconfirm
else
  PKGDEST="$work/package" makepkg --syncdeps --install --needed --noconfirm
fi
echo "Claude $CLAUDE_VERSION"
