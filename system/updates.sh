#!/usr/bin/env bash
# Looks for updates once a day and installs the critical security ones on its own.
# drg-updates.service runs it as root, from a copy that belongs to root. The bar reads
# what it leaves in /var/lib/drg/updates.json.
#
# Arch does not support updating one package alone: another may need the old version. So
# this never touches the package lists of the system, asks pacman for everything the new
# version needs, and lets it refuse. What pacman refuses waits for a whole update.
set -uo pipefail
export LC_ALL=C.UTF-8

ROOT="${DRG_ROOT:-}" # the tests use another one
BASE="$ROOT/var/lib/drg"
STATE="$BASE/updates.json"
DB="$BASE/pacman" # our own copy of the package lists
TRACKER="${DRG_TRACKER:-https://security.archlinux.org/issues/all.json}"
AUR="${DRG_AUR:-https://aur.archlinux.org/rpc/v5/info}"
SETTINGS="$ROOT/etc/drg/settings.toml"
# These need a restart, or drivers that match: they are only announced.
BY_HAND='^(linux.*|nvidia.*|lib32-nvidia.*|systemd.*|glibc|lib32-glibc|mesa|lib32-mesa|limine|hyprland)$'

work="$(mktemp -d)"
trap 'rm -rf "$work" "$BASE/cache"' EXIT
umask 022
# pacman downloads with a user of its own, which has to be able to get here.
mkdir -p "$DB" "$BASE/cache"
ln -sfn "$ROOT/var/lib/pacman/local" "$DB/local"

fetch() { curl --silent --show-error --fail --location --max-time 60 --max-filesize 50000000 "$@"; }

