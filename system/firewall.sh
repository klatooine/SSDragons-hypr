#!/usr/bin/env bash
# What Settings, Firewall does, as root, through pkexec (system/com.ssdragons.drg.policy).
#   firewall.sh show              how it is; it asks for no password
#   firewall.sh change WHAT...    asks for it once, however many changes there are:
#     on | off                    the firewall itself
#     +ssh -ssh +steam -steam     what drg knows by its name
#     +8080/tcp -8000:8010/udp    ports, for the local network
#     "-ufw allow ..."            any other rule, as "show" writes it
# What it adds carries a comment, which is how it knows it again.
set -euo pipefail
export PATH=/usr/local/sbin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C.UTF-8
ETC="${DRG_ETC:-/etc}" MODULES="${DRG_MODULES:-/usr/lib/modules}" PROC_IPV6="${DRG_PROC_IPV6:-/proc/sys/net/ipv6}"

rules() { ufw show added | grep '^ufw ' || true; }
enabled() { grep -qsx 'ENABLED=yes' "$ETC/ufw/ufw.conf"; }

show() {
  local name
  for name in firewalld nftables iptables; do
    [[ ! -e "$ETC/systemd/system/multi-user.target.wants/$name.service" ]] || { echo "other $name"; return; }
  done
  # Without the rules that the installer gives, NetBird and the like would be left outside.
  if ! command -v ufw >/dev/null || { ! enabled && ! grep -qsx on "$ETC/drg/firewall"; }; then echo missing; return; fi
  if enabled; then echo on; else echo off; fi
  rules
}

die() { echo "firewall.sh: $*" >&2; exit 2; }

is_port() { # 8080/tcp, 8000:8010/udp
  [[ "$1" =~ ^([1-9][0-9]{0,4})(:([1-9][0-9]{0,4}))?/(tcp|udp)$ ]] || return 1
  local first="${BASH_REMATCH[1]}" last="${BASH_REMATCH[3]:-65535}"
  ((first < last || first == 65535)) && ((last <= 65535))
}

local_only() { # COMMENT PORT...
  local comment="$1" port from all=(10.0.0.0/8 172.16.0.0/12 192.168.0.0/16)
  shift
  # Without it, ufw refuses the rules that name an IPv6 address.
  if [[ -d "$PROC_IPV6" ]] && ! grep -qsiE '^IPV6="?no' "$ETC/default/ufw"; then all+=(fe80::/10); fi
  for port in "$@"; do
    for from in "${all[@]}"; do ufw allow proto "${port#*/}" from "$from" to any port "${port%/*}" comment "$comment"; done
  done
}

open() {
  local port ports
  case "$1" in
    ssh)
      ports="$(sshd -T 2>/dev/null | awk '$1 == "port" { print $2 }' || true)"
      for port in ${ports:-22}; do ufw allow "$port/tcp" comment "drg: ssh"; done
      ;;
    # Playing from another computer of the house, and copying the games from it.
    steam) local_only "drg: steam" 27031:27036/udp 27036:27037/tcp 27040/tcp ;;
    *) local_only "drg: $1" "$1" ;;
  esac
}

forget() { # A rule, as "show" writes it
  local words rule="${1#ufw }"
  # The names with spaces come in quotes.
  mapfile -t words < <(xargs -n1 printf '%s\n' <<<"${rule% comment \'*}")
  if [[ "${words[0]}" == route ]]; then ufw --force route delete "${words[@]:1}"; else ufw --force delete "${words[@]}"; fi
}

close() {
  local rule all
  mapfile -t all < <(rules)
  for rule in "${all[@]}"; do
    if [[ "$rule" == *" comment 'drg: $1'" ]]; then forget "$rule"; fi
  done
}

change() {
  local what
  # Everything is looked at before touching anything.
  for what in "$@"; do
    case "$what" in
      on | off | [+-]ssh | [+-]steam) ;;
      "-ufw "*) grep -qxF -- "${what#-}" < <(rules) || die "no such rule: ${what#-}" ;;
      [+-]*) is_port "${what:1}" || die "not a port: ${what:1}" ;;
      *) die "what is $what?" ;;
    esac
  done
  if [[ " $* " == *" off "* ]]; then ufw disable; fi
  for what in "$@"; do
    case "$what" in
      "-ufw "*) forget "${what#-}" ;;
      +*) open "${what:1}" ;;
      -*) close "${what:1}" ;;
    esac
  done
  # The last thing, so that whoever has to come in already can.
  if [[ " $* " == *" on "* ]]; then
    systemctl enable ufw.service
    ufw --force enable && return
    # After a new kernel, its modules are not there until the computer restarts.
    [[ ! -d "$MODULES/$(uname -r)" ]] || exit 1
    sed -i 's/^ENABLED=.*/ENABLED=yes/' "$ETC/ufw/ufw.conf"
    exit 3
  fi
}

case "${1:-}" in
  show) show ;;
  change) shift; change "$@" ;;
  *) die "show | change WHAT..." ;;
esac
