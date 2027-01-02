#!/usr/bin/env bash
# Checks the installer without installing anything. It works on any Linux.
# shellcheck disable=SC1091,SC2016,SC2030,SC2031,SC2034,SC2317,SC2329
set -uo pipefail
repo="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0

check() { # WHAT COMMAND...
  local what="$1"
  shift
  if "$@"; then echo "ok    $what"; else echo "FAILS $what"; failures=$((failures + 1)); fi
}
no() { ! "$@"; }

# A home and a system where the commands that matter only write down that they were called.
export HOME="$work/home" CALLS="$work/calls"
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME
mkdir -p "$HOME" "$work/bin"
for c in sudo pacman paru cargo systemctl fc-cache xdg-user-dirs-update xdg-mime; do
  printf '#!/bin/sh\necho "%s $*" >>"$CALLS"\n' "$c" >"$work/bin/$c"
done
chmod +x "$work"/bin/*
PATH="$work/bin:$PATH"

device() { # BUS NAME FILE VALUE FILE VALUE
  local d="$work/$1/$2"
  mkdir -p "$d"
  echo "$4" >"$d/$3"
  echo "$6" >"$d/$5"
}
device mac/bus/pci/devices 0000:03:00.0 vendor 0x14e4 device 0x43ba
device mac/bus/pci/devices 0000:00:02.0 vendor 0x8086 device 0x0d26
# The same maker with another card, and the same number from another maker.
device pc/bus/pci/devices 0000:03:00.0 vendor 0x14e4 device 0x43a0
device pc/bus/pci/devices 0000:04:00.0 vendor 0x8086 device 0x43ba
device pc/bus/usb/devices 1-1 idVendor 264a idProduct 233c
device mac/bus/pci/devices 0000:00:02.0 class 0x030000 device 0x0d26
device pc/bus/pci/devices 0000:01:00.0 vendor 0x10de class 0x030000
mkdir -p "$work/empty"

source "$repo/install.sh"
set +e
load_answers

# ── Detection ──
SYS="$work/mac"; check "finds the BCM43602" has_bcm43602; check "a Mac has no Thermaltake screen" no has_lcd
SYS="$work/pc"; check "another card is not the BCM43602" no has_bcm43602; check "finds the Thermaltake screen" has_lcd
SYS="$work/empty"; check "a computer without PCI" no has_bcm43602; check "a computer without USB" no has_lcd

SYS="$work/mac"; check "the Mac gets Intel's drivers" test "$(graphics lib32-)" = lib32-vulkan-intel
SYS="$work/pc"; check "NVIDIA stays as the system has it" test -z "$(graphics "")"

# ── QIDI Studio ──
launcher="$HOME/.local/share/applications/qidi-studio.desktop"
SYS="$work/pc"; qidi_launcher /q/QIDIStudio.AppImage
check "with NVIDIA, QIDI Studio starts without DMA-BUF" grep -qxF 'Exec=env WEBKIT_DISABLE_DMABUF_RENDERER=1 "/q/QIDIStudio.AppImage" %F' "$launcher"
SYS="$work/mac"; qidi_launcher /q/QIDIStudio.AppImage
check "without NVIDIA, QIDI Studio starts as it is" grep -qxF 'Exec="/q/QIDIStudio.AppImage" %F' "$launcher"

# ── The Wi-Fi unit ──
: >"$CALLS"; SYS="$work/pc"
wifi_sleep >/dev/null
check "without the card it goes on" test $? = 0
check "without the card it touches nothing" no test -s "$CALLS"
SYS="$work/mac"
wifi_sleep >/dev/null && wifi_sleep >/dev/null
check "with the card, twice, it goes on" test $? = 0
check "installs the unit as root, 644" grep -qx "sudo install -D -o root -g root -m 644 $repo/system/brcmfmac-sleep.service /etc/systemd/system/brcmfmac-sleep.service" "$CALLS"
check "enables the unit" grep -qx "sudo systemctl enable brcmfmac-sleep.service" "$CALLS"
check "never starts it" no grep -qE -- '--now|(re)?start' "$CALLS"
check "there is no system-sleep hook" no grep -rq 'system-sleep/' "$repo/install.sh" "$repo/system"

# ── The processors of a Mac that wakes up slowly ──
vendor() { mkdir -p "$work/$1/class/dmi/id"; echo "$2" >"$work/$1/class/dmi/id/sys_vendor"; echo "$3" >"$work/$1/class/dmi/id/product_name"; }
vendor mac "Apple Inc." MacBookPro11,4; vendor t2 "Apple Inc." MacBookPro15,2; vendor pc ASUS MacBookPro11,4
: >"$CALLS"
SYS="$work/pc"; fast_wake; check "on a PC it goes on" test $? = 0
SYS="$work/t2"; fast_wake; SYS="$work/empty"; fast_wake
check "only those Macs get it" no test -s "$CALLS"
SYS="$work/mac"; fast_wake >/dev/null
check "installs the script as root, 755" grep -qx "sudo install -D -o root -g root -m 755 $repo/system/wake-cpus.sh $WAKE_CPUS" "$CALLS"
check "and its piece of the suspend service" grep -qx "sudo install -D -o root -g root -m 644 $repo/system/wake-cpus.conf $WAKE_CPUS_CONF" "$CALLS"
check "which runs that script" test "$(grep -c "^Exec.*=-$WAKE_CPUS o" "$repo/system/wake-cpus.conf")" = 2
cpus="$work/cpus"; mkdir -p "$cpus"/cpu{0,1,2,3}
for c in 0 1 3; do echo 1 >"$cpus/cpu$c/online"; done; echo 0 >"$cpus/cpu2/online"
echo 's2idle [deep]' >"$work/deep"; echo '[s2idle] deep' >"$work/light"
wake() { DRG_CPUS="$cpus" DRG_CPUS_LIST="${LIST:-$work/off-cpus}" DRG_MEM_SLEEP="$work/${2:-deep}" "$repo/system/wake-cpus.sh" "$1"; }
on() { cat "$cpus"/cpu*/online | tr -d '\n'; }
wake off light; check "in light sleep it touches nothing" test "$(on)" = 1101
LIST=/nowhere/x wake off; check "what it cannot write down stays on" test "$(on)" = 1101
wake off; check "before sleeping only the first one stays" test "$(on)" = 1000
wake off; wake on; check "after an interrupted sleep they come back, and the one that was off stays off" test "$(on)" = 1101
check "and forgets them" no test -e "$work/off-cpus"

# ── The webcam ──
CAMERA_RULES="$work/72-drg-camera.rules"
: >"$CALLS"; mkdir -p "$work/mac/class/video4linux/video0"; NOTES=()
SYS="$work/empty"; webcam; check "without a webcam there is nothing to tell" test "${#NOTES[@]}" = 0
SYS="$work/mac"; webcam; check "the first time it says that the webcam is off" test "${#NOTES[@]}" = 1
touch "$CAMERA_RULES"; webcam; check "and only the first" test "${#NOTES[@]}" = 1; NOTES=()
check "installs its script as root, 755" grep -qx "sudo install -D -o root -g root -m 755 $repo/system/camera.sh $CAMERA" "$CALLS"
check "which is the one the service runs" test "$(grep -cE "^Exec(Start|Stop)=$CAMERA (on|off)$" "$repo/system/drg-camera.service")" = 2
check "the service is not enabled nor started" no grep -qE 'enable|(re)?start' "$CALLS"
usb="$work/usb/devices/usb1/1-3"; mkdir -p "$usb/1-3:1.0/video4linux/video0" "$work/usb/devices/usb1/1-4" "$work/usb/class/video4linux" "$work/proc/10/fd" "$work/proc/11/fd"
for f in "$usb" "$usb/../1-4" "$usb/.."; do echo 1 >"$f/authorized"; echo x >"$f/idVendor"; done
ln -s ../.. "$usb/1-3:1.0/video4linux/video0/device"; ln -s "$usb/1-3:1.0/video4linux/video0" "$work/usb/class/video4linux/video0"
# Here a replug is seen by the time of its file.
printf '#!/bin/sh\necho "udevadm $*" >>"$CALLS"\n' >"$work/bin/udevadm"; chmod +x "$work/bin/udevadm"
camera() { DRG_CAMERA_RUN="$work/camera" DRG_SYS="$work/usb" DRG_PROC="$work/proc" "$repo/system/camera.sh" "$1"; }
replugged() { touch -d 2020-01-01 "$usb/authorized" "$usb/../1-4/authorized"; camera off; [[ "$(cat "$usb/authorized")" == 1 && "$usb/authorized" -nt "$usb/../1-4/authorized" ]]; }
device imac/bus/pci/devices 0000:02:00.0 vendor 0x14e4 device 0x1570
mkdir -p "$work/modules/a" "$work/modules/b"; echo linux-cachyos >"$work/modules/a/pkgbase"; echo linux-own >"$work/modules/b/pkgbase"
driver() { # SYS
  : >"$CALLS"
  (
    pacman() { case "$1 $2" in "-Si linux-own-headers") return 1 ;; -Q*) return 1 ;; esac; }
    env() { echo "env $*" >>"$CALLS"; }
    SYS="$work/$1" MODULES="$work/modules" LOG=/dev/null webcam_driver
  ) >/dev/null 2>&1
}
driver mac; check "a webcam that Linux knows gets no driver" no test -s "$CALLS"
driver imac; check "the one of the Macs of 2015 does, with the headers of each kernel that has them" grep -qx "sudo pacman -S --needed --noconfirm base-devel dkms linux-cachyos-headers" "$CALLS"
check "and its firmware first" test "$(grep -nE 'facetimehd-firmware|makepkg|modprobe' "$CALLS" | grep -oE 'firmware|makepkg|modprobe' | tr '\n' ' ')" = "firmware makepkg modprobe "
rule() { grep -qE "TEST$1\"/run/drg-camera/on\",.* GROUP=\"$2\", MODE=\"$3\"$" "$repo/system/72-drg-camera.rules"; }
check "udev closes it when off, and opens it again when on" eval 'rule != root 0600 && rule == video 0660'
camera on; check "on, udev finds the mark" test -e "$work/camera/on"
check "a webcam that nobody uses is not touched" no replugged
check "off, there is no mark" no test -e "$work/camera/on"
ln -s /dev/video0 "$work/proc/11/fd/7"
check "whoever had it open loses it, and only that one" replugged

