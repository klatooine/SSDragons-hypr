#!/usr/bin/env bash
# What Settings, Startup does, as root, through pkexec (system/com.ssdragons.drg.policy).
#   boot-image.sh set picture|logo <FILE.png   fills the screen, or takes the place of the logo
#   boot-image.sh set default                  the logo of drg again
# The picture goes beside the logo, never over it: drg.script falls back to it. If the startup
# files cannot be made, the picture there was before comes back.
# It ends with 3 if there is no boot screen of drg, 4 if there is no room, 1 if it went wrong.
set -euo pipefail
export PATH=/usr/local/sbin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C.UTF-8
ROOT="${DRG_ROOT:-}"
THEME="$ROOT/usr/share/plymouth/themes/drg"
MOST=$((8 * 1024 * 1024))

die() { echo "boot-image.sh: $*" >&2; exit "${code:-2}"; }

be() { # NUMBER of 4 bytes at OFFSET of FILE, as PNG writes them
  local b
  read -ra b < <(od -An -tu1 -j"$1" -N4 "$2") || true
  echo $((${b[0]:-0} << 24 | ${b[1]:-0} << 16 | ${b[2]:-0} << 8 | ${b[3]:-0}))
}

is_png() { # FILE
  [[ "$(od -An -tx1 -N16 "$1" | tr -d ' \n')" == 89504e470d0a1a0a0000000d49484452 ]] || return 1
  [[ "$(tail -c 12 "$1" | od -An -tx1 | tr -d ' \n')" == 0000000049454e44ae426082 ]] || return 1
  local w h
  w="$(be 16 "$1")" h="$(be 20 "$1")"
  ((w > 0 && w <= 3840 && h > 0 && h <= 2400))
}

# Another copy of the biggest one has to fit where they are: a half-written one does not start.
has_room() {
  local dir file size most=0 where="" free
  for dir in "$ROOT/boot" "$ROOT/efi"; do
    [[ -d "$dir" ]] || continue
    while read -r size file; do
      if ((size > most)); then most="$size" where="$file"; fi
    done < <(find "$dir" -type f -name '*initramfs*' -printf '%s %p\n' 2>/dev/null)
  done
  [[ -n "$where" ]] || return 0
  free="$(df --output=avail -B1 "$(dirname "$where")" | tail -n1)"
  ((free > most + 2 * MOST))
}

rebuild() {
  if command -v limine-mkinitcpio >/dev/null; then limine-mkinitcpio; else mkinitcpio -P; fi
}

put_back() {
  rm -f "$THEME"/own-{logo,picture}.png
  cp -a "$work"/before/. "$THEME/"
}

[[ "${1:-}" == set && $# == 2 ]] || die "set picture|logo|default"
case "$2" in picture | logo | default) kind="$2" ;; *) die "what is $2?" ;; esac

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/before"
if [[ "$kind" != default ]]; then
  head -c $((MOST + 1)) >"$work/new.png"
  (($(stat -c %s "$work/new.png") <= MOST)) || die "the picture is too big"
  is_png "$work/new.png" || die "that is not a PNG picture of up to 3840x2400"
fi

[[ "$(plymouth-set-default-theme 2>/dev/null || true)" == drg && -f "$THEME/drg.script" ]] || code=3 die "the boot screen of drg is not in use"
# One after another.
exec 9<"$THEME"
flock 9
has_room || code=4 die "there is no room for the startup files"

for f in "$THEME"/own-{logo,picture}.png; do
  if [[ -e "$f" ]]; then cp -a "$f" "$work/before/"; fi
done
# Leaving halfway, by an error or a signal, undoes it too.
trap 'put_back; rm -rf "$work"' EXIT
rm -f "$THEME"/own-{logo,picture}.png
[[ "$kind" == default ]] || install -m 644 "$work/new.png" "$THEME/own-$kind.png"
if ! rebuild; then
  put_back
  trap 'rm -rf "$work"' EXIT
  echo "boot-image.sh: the startup files could not be made; going back" >&2
  rebuild || echo "boot-image.sh: nor could the previous ones" >&2
  exit 1
fi
trap 'rm -rf "$work"' EXIT
