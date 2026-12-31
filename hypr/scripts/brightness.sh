#!/usr/bin/env bash
# brightness.sh 5%+ | 5%- | 40%
set -euo pipefail
percent="$(brightnessctl -m -c backlight -n5 set "$1" | cut -d, -f4)"
drg panel "brightness ${percent%\%}" 2>/dev/null || true