# ── The devices ──
DEVICE_RULES="$work/72-drg-devices.rules"; : >"$CALLS"
if [[ -x /usr/local/bin/drg ]]; then
  devices; check "installs the rule of the devices and applies it to the ones that are plugged in" test "$(grep -cE "^sudo (install -D -o root -g root -m 644 [^ ]+ $DEVICE_RULES|udevadm control --reload|udevadm trigger --action=change --subsystem-match=hidraw)$" "$CALLS")" = 3
else
  check "without drg there is no rule of the devices" no devices
  check "and nothing is written" no grep -q "$DEVICE_RULES" "$CALLS"
fi

# ── The lights ──
cat >"$work/60-openrgb.rules" <<'E2'
# A comment with ATTRS{idVendor}=="1111"
KERNEL=="i2c-[0-99]*", TAG+="uaccess"
KERNEL=="port", TAG+="uaccess"
SUBSYSTEMS=="usb|hidraw", ATTRS{idVendor}=="26ce", ATTRS{idProduct}=="01a2", TAG+="uaccess", TAG+="ASRock_Polychrome_USB"
SUBSYSTEMS=="usb|hidraw", ATTRS{idVendor}=="046d", ATTRS{idProduct}=="c547", TAG+="uaccess", TAG+="Logitech_Lightspeed_Receiver"
E2
printf 'E:MEMORY_DEVICE_0_TYPE=DDR5\nE:MEMORY_DEVICE_1_TYPE=Unknown\n' >"$work/ddr5"; printf 'E:MEMORY_DEVICE_0_TYPE=DDR4\n' >"$work/ddr4"
buses() { lights_rules "$work/60-openrgb.rules" "$1" | grep i2c-dev; }
check "the lights: only the service opens what has lights, and never Logitech" test "$(lights_rules "$work/60-openrgb.rules" "$work/ddr5" | grep -v 'i2c-dev\|^#')" = 'SUBSYSTEMS=="usb|hidraw", ATTRS{idVendor}=="26ce", ATTRS{idProduct}=="01a2", GROUP="drg-lights"'
check "the lights: with DDR5, or not knowing, not the bus of the memory" test "$(buses "$work/ddr5"; buses "$work/none")" = "$(grep 0x03 <<<"$(buses "$work/ddr4"; buses "$work/ddr4")")"
check "the lights: with DDR4, all of them" test "$(buses "$work/ddr4" | wc -l)" = 2
echo >"$work/no-rules"; check "the lights: without the list of OpenRGB there are no rules" bash -o pipefail -c "! { $(declare -f lights_rules); lights_rules '$work/no-rules' '$work/ddr5' >/dev/null; }"

# ── Answers ──
YES=1 DRG_LANGUAGE=es KEYBOARD=es CHOSEN_TOOLS="vim fzf" CHOSEN_APPS="" OPEN_PDF=papers
save_answers
echo 'PATH=/evil' >>"$ANSWERS"
echo 'KEYBOARD_$(touch '"$work"'/evil)=x' >>"$ANSWERS"
load_answers
check "remembers the answers" test "$DRG_LANGUAGE/$CHOSEN_TOOLS/$CHOSEN_APPS/$OPEN_PDF" = "es/vim fzf//papers"
check "reads nothing else from that file" test "$PATH" != /evil -a ! -e "$work/evil"
check "respects what was left out" test "$(checklist x "$CHOSEN_TOOLS" "${TOOLS[@]}")" = "vim fzf"
check "recommends git's companions" test "$(checklist x - "${TOOLS[@]}")" = "vim github-cli base-devel openssh ripgrep fd fzf btop unzip man-db"
check "speaks Spanish" test "$(t "Packages")" = "Paquetes"
check "fills in the gap" test "$(tf "Not done: {}" "a & b")" = "Sin hacer: a & b"
: >"$CALLS"; open_with 2>/dev/null >&2; load_answers; : >"$CALLS"; open_with
check "does not touch the default applications without a new answer" no test -s "$CALLS"

check "offers what is new since the last time" test "$(OFFERED="vim fzf" checklist x "vim" "vim|on|x" "fzf|on|x" "nextcloud|on|x" "lcd|off|x")" = "vim nextcloud"
check "the sections are not applications" no grep -q "  \|^ \| $" <<<"$(YES=1 checklist x - "${APPS[@]}")"
check "nor are they written down as offered" no grep -q "  " <<<"$(OFFERED=x YES=1 WHAT=apps; ask >/dev/null 2>&1; echo "$OFFERED")"
# The questions, in a terminal of their own. ui_ask reads and draws on /dev/tty.
cat >"$work/question" <<'END'
t() { printf %s "$1"; }
source "$repo/system/ui.sh"
ui_ask "$kind" x "$current" "" One a A b B "" Two c C >"$answer"
END
presses() ( # KEYS KIND CURRENT: with two sections, of a b and of c
  export kind="$2" current="$3" answer="$work/answer" repo
  printf '%b' "$1" | script -qec "bash '$work/question'" /dev/null >/dev/null
  cat "$answer"
)
check "starts on the first application, not on its section" test "$(presses ' \r' many "")" = a
check "j goes down, over the title of a section" test "$(presses 'jj \r' many "")" = c
check "and stops at the end" test "$(presses 'jjjjj \r' many a)" = "a c"
check "k goes up, and stops at the start" test "$(presses 'jjkkkk \r' many "b c")" = "a b c"
check "so do the arrows" test "$(presses '\e[B\e[B\e[A \r' many "")" = b
check "also with a single answer" test "$(presses 'jk\r' one b)" = b
check "a text can have a j and a k" test "$(presses 'jk\r' text "")" = jk

