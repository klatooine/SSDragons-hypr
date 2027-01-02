#!/bin/bash
# Asks the real Hyprland if it accepts our settings files: it refuses a value it does not
# know, and nothing else here would notice. It opens nothing and can run inside the desktop.
# Usage, from the repo: tests/hyprland.sh
set -euo pipefail
home=$(mktemp -d) # small, and /tmp empties itself
mkdir -p "$home/.config" "$home/.local/state/drg" "$home/run/hypr"
chmod 700 "$home/run"
cp -r hypr "$home/.config/"
failed=0

# $1, what is tried; $2, the file it starts from.
try() {
  local said
  said=$(env -i PATH="$PATH" HOME="$home" XDG_RUNTIME_DIR="$home/run" \
    timeout 30 Hyprland --verify-config --config "$home/.config/hypr/$2" 2>&1) || true
  # What it says, and not how it ended: if it fell over, it never says it.
  if grep -qx "config ok" <<<"$said"; then
    echo "ok  $1"
  else
    echo "FAILED  $1"
    sed '1,/Config parsing result/d' <<<"$said"
    failed=1
  fi
}
# $1, what is tried; $2, what "drg apply" would have written.
chosen() {
  echo "return { $2 }" >"$home/.local/state/drg/theme.lua"
  try "$1" all.lua
}

for file in hypr/hosts/*.lua; do
  name=$(basename "$file" .lua)
  echo "local m = require('hosts.$name') if m.monitors then m.monitors() end if m.settings then m.settings() end" >"$home/.config/hypr/host.lua"
  try "the computer $name" host.lua
done
try "the login screen" greeter.lua

# Without the shortcuts: Hyprland 0.57 falls over with them when it only checks.
grep -v 'require("shortcuts")' hypr/hyprland.lua >"$home/.config/hypr/all.lua"
try "the usual settings" all.lua
chosen "the slowest mouse, without acceleration" 'mouse_speed = -1.00, mouse_acceleration = false, touchpads = { "a-touchpad" }'
chosen "the fastest mouse, left-handed" 'mouse_speed = 1.00, mouse_acceleration = true, left_handed = true, touchpads = { "a-touchpad" }'
chosen "another keyboard, with its keys swapped" 'keyboard = "es", swapped_keyboards = { "a-keyboard" }, invert_mouse_scroll = false'
chosen "a monitor on its side and another that repeats it" 'screens = { { output = "DP-1", mode = "2560x1440@144", scale = 1.25, position = "0x0", mirror = "", transform = 1 }, { output = "DP-2", mode = "preferred", scale = 1, position = "auto", mirror = "DP-1", transform = 0 } }'
chosen "blur" 'blur = true'
chosen "without motion" 'animated = false'
chosen "a game" 'game = true'
exit $failed
