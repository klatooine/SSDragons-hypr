#!/usr/bin/env bash
# camera.sh on|off, as root, from drg-camera.service.
# udev gives or takes the device files away (system/72-drg-camera.rules). That stops whoever
# opens the camera from then on; whoever already had it open keeps it, so on switching off
# those cameras are unplugged and plugged in again, by software.
set -euo pipefail
RUN="${DRG_CAMERA_RUN:-/run/drg-camera}" SYS="${DRG_SYS:-/sys}" PROC="${DRG_PROC:-/proc}"

again() { udevadm trigger --settle --action=change --subsystem-match=video4linux --subsystem-match=media; }

# The USB device a camera belongs to. Those inside the computer are USB too, most times.
usb_of() { # videoN
  local at
  at="$(readlink -f "$SYS/class/video4linux/$1/device")" || return 1
  while [[ "$at" == "$(readlink -f "$SYS")"/* ]]; do
    if [[ -e "$at/authorized" && -e "$at/idVendor" ]]; then echo "$at"; return; fi
    at="$(dirname "$at")"
  done
  return 1
}

in_use() { find "$PROC"/[0-9]*/fd -lname '/dev/video*' -printf '%l\n' 2>/dev/null | sed 's|.*/||; s/ (deleted)$//' | sort -u || true; }

case "${1:-}" in
  on)
    mkdir -p "$RUN"
    touch "$RUN/on"
    again
    ;;
  off)
    rm -f "$RUN/on"
    again
    for usb in $(for video in $(in_use); do usb_of "$video" || true; done | sort -u); do
      echo 0 >"$usb/authorized"
      echo 1 >"$usb/authorized"
    done
    ;;
  *)
    echo "camera.sh on|off" >&2
    exit 2
    ;;
esac