# ── Applications that are unticked ──
unticked() ( # OLD NEW yes|no
  YES=0 REMOVE="$4" OLD_APPS="$1" CHOSEN_APPS="$2"
  have_package() { in_list "$1" "firefox firefox-i18n-es-es steam vlc libreoffice-fresh mpv vim cachyos-gaming-meta"; }
  yesno() { echo "$1" >>"$work/asked"; echo "$answer_is"; }
  answer_is="$3"
  ask_remove; echo "$REMOVE/$?"
)
: >"$work/asked"
check "asks before uninstalling what is unticked" test "$(unticked "firefox steam" steam yes "")" = "firefox/0"
check "by its name" grep -q "Firefox" "$work/asked"
check "a no is a no" test "$(unticked "firefox steam" steam no "")" = "/0"
: >"$work/asked"
check "what was never chosen here is left alone" test "$(unticked "steam" steam yes "")" = "/11"
check "nor what is not installed" test "$(unticked "discord steam" steam yes "")" = "/11"
check "nor anything the first time" test "$(unticked - "steam" yes "")" = "/11"
check "and there is no question then" no test -s "$work/asked"
check "goes on with what was left halfway" test "$(unticked "steam" steam yes vlc)" = "vlc/0"
check "without questions it takes nothing by itself" test "$(YES=1 REMOVE="" OLD_APPS="vlc" CHOSEN_APPS=""; have_package() { :; }; ask_remove; echo "$REMOVE")" = ""
check "ssct, which drg does not offer any more, stays" test "$(OLD_APPS="ssct" CHOSEN_APPS=""; have_package() { return 1; }; ask_remove >/dev/null; echo "$REMOVE")" = ""
: >"$CALLS"
(
  have_package() { in_list "$1" "steam cachyos-gaming-meta mpv vim"; }
  CHOSEN_TOOLS=vim CHOSEN_APPS=steam REMOVE="gaming steam"
  LOG=/dev/null
  remove_apps
  echo "$REMOVE" >"$work/left"
) >/dev/null 2>&1
check "uninstalls it" grep -qx "sudo pacman -Rs --noconfirm cachyos-gaming-meta" "$CALLS"
check "not what is ticked again" no grep -q -- "-Rs .*steam" "$CALLS"
check "keeps what others brought and is wanted" grep -q "sudo pacman -D --quiet --asexplicit .*mpv.* vim steam" "$CALLS"
check "and only once" test -z "$(cat "$work/left")"
save_answers

mkdir -p "$CONFIG/drg"; printf 'keyboard = "latam" # mine\nswap_mac_keys = true\ninvert_mouse_scroll = false\n[wallpapers]\n' >"$CONFIG/drg/settings.toml"
check "the mouse scroll starts inverted" test "$INVERT_SCROLL" = yes
load_answers
check "the settings of the desktop win" test "$DRG_LANGUAGE/$KEYBOARD/$SWAP_KEYS/$INVERT_SCROLL" = es/latam/yes/no
WEATHER="" ; ask_place; check "looks for the city by itself" test "$WEATHER" = auto
asked_place() ( # ANSWERS...
  YES=0 WEATHER="" answers=("$@"); unset HERE
  curl() { echo curl >>"$work/net"; echo Vigo; }
  yesno() { local n; n=$(cat "$work/n"); echo $((n + 1)) >"$work/n"; echo "${answers[n]}"; }
  ui_ask() { echo Lugo; }
  echo 0 >"$work/n"; : >"$work/net"
  ask_place; echo "$WEATHER/$(wc -l <"$work/net")"
)
check "without a yes, nobody is told where you are" test "$(asked_place no)" = Lugo/0
check "with it, the city found" test "$(asked_place yes yes)" = auto/1
check "or another one" test "$(asked_place yes no)" = Lugo/1
WEATHER=Lugo ; ask_place; check "keeps the city" test "$WEATHER" = Lugo
mkdir -p "$work/mac/class/dmi/id"; echo "Apple Inc." >"$work/mac/class/dmi/id/sys_vendor"
SYS="$work/mac"; check "knows a Mac" is_mac; SYS="$work/pc"; check "and what is not" no is_mac

# ── What Mozilla's programs do for everyone ──
defaults="$work/etc/thunderbird/policies/policies.json"
mail_defaults() { ( ETC="$work/etc"; mozilla() { :; }; put() { install -D -m "$1" "$2" "$3"; }; "$@" ); }
holds() { jq -e "$1" "$defaults" >/dev/null; }
mail_defaults forget_mail_defaults
check "without them there is nothing to undo" no test -e "$defaults"
mail_defaults thunderbird
check "Thunderbird stays in the bar" holds '.policies.Preferences["mail.biff.show_tray_icon_always"] == {Value: true, Status: "default"}'
echo '{"policies":{"DisableTelemetry":true,"Preferences":{"mail.x":{"Value":1},"calendar.alarms.show":{"Value":true}}}}' >"$defaults"
mail_defaults thunderbird
check "what others decided there stays" holds '.policies | .DisableTelemetry and .Preferences["mail.x"].Value == 1 and .Preferences["calendar.alarms.show"].Value and (.Preferences | length) == 8'
mail_defaults forget_mail_defaults
check "and only ours goes away" holds '.policies | .DisableTelemetry and (.Preferences | keys) == ["calendar.alarms.show", "mail.x"]'

web="$work/etc/firefox/policies/policies.json"
web_holds() { jq -e "$1" "$web" >/dev/null; }
check "without uBlock Origin there is nothing to uninstall" no mail_defaults app_installed ublock
CHOSEN_APPS="bitwarden ublock" mail_defaults apps >/dev/null 2>&1
check "Firefox gets both extensions" web_holds '.policies.ExtensionSettings | map_values(.installation_mode) == {"{446900e4-71c2-419f-a6a7-df9c091e268b}": "normal_installed", "uBlock0@raymondhill.net": "normal_installed"}'
check "from Mozilla's store" web_holds '.policies.ExtensionSettings["uBlock0@raymondhill.net"].install_url == "https://addons.mozilla.org/firefox/downloads/latest/ublock-origin/latest.xpi"'
check "and knows uBlock Origin is there" mail_defaults app_installed ublock
mail_defaults remove_app ublock >/dev/null
check "unticking uBlock Origin leaves the other one" web_holds '.policies.ExtensionSettings | keys == ["{446900e4-71c2-419f-a6a7-df9c091e268b}"]'
check "whoever had drg before gets it too" in_list ublock "$(YES=1 OFFERED="firefox steam" checklist x firefox "${APPS[@]}")"

# ── Photos and printers ──
: >"$CALLS"
( opens() { echo "$1 $2 $3" >>"$work/opens"; }; OPEN_PDF=firefox OLD_OPEN="firefox thunderbird mpv firefox" CHOSEN_APPS=loupe; open_with; open_with )
check "Loupe opens the photos, and is told once" test "$(grep -c '^loupe  *image/jpeg' "$work/opens")" = 1
names() ( ETC="$work/etc" KEEP="$work/keep"; root() { "$@"; }; local_names )
hosts() { [[ "$(grep ^hosts "$work/etc/nsswitch.conf")" == "$1" ]]; }
printf 'passwd: files\nhosts: mymachines resolve [!UNAVAIL=return] files myhostname dns\n' >"$work/etc/nsswitch.conf"
names; names
check "finds the printers by their name" hosts "hosts: mymachines mdns_minimal [NOTFOUND=return] resolve [!UNAVAIL=return] files myhostname dns"
check "and keeps what there was" grep -q "mymachines resolve" "$work/keep$work/etc/nsswitch.conf"
echo 'hosts: files mdns4_minimal [NOTFOUND=return] dns' >"$work/etc/nsswitch.conf"; names
check "who already had it stays the same" hosts "hosts: files mdns4_minimal [NOTFOUND=return] dns"
( LOG=/dev/null DRY=0; printers ) >/dev/null 2>&1
check "the printers start on their own" grep -qx "sudo systemctl enable --now avahi-daemon.service cups.socket" "$CALLS"

# ── Phones and network folders ──
for p in gvfs-mtp gvfs-afc gvfs-smb gvfs-wsdd gvfs-dnssd; do check "$p comes with the desktop" in_list "$p" "${BASE[*]}"; done
: >"$CALLS"
echo 'hosts: files dns' >"$work/etc/nsswitch.conf"
( LOG=/dev/null DRY=0 CHOSEN_APPS="" ETC="$work/etc" KEEP="$work/keep2"; root() { if [[ "$1" == systemctl ]]; then sudo "$@"; else "$@"; fi; }; network_folders ) >/dev/null 2>&1
check "without printers, other computers are found too" grep -qx "sudo systemctl enable --now avahi-daemon.service" "$CALLS"
check "and by their name" hosts "hosts: files mdns_minimal [NOTFOUND=return] dns"

