#!/bin/sh
# Turns off every processor but the first before sleeping, and turns them on again
# afterwards. systemd-suspend.service runs it as root: see wake-cpus.conf.
#
# The firmware of these Macs changes the MTRRs (which memory is cached) while they sleep.
# The kernel only puts them back once every processor is up, so until then they run without
# cache: seconds for each one, with the screen black. A processor that was already off
# before sleeping is not part of that, and turning it on later takes milliseconds.
set -u
CPUS="${DRG_CPUS:-/sys/devices/system/cpu}"
LIST="${DRG_CPUS_LIST:-/run/drg-wake-cpus}"
MEM_SLEEP="${DRG_MEM_SLEEP:-/sys/power/mem_sleep}"

case "${1:-}" in
  off)
    # Only deep sleep (S3) has the problem.
    grep -qs '\[deep\]' "$MEM_SLEEP" || exit 0
    for cpu in "$CPUS"/cpu[1-9]*/online; do
      [ "$(cat "$cpu" 2>/dev/null)" = 1 ] || continue
      # Written down first, and added to what an interrupted sleep left there: none can
      # stay off for good. What cannot be written down stays on.
      echo "$cpu" 2>/dev/null >>"$LIST" || exit 0
      echo 0 2>/dev/null >"$cpu" || true
    done
    ;;
  on)
    [ -e "$LIST" ] || exit 0
    failed=0
    while read -r cpu; do
      [ "$(cat "$cpu" 2>/dev/null)" = 1 ] || echo 1 2>/dev/null >"$cpu" || failed=1
    done <"$LIST"
    # Those that did not come back are tried again next time.
    [ "$failed" = 1 ] || rm -f "$LIST"
    ;;
  *)
    echo "usage: $0 off|on" >&2
    exit 2
    ;;
esac
