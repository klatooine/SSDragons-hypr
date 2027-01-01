#!/usr/bin/env bash
# Asks the disks how they are, and whether there is new firmware for the computer and what is
# plugged into it. drg-health.service runs it as root once a day, from a copy that belongs to
# root. The bar reads what it leaves in /var/lib/drg/health.json. It installs nothing.
# What is for jq expands its own variables.
# shellcheck disable=SC2016
set -uo pipefail
export LC_ALL=C.UTF-8

ROOT="${DRG_ROOT:-}" # the tests use another one
BASE="$ROOT/var/lib/drg"
STATE="$BASE/health.json"
ASLEEP=200 # what smartctl has to answer when a disk is not turning

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
umask 022
mkdir -p "$BASE"
jq -e 'type == "object"' "$STATE" >/dev/null 2>&1 && cp "$STATE" "$work/state" || echo '{}' >"$work/state"

# change FILTER ARGS...: changes what is written down, all or nothing.
change() {
  local filter="$1"
  shift
  jq "$@" "$filter" "$work/state" >"$work/new" && mv "$work/new" "$work/state" &&
    cp "$work/state" "$STATE.new" && chmod 644 "$STATE.new" && mv "$STATE.new" "$STATE"
}

# ── Disks ──
# What smartctl says, in one word:
#   failing  the disk itself says so
#   errors   it has damaged parts, or it lost data
#   worn     it has written all that its maker promised
# In solid state disks, sectors moved elsewhere are ordinary wear, and some count as pending
# what is not: only what could not be read counts.
JUDGE='
  def raw($id): [.ata_smart_attributes.table[]? | select(.id == $id) | .raw.string // "" | split(" ")[0] | tonumber?][0] // 0;
  .nvme_smart_health_information_log as $nvme
  | ($nvme.critical_warning // 0) as $warning
  | (if $nvme then $nvme.media_errors // 0
     elif (.rotation_rate // 0) > 0 then raw(5) + ([raw(187), raw(197), raw(198)] | max)
     else [raw(187), raw(198)] | max end) as $errors
  | ($nvme.percentage_used // .endurance_used.current_percent) as $worn
  | {
      id: $id, name: $name, model: (.model_name // .scsi_model_name // ""), errors: $errors, worn: $worn,
      hours: .power_on_time.hours,
      # The second bit of an NVMe is only that it is hot right now.
      state: (if $nvme and ($warning % 2 == 1 or $warning >= 4) then "failing"
        elif ($nvme | not) and .smart_status.passed == false then "failing"
        elif $errors > 0 then "errors"
        elif ($worn // 0) >= 100 then "worn"
        elif .smart_status.passed == null then "unknown"
        else "ok" end)
    }'

: >"$work/disks"
for block in "$ROOT"/sys/block/*; do
  name="${block##*/}"
  [[ "$name" =~ ^(sd[a-z]+|nvme[0-9]+n[0-9]+)$ && "$(cat "$block/removable" 2>/dev/null)" != 1 ]] || continue
  # To know it again if its letter changes, without telling its serial number.
  who="$(cat "$block/wwid" "$block/device/wwid" 2>/dev/null | head -n1)"
  id="$(sha256sum <<<"${who:-$name}" | cut -c1-16)"
  # One that is not turning is left asleep, with what was known of it.
  smartctl --json --info --health --attributes --nocheck=standby,$ASLEEP "/dev/$name" >"$work/smart" 2>/dev/null </dev/null
  if (($? == ASLEEP)) && jq -e '.smart_status == null' "$work/smart" >/dev/null 2>&1; then
    jq -c --arg id "$id" --arg name "$name" '([.disks[]? | select(.id == $id)][0] // { id: $id, model: "", errors: 0, state: "asleep" }) + { name: $name }' "$work/state" >>"$work/disks"
  else
    jq -c --arg id "$id" --arg name "$name" "$JUDGE" "$work/smart" >>"$work/disks" 2>/dev/null
  fi
done
change '. + { checked: (now | floor), disks: $disks }' --slurpfile disks "$work/disks"

# ── Firmware ──
# fwupd brings what the makers publish in fwupd.org. It only downloads the list.
command -v fwupdmgr >/dev/null || exit 0
running=1
systemctl is-active --quiet fwupd.service || running=0
fw() { timeout 300 fwupdmgr "$@" --json --no-unreported-check --no-metadata-check --no-remote-check </dev/null 2>/dev/null; }
# Without a connection, or if it was downloaded a moment ago, the list there was still holds.
fw refresh >/dev/null
fw get-updates >"$work/firmware"
# 2: there is nothing to do.
if (($? == 2)) && ! jq -e .Devices "$work/firmware" >/dev/null 2>&1; then echo '{ "Devices": [] }' >"$work/firmware"; fi
# The first version of each list is the newest.
if jq -e '[.Devices[] | select(.Releases[0]) | {
    id: .DeviceId, name: .Name, vendor: (.Vendor // ""), old: (.Version // ""), new: .Releases[0].Version,
    urgent: ([.Releases[].Urgency] | any(. == "high" or . == "critical"))
  }]' "$work/firmware" >"$work/list" 2>/dev/null; then
  change '. + { firmware: $list[0], firmware_failed: false }' --slurpfile list "$work/list"
else
  change '. + { firmware_failed: true }'
fi
# It would stay for two hours in memory for nothing.
((running)) || fwupdmgr quit >/dev/null 2>&1 </dev/null
exit 0