# ── The ssh agent ──
agent() { # XDG_RUNTIME_DIR SSH_AUTH_SOCK: what the desktop sets
  (cd "$repo/hypr" && env -u SSH_AUTH_SOCK XDG_RUNTIME_DIR="$1" ${2:+SSH_AUTH_SOCK="$2"} "$lua" -e '
    package.loaded.paths = { hypr = "" }
    hl = { env = function(name, value) if name == "SSH_AUTH_SOCK" then print(value) end end }
    dofile("environment.lua")')
}
if lua="$(command -v lua5.4 || command -v lua)"; then
  check "the terminals find the ssh agent" test "$(agent /run/user/1000)" = /run/user/1000/gcr/ssh
  check "and still do when the configuration loads again" test "$(agent /run/user/1000 /run/user/1000/gcr/ssh)" = /run/user/1000/gcr/ssh
  check "but another agent stays" test -z "$(agent /run/user/1000 /tmp/other)"
fi

# ── Docker ──
: >"$CALLS"
( LOG=/dev/null DRY=0 CHOSEN_APPS=docker CHOSEN_WEBAPPS=""; opens() { :; }; apps ) >/dev/null 2>&1
check "Docker comes with Compose" grep -q "sudo pacman -S .* docker docker-compose" "$CALLS"
check "and with its window" grep -qx "Exec=drg-docker" "$HOME/.local/share/applications/drg-docker.desktop"
check "and waits for the first order" grep -qx "sudo systemctl enable --now docker.socket" "$CALLS"
check "nobody becomes root through it" no grep -qE "usermod|gpasswd|groupadd" "$CALLS"

# ── Firewall ──
fire="$work/fire"; wants="$fire/etc/systemd/system/multi-user.target.wants"; mkdir -p "$fire/etc/ufw" "$wants"
echo ENABLED=no >"$fire/etc/ufw/ufw.conf"
wall() ( # COMMAND...: with a ufw that only says yes, and writes down that it is on
  : >"$CALLS"
  LOG=/dev/null DRY=0 ETC="$fire/etc" FIREWALL="$fire/done"
  root() {
    echo "$*" >>"$CALLS"
    case "$1 $2 ${3:-}" in
      "ufw --force enable") [[ -z "${broken:-}" ]] && echo ENABLED=yes >"$ETC/ufw/ufw.conf" ;;
      "ufw disable ") echo ENABLED=no >"$ETC/ufw/ufw.conf" ;;
      "sh -c "*) "$@" ;;
      "sed -i "*) "$@" ;;
    esac
  }
  "$@"
)
called() { grep -qxF -- "$1" "$CALLS"; }
check "the firewall is on by default" in_list firewall "$(YES=1 checklist x - "${APPS[@]}")"
check "and whoever had drg before gets it too" in_list firewall "$(YES=1 OFFERED="firefox steam" checklist x firefox "${APPS[@]}")"
touch "$wants/firewalld.service"; YES=1 CHOSEN_APPS=firewall wall firewall
check "another firewall is left alone" no test -s "$CALLS"
rm "$wants/firewalld.service"; touch "$wants/sshd.service"
CHOSEN_APPS="firewall netbird docker printers qidi" OLD_APPS=- YES=1 wall firewall
check "it turns on" called "ufw --force enable"
check "at every boot" called "systemctl enable ufw.service"
check "with ssh open before that, if it was on" test "$(grep -nE '^ufw allow 22/tcp|^ufw --force' "$CALLS" | cut -d: -f2 | cut -d' ' -f2 | tr '\n' ' ')" = "allow --force "
check "NetBird, Docker and the QIDI printers go on" bash -c 'for r in "in on wt0" "in on docker0" "in on br-+" "in proto udp from 192.168.0.0/16 port 8989 to any port 32768:60999"; do grep -qxF "ufw allow $r comment drg" "$1" || exit 1; done' sh "$CALLS"
CHOSEN_APPS="firewall netbird docker printers qidi" OLD_APPS="firewall" YES=1 wall firewall
v6() { grep -c fe80 <<<"$(ETC="$fire/etc" PROC_IPV6="$1" CHOSEN_APPS=firewall firewall_rules)"; }
check "IPv6 too, where ufw takes it" test "$(v6 "$work")/$(v6 /nowhere)/$(mkdir -p "$fire/etc/default"; echo IPV6=no >"$fire/etc/default/ufw"; v6 "$work")" = 2/0/0
check "a rule is only given once" no grep -q "^ufw allow" "$CALLS"
sends() { grep -cE "^ufw $1 in proto (tcp|udp) from .* to any port 53317" "$CALLS"; }
check "without LocalSend its port stays closed" no grep -q 53317 "$fire/done"
CHOSEN_APPS="firewall localsend" OLD_APPS="firewall" YES=1 wall firewall
check "LocalSend opens it, for the local network only" test "$(sends allow)/$(grep -c 53317 "$CALLS")" = 6/12
CHOSEN_APPS=firewall wall remove_app localsend
check "and it closes when LocalSend goes" test "$(sends "--force delete allow")/$(grep -c 53317 "$fire/done")" = 6/0
CHOSEN_APPS="firewall localsend" OLD_APPS="firewall" YES=1 wall firewall
check "and opens again if it comes back" test "$(sends allow)" = 6
CHOSEN_APPS="" wall remove_app firewall
check "unticking it turns it off, and ufw stays" bash -c 'grep -qx "ufw disable" "$1" && ! grep -q pacman "$1"' sh "$CALLS"
CHOSEN_APPS=firewall OLD_APPS=firewall YES=1 wall firewall
check "an update does not turn on what was turned off by hand" no test -s "$CALLS"
CHOSEN_APPS=firewall OLD_APPS="" YES=1 wall firewall
check "ticking it again does" called "ufw --force enable"
# What Settings calls, with a ufw that keeps its rules in a file.
cat >"$work/bin/ufw" <<'EOF'
#!/bin/sh
echo "ufw $*" >>"$CALLS"
case "$*" in "show added") echo "Added user rules:"; cat "$UFW_RULES" ;; "--force enable") [ -z "${BROKEN:-}" ] ;; esac
EOF
chmod +x "$work/bin/ufw"
helper() { : >"$CALLS"; PATH="$PATH" DRG_ETC="$fire/etc" DRG_PROC_IPV6="$work" DRG_MODULES="$work/none" UFW_RULES="$work/rules" bash <(sed '/^export PATH=/d' "$repo/system/firewall.sh") "$@" 2>/dev/null; }
rm -f "$fire/etc/default/ufw"
printf '%s\n' "ufw allow 22/tcp comment 'drg: ssh'" "ufw allow 'Nginx Full'" "ufw route allow in on x comment 'mine'" >"$work/rules"
echo ENABLED=no >"$fire/etc/ufw/ufw.conf"
check "Settings: without the rules of the installer there is no firewall" test "$(helper show)" = missing
mkdir -p "$fire/etc/drg"; echo on >"$fire/etc/drg/firewall"
check "Settings: off, with its rules" test "$(helper show | head -n2 | paste -sd'|')" = "off|ufw allow 22/tcp comment 'drg: ssh'"
helper change -ssh +8000:8010/udp "-ufw allow 'Nginx Full'" "-ufw route allow in on x comment 'mine'"
check "Settings: closes what it opened" called "ufw --force delete allow 22/tcp"
check "Settings: takes away a rule with a name of two words" called "ufw --force delete allow Nginx Full"
check "Settings: and one between networks" called "ufw --force route delete allow in on x"
check "Settings: a port opens for the local network only" test "$(grep -c '^ufw allow proto udp from .* to any port 8000:8010 comment drg: 8000:8010/udp$' "$CALLS")/$(grep -c '^ufw allow .*8010' "$CALLS")" = 4/4
refused() { ! helper change "$@" && no grep -qv "show added" "$CALLS"; }
for bad in '+0/tcp' '+70000/tcp' '+9:8/tcp' '+80' '+80/tcp;id' '-ufw allow 1' 'reset' '--force'; do check "Settings: refuses $bad, and does nothing else" refused +ssh "$bad"; done
helper change +ssh on; check "Settings: ssh opens before the firewall turns on" test "$(grep -E '^ufw .*(allow 22|enable$)' "$CALLS" | paste -sd'|')" = "ufw allow 22/tcp comment drg: ssh|ufw --force enable"
BROKEN=1 helper change on; check "Settings: with the kernel just updated, it waits for the restart" test "$?/$(cat "$fire/etc/ufw/ufw.conf")" = 3/ENABLED=yes
rm "$work/bin/ufw"; hash -r
echo ENABLED=no >"$fire/etc/ufw/ufw.conf"; rm "$fire/done" "$wants/sshd.service"
uname() { echo 0-gone; }
broken=1 CHOSEN_APPS=firewall OLD_APPS=- wall firewall 2>/dev/null
check "with the kernel just updated, it waits for the restart" grep -qx ENABLED=yes "$fire/etc/ufw/ufw.conf"
unset -f uname
check "and without an ssh server its port stays closed" no grep -q "22/tcp" "$CALLS"

