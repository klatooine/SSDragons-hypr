#!/usr/bin/env bash
# greetd runs this before anyone has logged in. It opens the login screen inside a
# Hyprland that shows nothing else. If anything fails, it asks for the name and the
# password in plain text, so there is always a way in.
set -u
here="$(dirname "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")")"

DRG_SESSION=Hyprland
command -v start-hyprland >/dev/null && DRG_SESSION=start-hyprland
HOME="$(mktemp -d)"
DRG_LOGGED_IN="$HOME/logged-in"
export HOME DRG_SESSION DRG_LOGGED_IN DRG_REPO="$here" XDG_CONFIG_HOME=/etc XDG_STATE_HOME="$HOME"

Hyprland --config "$here/hypr/greeter.lua" 2>&1 | systemd-cat -t drg-greeter
if [[ -e "$DRG_LOGGED_IN" ]]; then
  rm -rf "$HOME"
  exit 0
fi
exec agreety --cmd "$DRG_SESSION"