# finish ERROR HELD: writes down how it went, all or nothing.
finish() {
  local reboot=false
  [[ -d "/usr/lib/modules/$(uname -r)" ]] || reboot=true
  local old="$work/old"
  jq -e . "$STATE" >"$old" 2>/dev/null || echo '{}' >"$old"
  jq -n --slurpfile old "$old" --rawfile pending "$work/pending" --rawfile installed "$work/installed" --arg error "$1" --arg held "$2" --argjson reboot "$reboot" --argjson blind "${blind:-false}" '
    def rows: split("\n") | map(select(. != "") | split("\t"));
    {
      checked: (now | floor),
      error: $error,
      held: $held,
      reboot: $reboot,
      blind: $blind,
      pending: ($pending | rows | map({ name: .[0], old: .[1], new: .[2], aur: (.[3] == "aur"), severity: (.[4] // "") })),
    } + (($installed | rows | map({ name: .[0], new: .[1] })) as $now
      | if ($now | length) > 0 then { installed: $now, installed_at: (now | floor) }
        else { installed: ($old[0].installed // []), installed_at: ($old[0].installed_at // 0) } end)
  ' >"$STATE.new" && chmod 644 "$STATE.new" && mv "$STATE.new" "$STATE"
  exit 0
}

: >"$work/pending"
: >"$work/installed"

pacman -Sy --dbpath "$DB" --logfile /dev/null >"$work/log" 2>&1 || {
  # Without a connection, what was known still holds.
  jq -r '.pending[]? | [.name, .old, .new, (if .aur then "aur" else "" end), .severity] | @tsv' "$STATE" >"$work/pending" 2>/dev/null
  finish "$(tail -n1 "$work/log")" ""
}

pending() { pacman -Qu --dbpath "$DB" 2>/dev/null | awk '!/\[ignored\]/ { print $1 "\t" $2 "\t" $4 }'; }
pending >"$work/repo"

# ── Security ──
# The tracker of Arch: name of each package, since which version it is fixed, and how bad it was.
: >"$work/fixes"
blind=true # without that list, nobody knows whether something critical is missing
if fetch "$TRACKER" >"$work/tracker"; then
  jq -r '.[] | select(.fixed != null and (.severity == "Critical" or .severity == "High")) | .severity as $s | .fixed as $f | .affected as $a | .packages[] | [., $a, $f, $s] | @tsv' "$work/tracker" >"$work/fixes" 2>/dev/null && blind=false
fi
# A fix counts if what is installed is older than it and what is offered is not.
while IFS=$'\t' read -r name old new; do
  worst=""
  while IFS=$'\t' read -r _ _ fixed severity; do
    (($(vercmp "$old" "$fixed") < 0 && $(vercmp "$new" "$fixed") >= 0)) || continue
    [[ "$worst" == Critical ]] || worst="$severity"
  done < <(awk -F'\t' -v n="$name" '$1 == n' "$work/fixes")
  printf '%s\t%s\t%s\t\t%s\n' "$name" "$old" "$new" "$worst"
done <"$work/repo" >"$work/marked"

held=""
mapfile -t urgent < <(awk -F'\t' '$5 != "" { print $1 }' "$work/marked" | grep -vE "$BY_HAND")
if ((${#urgent[@]})) && ! grep -qsE '^[[:space:]]*security_updates[[:space:]]*=[[:space:]]*false' "$SETTINGS"; then
  # With the battery low, half an update could be left.
  low=0
  for b in /sys/class/power_supply/*; do
    [[ "$(cat "$b/type" 2>/dev/null)" == Battery && "$(cat "$b/status" 2>/dev/null)" == Discharging && "$(cat "$b/capacity" 2>/dev/null || echo 100)" -lt 20 ]] && low=1
  done
  # Everything it takes, with exact versions.
  list="$(pacman -Sp --dbpath "$DB" --logfile /dev/null --print-format '%n %v' "${urgent[@]}" 2>"$work/log")" || held="$(tail -n1 "$work/log")"
  if ((low)); then
    held="battery"
  elif [[ -z "$held" ]] && awk '{ print $1 }' <<<"$list" | grep -qE "$BY_HAND"; then
    held="system"
  fi
  if [[ -z "$held" ]]; then
    before="$(pacman -Qq --dbpath "$DB")"
    files=()
    # The download checks the signatures.
    if pacman -Sw --noconfirm --dbpath "$DB" --logfile /dev/null --cachedir "$BASE/cache" "${urgent[@]}" >"$work/log" 2>&1; then
      mapfile -t files < <(find "$BASE/cache" -name '*.pkg.tar*' ! -name '*.sig')
    fi
    # And this one, with the real lists and the real lock, whether anything would break.
    if ((${#files[@]})) && pacman -U --noconfirm --needed "${files[@]}" >"$work/log" 2>&1; then
      tr ' ' '\t' <<<"$list" >"$work/installed"
      new="$(comm -13 <(sort <<<"$before") <(pacman -Qq | sort))"
      [[ -z "$new" ]] || xargs pacman -D --asdeps <<<"$new" >/dev/null 2>&1
      pending >"$work/repo"
      awk -F'\t' 'NR == FNR { left[$1]; next } $1 in left' "$work/repo" "$work/marked" >"$work/still" && mv "$work/still" "$work/marked"
    else
      held="$(grep -m1 -E '^(error|::)' "$work/log" || tail -n1 "$work/log")"
    fi
  fi
fi
cp "$work/marked" "$work/pending"

# ── AUR ──
# What no repository has came from there, except the Claude app, which we build.
mapfile -t foreign < <(pacman -Qmq --dbpath "$DB" 2>/dev/null | grep -vx claude-desktop)
if ((${#foreign[@]})); then
  args=()
  for name in "${foreign[@]}"; do args+=(--data-urlencode "arg[]=$name"); done
  if fetch --get "${args[@]}" "$AUR" >"$work/aur"; then
    while IFS=$'\t' read -r name new; do
      old="$(pacman -Q "$name" 2>/dev/null | cut -d' ' -f2)"
      [[ -n "$old" ]] && (($(vercmp "$old" "$new") < 0)) && printf '%s\t%s\t%s\taur\t\n' "$name" "$old" "$new"
    done < <(jq -r '.results[]? | [.Name, .Version] | @tsv' "$work/aur" 2>/dev/null) >>"$work/pending"
  fi
fi

finish "" "$held"