# ── The picture of the boot screen ──
# What Settings calls, in a system of its own where making the startup files only notes it down.
boot="$work/boot"; ply="$boot/usr/share/plymouth/themes/drg"
mkdir -p "$ply" "$boot/boot" "$work/bootbin"; cp "$repo"/system/plymouth/* "$ply/"
printf '#!/bin/sh\necho "${PLY:-drg}"\n' >"$work/bootbin/plymouth-set-default-theme"
printf '#!/bin/sh\necho "made with $(cd "$PLYDIR" && echo own-*)" >>"$CALLS"\n[ -z "${BROKEN:-}" ] || [ "$(wc -l <"$CALLS")" -gt 1 ]\n' >"$work/bootbin/limine-mkinitcpio"
chmod +x "$work"/bootbin/*
picture() { : >"$CALLS"; PATH="$work/bootbin:$PATH" DRG_ROOT="$boot" PLYDIR="$ply" bash <(sed '/^export PATH=/d' "$repo/system/boot-image.sh") "$@" 2>/dev/null; }
logo="$repo/system/plymouth/logo.png"
picture set picture <"$logo"; check "a picture goes beside the logo" test "$?/$(cat "$CALLS")" = "0/made with own-picture.png"
check "and the logo stays as it was" cmp -s "$logo" "$ply/logo.png"
BROKEN=1 picture set logo <"$repo/system/plymouth/dot.png"
check "if the startup files fail, the one before comes back, and they are made again" test "$?/$(paste -sd'|' "$CALLS")" = "1/made with own-logo.png|made with own-picture.png"
check "being the same one" cmp -s "$logo" "$ply/own-picture.png"
unchanged() { [[ ! -s "$CALLS" ]] && cmp -s "$logo" "$ply/own-picture.png" && [[ ! -e "$ply/own-logo.png" ]]; }
echo junk | picture set picture; check "what is no PNG changes nothing" test "$?" = 2; check "nothing at all" unchanged
head -c 5000 "$logo" | picture set logo; check "nor does half a PNG" test "$?" = 2; check "nothing either" unchanged
{ cat "$logo"; head -c 9000000 /dev/zero; tail -c 12 "$logo"; } | picture set picture; check "nor one too big" test "$?" = 2; check "and it stays" unchanged
{ head -c 16 "$logo"; printf '\0\0\377\377'; tail -c +21 "$logo"; } | picture set picture; check "nor one too wide" test "$?" = 2
PLY=spinner picture set default; check "with another boot screen it touches nothing" test "$?" = 3; check "not even the picture" unchanged
truncate -s 900T "$boot/boot/initramfs-linux.img" 2>/dev/null || truncate -s 8T "$boot/boot/initramfs-linux.img"
picture set default; check "without room it touches nothing" test "$?" = 4; check "and the picture stays" unchanged
rm "$boot/boot/initramfs-linux.img"
picture set default; check "the logo of drg comes back" test "$?/$(cat "$CALLS")/$(cd "$ply" && echo own-*)" = "0/made with own-*/own-*"
for bad in ../x "picture logo" ""; do picture set "$bad" <"$logo"; check "refuses \"$bad\"" test "$?" = 2; done
check "the password is ready before any picture is read" awk '/SetDisplayPasswordFunction/ { ready = 1 } /own-(logo|picture)\.png"\)/ { if (!ready) exit 1; seen = 1 } END { exit !seen }' "$repo/system/plymouth/drg.script"

# ── Pika Backup ──
: >"$CALLS"
( LOG=/dev/null DRY=0 CHOSEN_APPS=pika CHOSEN_WEBAPPS=""; opens() { :; }; apps ) >/dev/null 2>&1
check "Pika Backup comes from the repositories" grep -qx "sudo pacman -S --needed --noconfirm pika-backup" "$CALLS"
check "also for whoever had drg before" in_list pika "$(YES=1 OFFERED="firefox steam" checklist x firefox "${APPS[@]}")"
check "unticking it uninstalls it" test "$(app_packages pika)" = pika-backup

# ── AutoFirma ──
sign() ( have_package() { false; }; LOG=/dev/null DRY=0 CHOSEN_APPS="$1" CHOSEN_WEBAPPS="" BIN="$work/local"; opens() { :; }; archlinux-java() { echo "$java"; }; apps 2>&1 )
mkdir -p "$work/local"; printf '#!/bin/sh\necho "autofirma $*" >>"$CALLS"\n' >"$work/local/autofirma"; chmod +x "$work/local/autofirma"
: >"$CALLS"; java="java-26-openjdk/jre"; sign autofirma >"$work/signs"
check "AutoFirma is not offered as recommended" no in_list autofirma "$(YES=1 checklist x - "${APPS[@]}")"
check "it comes with the program of the FNMT" grep -qx "paru -S .* configuradorfnmt autofirma" "$CALLS"
check "with the way to the certificates of Firefox" grep -q "sudo install .* $repo/system/autofirma.sh $work/local/autofirma" "$CALLS"
check "and gets ready to talk to it" grep -qx "autofirma -help" "$CALLS"
check "a new Java needs no warning" no grep -q "Java 22" "$work/signs"
java="java-17-openjdk"; check "an old one does" grep -q "Java 22" <<<"$(sign autofirma)"
asks_for() { # what AutoFirma gets with that home
  env -u XDG_CONFIG_HOME HOME="$1" DRG_AUTOFIRMA="$work/shows" "$repo/system/autofirma.sh" "afirma://x y"
}
# shellcheck disable=SC2016
printf '#!/bin/bash\necho "$AFIRMA_NSS_PROFILES_INI|$1|$(env | grep -c "^es.gob.*=true$")"\n' >"$work/shows"; chmod +x "$work/shows"
mkdir -p "$work/fox/.config/mozilla/firefox" "$work/fox/.mozilla"; touch "$work/fox/.config/mozilla/firefox/profiles.ini"
check "a new Firefox: it is told where" test "$(asks_for "$work/fox")" = "$work/fox/.config/mozilla/firefox/profiles.ini|afirma://x y|1"
mkdir -p "$work/fox/.mozilla/firefox"; touch "$work/fox/.mozilla/firefox/profiles.ini"
check "one from before: it already knows" test "$(asks_for "$work/fox")" = "|afirma://x y|0"

# ── Links and backups ──
mkdir -p "$CONFIG/hypr"; echo mine >"$CONFIG/hypr/hyprland.conf"
link "$repo/hypr" "$CONFIG/hypr" >/dev/null; link "$repo/hypr" "$CONFIG/hypr" >/dev/null
check "links the configuration" test "$(readlink "$CONFIG/hypr")" = "$repo/hypr"
helpers="$CONFIG/xfce4/helpers.rc"
terminal; terminal
check "Thunar opens kitty, and is told once" test "$(cat "$helpers")" = "TerminalEmulator=kitty"
printf 'WebBrowser=firefox' >"$helpers"; terminal
check "beside what was there" test "$(cat "$helpers")" = $'WebBrowser=firefox\nTerminalEmulator=kitty'
echo 'TerminalEmulator=alacritty' >"$helpers"; terminal
check "and another terminal, if chosen, stays" test "$(cat "$helpers")" = "TerminalEmulator=alacritty"
marks="$CONFIG/gtk-3.0/bookmarks"
places() ( # DOWNLOAD DOCUMENTS
  names=("$@")
  xdg-user-dir() { if [[ "$1" == DOWNLOAD ]]; then echo "${names[0]}"; else echo "${names[1]}"; fi; }
  sidebar
)
mkdir -p "$HOME/Development" "$HOME/Mis descargas" "$HOME/Documents" "$CONFIG/gtk-3.0"
printf 'file:///mnt/nas NAS\nfile://%s/Documents Papers' "$HOME" >"$marks"
(DRY=1; places "$HOME/Mis descargas" "$HOME/Documents") >/dev/null
check "a dry run leaves the folders of Thunar as they are" test "$(wc -l <"$marks")" = 1
places "$HOME" "$HOME/Documents"
check "Thunar gets the folders, after those there were" test "$(cat "$marks")" = "$(printf 'file:///mnt/nas NAS\nfile://%s/Documents Papers\nfile://%s/Development' "$HOME" "$HOME")"
places "$HOME/Mis descargas" "$HOME/Documents"
check "with the name they have in each language" test "$(tail -n1 "$marks")" = "file://$HOME/Mis%20descargas"
echo 'file:///mnt/nas NAS' >"$marks"; places "$HOME/Mis descargas" "$HOME/Documents"
check "and one that was taken away does not come back" test "$(cat "$marks")" = "file:///mnt/nas NAS"
fish() { :; }
mkdir -p "$CONFIG/fish"
echo 'source /usr/share/cachyos-fish-config/cachyos-config.fish' >"$CONFIG/fish/config.fish"
greeting; greeting
check "the greeting of the terminal goes in once" test "$(grep -c 'system/drg.fish' "$CONFIG/fish/config.fish")" = 1
printf 'function fish_greeting\nend\n' >"$CONFIG/fish/config.fish"
greeting
check "and never over one of your own" no grep -q drg.fish "$CONFIG/fish/config.fish"
printf 'pkgbase = x-bin\n\tpkgver = 1.2\n\tpkgrel = 3\n' >"$work/srcinfo"
current() (
  have_version="$1"
  pacman() { echo "x-bin $have_version"; }
  aur_current x-bin "$work/srcinfo"
)
check "AUR: the same version is not built again" current 1.2-3
check "AUR: a new one is" no current 1.2-2
: >"$CALLS"
(have_package() { [[ "$1" == a-bin ]]; }; aur_app a-bin b-bin)
check "AUR: only what is missing is installed without showing it" grep -qx "paru -S --needed --noconfirm --skipreview b-bin" "$CALLS"

# ── New versions from the AUR ──
g() { git -c user.name=x -c user.email=x@x -c init.defaultBranch=main -c commit.gpgsign=false -c tag.gpgsign=false "$@"; }
aur="$work/aur"; p="$aur/x-base.git"; mkdir -p "$aur"; g init -q "$p"
version_is() { # VERSION PKGBUILD
  printf 'pkgbase = x-base\n\tpkgver = %s\n\tpkgrel = 1\n\tdepends = zlib>=1\n\toptdepends = no: it\n\tmakedepends_x86_64 = go\n' "$1" >"$p/.SRCINFO"
  printf '%s\n' "$2" >"$p/PKGBUILD"
  g -C "$p" add -A; g -C "$p" commit -qm x
}
version_is 1 "first"; version_is 2 "have it"; version_is 2 "$(printf 'quietly\e[8m')"; version_is 3 "three"; version_is 2 "went back"; version_is 4 "newest"
echo '{"pending":[{"name":"x-bin","aur":true},{"name":"--evil","aur":true},{"name":"mine","aur":true},{"name":"vim","aur":false}]}' >"$work/pending.json"
updates_aur() ( # yes|no
  : >"$CALLS"; rm -f "$work/shown"
  CHOSEN_APPS=x YES=1 AUR="$aur" DRG_PENDING="$work/pending.json" NOTES=()
  answer="$1"
  app_packages() { echo x-bin; }
  curl() { echo '{"results":[{"PackageBase":"x-base"}]}'; }
  pacman() {
    case "$1" in
      -Q) echo "$2 2-1" ;;
      -T) shift; echo "needs $*" >>"$CALLS"; echo go ;;
      -Qpq) basename "$2" .pkg.tar.zst ;;
    esac
  }
  env() { echo "build ${*: -2}" >>"$CALLS"; mkdir -p "$XDG_CACHE_HOME/drg/aur/x-base/drg-built"; touch "$XDG_CACHE_HOME/drg/aur/x-base/drg-built/"{x-bin,x-debug}.pkg.tar.zst; }
  aur_can_ask() { [[ "$answer" != nobody ]]; }
  aur_show() { cat >"$work/shown"; }
  aur_agrees() { [[ "$answer" == yes ]]; }
  XDG_CACHE_HOME="$work/cache"
  aur_updates; printf '%s\n' "${NOTES[@]}" >"$work/notes"
) >/dev/null 2>&1
updates_aur yes
check "AUR: shows what changed since the installed version" grep -qx -- "+newest" "$work/shown"
check "AUR: and what was changed without a new number" grep -q -- "^-have it" "$work/shown"
check "AUR: a number that goes back does not hide anything" no grep -q "went back" "$work/shown"
check "AUR: not what was there before" no grep -q "first" "$work/shown"
check "AUR: what it needs comes before building" grep -qx "sudo pacman -S --needed --noconfirm --asdeps go" "$CALLS"
check "AUR: optional things are not needed" grep -qx "needs go zlib>=1" "$CALLS"
check "AUR: sudo is closed right before building" test "$(grep -B1 '^build' "$CALLS" | head -n1)" = "sudo -k"
check "AUR: installs with the password, and only what was there" grep -qx "sudo -k pacman -U --noconfirm $work/cache/drg/aur/x-base/drg-built/x-bin.pkg.tar.zst" "$CALLS"
check "AUR: says which ones are not ours" grep -q "mine" "$work/notes"
updates_aur no
check "AUR: a no builds nothing" no grep -qE '^(build|sudo)' "$CALLS"
updates_aur nobody
check "AUR: with nobody to ask, neither" no test -s "$CALLS"
check "AUR: nothing hides from the terminal" test "$(printf '+a\e[8mb\u202e\n' | (have() { false; }; aur_show))" = $'\e[32m+a[8mb?\e[0m'

# ── Signed versions ──
if command -v ssh-keygen >/dev/null; then
  for k in good bad; do ssh-keygen -q -t ed25519 -N '' -f "$work/key-$k"; done
  origin="$work/origin"; g init -q "$origin"; echo '/target' >"$origin/.gitignore"; g -C "$origin" add -A; g -C "$origin" commit -qm 1
  g clone -q "$origin" "$work/clone"
  signed() { g -C "$origin" -c gpg.format=ssh -c user.signingkey="$work/key-$2" tag -s -m x "$1"; }
  more() { g -C "$origin" commit -q --allow-empty -m "$1"; }
  at() { git -C "$work/clone" log -1 --format=%s; }
  have() { [[ "$1" != gh ]] && command -v "$1" >/dev/null 2>&1; }
  SIGNERS="$work/signers"
  more 2; newest "$work/clone"
  check "without signers it takes the latest" test "$(at)" = 2
  echo "drg $(cut -d' ' -f1,2 "$work/key-good.pub")" >"$SIGNERS"
  more 3; newest "$work/clone"
  check "with them, not what has no signature" test "$?/$(at)" = 0/2
  signed v2026.1.9 good; more 4; signed v2026.1.10 good; more 5; signed v2027.1.1 bad; more 6; g -C "$origin" tag v2028.1.1
  newest "$work/clone"
  check "but the highest good version, past the bad ones" test "$(at)" = 4
  git -C "$origin" update-ref refs/tags/v2029.1.1 "$(git -C "$origin" rev-parse refs/tags/v2026.1.9)"
  check "an old one does not pass for a new one" test "$(newest "$work/clone"; newest_signed "$work/clone")" = v2026.1.10
  echo "drg $(cut -d' ' -f1,2 "$work/key-bad.pub") x" >"$SIGNERS"; git -C "$work/clone" tag -d v2027.1.1 >/dev/null
  git -C "$origin" tag -d v2027.1.1 >/dev/null
  check "and if none is good it says so" no newest "$work/clone"
  # Publishing one.
  g clone -q --bare "$origin" "$work/public.git"; g clone -q "$work/public.git" "$work/mine"; mkdir -p "$work/mine/system"
  cp "$repo/system/release.sh" "$work/mine/system/"
  release() { HOME="$HOME" DRG_KEY="$work/key-good" GIT_AUTHOR_NAME=x GIT_AUTHOR_EMAIL=x@x GIT_COMMITTER_NAME=x GIT_COMMITTER_EMAIL=x@x "$work/mine/system/release.sh" "$@" >/dev/null 2>&1; }
  check "release: not without the list of signers" no release
  release --key
  check "release: --key writes it" grep -q "$(cut -d' ' -f2 "$work/key-good.pub")" "$work/mine/system/signers"
  check "release: not with changes left to commit" no release
  g -C "$work/mine" add -A; g -C "$work/mine" commit -qm 7
  check "release: nor to push" no release
  g -C "$work/mine" push -q
  check "release: then it goes out" release
  check "release: twice in a day, too" release
  SIGNERS="$work/mine/system/signers"; git -C "$work/clone" remote set-url origin "$work/public.git"
  newest "$work/clone"
  check "and the computers take it" test "$(at)" = 7
  SIGNERS=/nowhere; unset -f have; source "$repo/install.sh"; set +e; load_answers
else
  echo "skipped: ssh-keygen is missing"
fi

# ── The keyboard rules of the system ──
rules() (
  ETC="$work/etc-$1" KEEP="$work/kept-$1"
  sudo() { if [[ "$1" == install ]]; then command install -D -m "$8" "${@: -2}"; else "$@"; fi; }
  mkdir -p "$ETC/xkb/rules"; [[ -z "$2" ]] || printf '%s\n' "$2" >"$ETC/xkb/rules/evdev"
  keyboard_rules; keyboard_rules
  grep -q drg:swap_mac_keys "$ETC/xkb/rules/evdev" || echo missing
  forget_keyboard_rules; cat "$ETC/xkb/rules/evdev" 2>/dev/null
)
check "uninstalling brings back the keyboard rules of before" test "$(rules theirs "mine")" = mine
check "and leaves none if there were none" test -z "$(rules none "")"
check "nor ours, from an older version" test -z "$(rules old "  drg:swap_mac_keys = x")"

# ── QIDI Studio's file ──
sum=$(printf x | sha256sum | cut -d' ' -f1)
check "QIDI: the address and its sum" test "$(echo '{"assets":[{"browser_download_url":"u/a.AppImage","digest":"sha256:1"},{"browser_download_url":"u/b_24.AppImage","digest":"sha256:'"$sum"'"}]}' | qidi_file)" = "u/b_24.AppImage $sum"
downloads_qidi() (
  rm -rf "$HOME/.local/share/drg/qidi"
  curl() { case "$*" in *api.github*) echo '{"assets":[{"browser_download_url":"https://github.com/QIDITECH/QIDIStudio/a.AppImage","digest":'"$1"'}]}' ;; *) while [[ "$1" != -o ]]; do shift; done; printf x >"$2" ;; esac; }
  digest="$1"; eval "$(declare -f curl | sed 's/"\$1"'"'"'}]/"$digest"'"'"'}]/')"
  qidi; test -e "$HOME/.local/share/drg/qidi/QIDIStudio.AppImage"
) >/dev/null 2>&1
check "QIDI: a good download stays" downloads_qidi "\"sha256:$sum\""
check "QIDI: a changed one does not" no downloads_qidi "\"sha256:${sum//[0-9]/0}\""
check "QIDI: nor one without a sum" no downloads_qidi null

# ── The daily look at the updates ──
daily() ( # TRACKER
  rm -rf "$work/daily"; mkdir -p "$work/daily/var/lib/drg"
  mkdir -p "$work/daily-bin"; printf '#!/bin/sh\nexit 0\n' | tee "$work/daily-bin/pacman" >"$work/daily-bin/vercmp"; chmod +x "$work"/daily-bin/*
  PATH="$work/daily-bin:$PATH" DRG_ROOT="$work/daily" DRG_TRACKER="file://$1" bash "$repo/system/updates.sh" >/dev/null 2>&1
  jq -r .blind "$work/daily/var/lib/drg/updates.json"
)
echo '[]' >"$work/tracker.json"; echo '<html>' >"$work/broken.json"
check "says when the security list does not answer" test "$(daily /nowhere)" = true
check "or answers something else" test "$(daily "$work/broken.json")" = true
check "and nothing when it does" test "$(daily "$work/tracker.json")" = false

# ── The health of the computer ──
body="$work/health"; mkdir -p "$body/bin"
# Each disk answers with its file, and with how smartctl would end.
cat >"$body/bin/smartctl" <<'EOF2'
#!/bin/sh
for disk; do :; done
cat "$DRG_ROOT/answers/${disk##*/}" 2>/dev/null || exit 2
case "$*" in *standby,200*) [ ! -e "$DRG_ROOT/asleep" ] || exit 200 ;; esac
EOF2
cat >"$body/bin/fwupdmgr" <<'EOF2'
#!/bin/sh
echo "fwupdmgr $*" >>"$CALLS"
case "$1" in get-updates) cat "$DRG_ROOT/answers/fwupd"; exit "$(cat "$DRG_ROOT/answers/fwupd-code")" ;; esac
EOF2
printf '#!/bin/sh\nexit 3\n' >"$body/bin/systemctl"; chmod +x "$body"/bin/*
mkdir -p "$body/answers"
answer() { # DISK JSON [REMOVABLE]
  mkdir -p "$body/sys/block/$1/device"; echo "${3:-0}" >"$body/sys/block/$1/removable"; echo "serial-of-$1" >"$body/sys/block/$1/device/wwid"
  echo "$2" >"$body/answers/$1"
}
ata() { # ROTATION PASSED 5 187 197
  printf '{"model_name":"M","rotation_rate":%s,"smart_status":{"passed":%s},"ata_smart_attributes":{"table":[{"id":5,"raw":{"value":1,"string":"%s (1 2)"}},{"id":187,"raw":{"string":"%s"}},{"id":197,"raw":{"string":"%s"}}]}}' "$@"
}
nvme() { # WARNING USED ERRORS
  printf '{"model_name":"N","smart_status":{"passed":%s},"nvme_smart_health_information_log":{"critical_warning":%s,"percentage_used":%s,"media_errors":%s},"power_on_time":{"hours":7}}' "$([[ "$1" == 0 ]] && echo true || echo false)" "$@"
}
answer sda "$(ata 7200 true 0 0 0)"; answer sdb "$(ata 5400 true 3 0 2)"; answer sdc "$(ata 7200 false 0 0 0)"
answer sdd "$(ata 0 true 4 0 1)"; answer sde "$(ata 0 true 4 2 1)"; answer sdf '{"smartctl":{"exit_status":1}}'; answer sdg "$(ata 0 true 0 0 0)" 1
answer nvme0n1 "$(nvme 0 12 0)"; answer nvme1n1 "$(nvme 1 50 0)"; answer nvme2n1 "$(nvme 2 50 0)"; answer nvme3n1 "$(nvme 0 104 0)"; answer nvme4n1 "$(nvme 0 1 6)"; answer zram0 '{}'
echo '{"Devices":[{"Name":"Webcam","DeviceId":"d","Vendor":"ACME","Version":"1.2.2","Releases":[{"Version":"1.2.4"},{"Version":"1.2.3","Urgency":"high"}]},{"Name":"Old","Releases":[]}]}' >"$body/answers/fwupd"; echo 0 >"$body/answers/fwupd-code"
doctor() { PATH="$body/bin:$PATH" DRG_ROOT="$body" bash "$repo/system/health.sh"; }
says_health() { jq -rc "$1" "$body/var/lib/drg/health.json"; }
: >"$CALLS"; doctor
check "each disk in its state" test "$(says_health '[.disks[] | "\(.name)=\(.state)"] | join(" ")')" = "nvme0n1=ok nvme1n1=failing nvme2n1=ok nvme3n1=worn nvme4n1=errors sda=ok sdb=errors sdc=failing sdd=ok sde=errors sdf=unknown"
check "with its errors" test "$(says_health '[.disks[] | select(.errors > 0) | .errors] | join(" ")')" = "6 5 2"
check "without telling the serial numbers" no grep -q serial "$body/var/lib/drg/health.json"
check "the newest firmware, and whether any is urgent" test "$(says_health '.firmware | map([.name, .old, .new, .urgent])')" = '[["Webcam","1.2.2","1.2.4",true]]'
check "looking never installs firmware" test "$(awk '{ print $2 }' "$CALLS" | paste -sd' ')" = "refresh get-updates quit"
touch "$body/asleep"; echo '{"smartctl":{"exit_status":200}}' | tee "$body/answers/sdb" >"$body/answers/sdz"; mkdir -p "$body/sys/block/sdz"
echo '{"Error":{}}' >"$body/answers/fwupd"; echo 1 >"$body/answers/fwupd-code"; doctor
check "a disk that sleeps keeps what was known" test "$(says_health '[.disks[] | select(.name == "sdb" or .name == "sdz") | .state] | join(" ")')" = "errors asleep"
check "and so does the firmware if fwupd does not answer" test "$(says_health '[.firmware_failed, (.firmware | length)]')" = "[true,1]"
echo 2 >"$body/answers/fwupd-code"; doctor
check "nothing to do is not a failure" test "$(says_health '[.firmware_failed, (.firmware | length)]')" = "[false,0]"
sharing() ( # FILE: what fwupd.conf ends like, after two times and the way back
  ETC="$work/fw-$1" KEEP="$work/fw-kept-$1"; sudo() { "$@"; }
  mkdir -p "$ETC/fwupd"; printf '%b' "$2" >"$ETC/fwupd/fwupd.conf"
  quiet_fwupd; quiet_fwupd; paste -sd'|' "$ETC/fwupd/fwupd.conf"
  put_back "$ETC/fwupd/fwupd.conf"; paste -sd'|' "$ETC/fwupd/fwupd.conf"
)
check "fwupd does not share with the network, and goes back to how it was" test "$(sharing a '[fwupd]\n# x\n' | paste -sd' ')" = "[fwupd]|P2pPolicy=nothing|# x [fwupd]|# x"
check "unless somebody chose it" test "$(sharing b '[fwupd]\nP2pPolicy=metadata\n' | head -n1)" = "[fwupd]|P2pPolicy=metadata"

# ── Swipes under the lock screen ──
if lua=$(command -v lua5.4 || command -v lua); then
  cat >"$work/swipe.lua" <<'EOF2'
local done = 0
hl = { dsp = setmetatable({ window = { fullscreen = function() end }, workspace = { toggle_special = function() end }, exec_cmd = function() end }, {}),
  dispatch = function() done = done + 1 end, gesture = function(g) if type(g.action) == "table" and g.direction == "up" then swipe = g.action end end }
package.loaded.theme = { gestures = { three_up = "apps" } }
require("gestures")
swipe.start(); swipe.update({ delta = { x = 0, y = -50 } }); swipe.finish({})
print(done)
EOF2
  swipes() { XDG_RUNTIME_DIR="$work/run" WAYLAND_DISPLAY=wayland-1 LUA_PATH="$repo/hypr/?.lua" "$lua" "$work/swipe.lua"; }
  mkdir -p "$work/run/drg"
  check "a swipe does its job" test "$(swipes)" = 1
  cp "$(command -v sleep)" "$work/drg"; "$work/drg" 60 & holder=$!
  until [[ "$(cat "/proc/$holder/comm")" == drg ]]; do sleep 0.05; done
  printf %s "$holder" >"$work/run/drg/lock-wayland-1"
  check "but not with the screen locked" test "$(swipes)" = 0
  kill "$holder"; wait "$holder" 2>/dev/null
  check "and again once it is open" test "$(swipes)" = 1
fi

mkdir -p "$CONFIG/gtk-3.0"
echo '@import url("noctalia.css");' >"$CONFIG/gtk-3.0/gtk.css"
set_aside "$CONFIG/gtk-3.0/gtk.css" >/dev/null
check "keeps the colors of the previous desktop aside" grep -qs noctalia "$CONFIG"/gtk-3.0/gtk.css.before-drg-*
check "and out of the way" no test -e "$CONFIG/gtk-3.0/gtk.css"
check "keeps the previous one, once" test "$(cat "$CONFIG"/hypr.before-drg-*/hyprland.conf)" = mine

# ── What goes wrong is said in the language chosen ──
mkdir -p "$work/spanish/.config/drg"
echo DRG_LANGUAGE=es >"$work/spanish/.config/drg/install.conf"
says() { HOME="$1" "$repo/install.sh" --what 2>&1; }
check "an unknown option, in English" bash -c 'grep -qF "I do not know --what. Try --help." <<<"$1"' sh "$(says "$work/nobody")"
check "and in Spanish" bash -c 'grep -qF "No conozco --what. Prueba --help." <<<"$1"' sh "$(says "$work/spanish")"

# ── Dry run of everything ──
if ((EUID != 0)); then
  : >"$CALLS"
  check "the whole dry run ends well" bash -c 'HOME="$2/new" "$1/install.sh" --yes --dry-run >"$2/dry" 2>&1' sh "$repo" "$work"
  check "the ssh agent starts with the session" grep -q "systemctl --user enable --now gcr-ssh-agent.socket" "$work/dry"
  check "the equalizer is ready for whoever chooses it" grep -q "ln .*$repo/system/drg-equalizer.service .*/systemd/user/drg-equalizer.service" "$work/dry"
  check "a dry run calls nothing" no grep -qE '^(sudo|cargo|paru|systemctl)' "$CALLS"
  check "a dry run of an update, too" bash -c 'HOME="$2/new" "$1/install.sh" --update --dry-run >"$2/dry2" 2>&1' sh "$repo" "$work"
  check "nothing is called there either" no grep -qE '^(sudo|cargo|paru|systemctl)' "$CALLS"
  : >"$work/snapper"; printf '#!/bin/sh\n' | tee "$work/bin/snapper" >"$work/bin/limine-snapper-restore"; chmod +x "$work/bin/snapper" "$work/bin/limine-snapper-restore"
  copies() { HOME="$work/new" DRG_SNAPPER="$1" "$repo/install.sh" "$2" --dry-run 2>&1; }
  copies "$work/snapper" --update >"$work/dry3"
  check "an update copies the system before anything else" bash -c 'grep -m1 "^  + " "$1" | grep -q "snapper .*create"' sh "$work/dry3"
  check "without snapper there is no copy" no grep -q 'snapper .*create' "$work/dry2"
  check "goes back with the tool of the boot menu" bash -c 'grep -q "sudo limine-snapper-restore" <<<"$1"' sh "$(copies "$work/snapper" --undo)"
  check "and says so when there is nowhere to go back" no copies "$work/none" --undo
  check "ONLYOFFICE comes by default" grep -q onlyoffice-bin "$work/dry"
  check "and LocalSend" grep -qE "pacman .* localsend$" "$work/dry"
  check "and LibreOffice only if it is chosen" no grep -q libreoffice "$work/dry"
  check "the dry run includes the Claude app" grep -q claude-desktop/build.sh "$work/dry"
fi

# ── The Claude app: only what Anthropic signed gets in ──
if command -v gpg >/dev/null; then
  export GNUPGHOME="$work/gnupg"; mkdir -m 700 "$GNUPGHOME"
  gpg --batch --quiet --passphrase '' --quick-gen-key good rsa2048 sign never 2>/dev/null
  gpg --batch --quiet --passphrase '' --quick-gen-key bad rsa2048 sign never 2>/dev/null
  print_of() { gpg --batch --with-colons --list-keys "$1" | awk -F: '$1 == "fpr" { print $10; exit }'; }
  r="$work/repo"; s="$r/apt/stable"; d="$s/dists/stable"
  mkdir -p "$d/main/binary-amd64" "$s/pool/main/c/claude-desktop"
  sum=$(printf 'the package' | tee "$s/pool/main/c/claude-desktop/claude-desktop_1.10.0_amd64.deb" | sha256sum | cut -d' ' -f1)
  for v in 1.9.0 1.10.0; do
    printf 'Package: claude-desktop\nVersion: %s\nFilename: pool/main/c/claude-desktop/claude-desktop_%s_amd64.deb\nSHA256: %s\n\n' "$v" "$v" "$sum"
  done >"$d/main/binary-amd64/Packages"
  sign() {
    { echo "Origin: test"; echo "SHA256:"; echo " $(sha256sum "$d/main/binary-amd64/Packages" | cut -d' ' -f1) 1 main/binary-amd64/Packages"; } >"$d/Release"
    gpg --batch --yes --quiet -u "$1" --armor --detach-sign --output "$d/Release.gpg" "$d/Release" 2>/dev/null
  }
  gpg --batch --armor --export good bad >"$r/key.asc" 2>/dev/null
  # shellcheck disable=SC2016
  printf '#!/bin/sh\necho "makepkg $CLAUDE_VERSION $CLAUDE_SHA256 $CLAUDE_DEB" >>"$CALLS"\n' >"$work/bin/makepkg"
  chmod +x "$work/bin/makepkg"
  claude() { CLAUDE_REPO="file://$r" CLAUDE_FINGERPRINT="$(print_of good)" "$repo/system/claude-desktop/build.sh" >/dev/null 2>&1; }
  sign good; : >"$CALLS"
  check "Claude: a good signature goes in" claude
  check "Claude: picks the newest version" grep -q "makepkg 1.10.0 $sum file://$s/pool" "$CALLS"
  sign bad; : >"$CALLS"
  check "Claude: another key stays out" no claude
  sign good; echo >>"$d/main/binary-amd64/Packages"
  check "Claude: a changed list stays out" no claude
  check "Claude: nothing was built then" no grep -q makepkg "$CALLS"
  gpgconf --kill all 2>/dev/null
fi

echo
if ((failures)); then echo "$failures failed"; exit 1; fi
echo "all good"
