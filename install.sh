#!/usr/bin/env bash
# Installs drg on Arch or CachyOS. It can be run as many times as you like: it updates
# what is there and never deletes your settings.
#
#   ./install.sh              everything: asks, installs, builds and configures
#   ./install.sh --apps       only the questions about applications
#   ./install.sh --yes        without questions: the last answers, or the recommended ones
#   ./install.sh --update     newest version of everything: system, AUR, applications and drg
#   ./install.sh --undo       goes back to a copy of the system from before an update
#   ./install.sh --dry-run    says what it would do, without touching anything
#   ./install.sh --uninstall  goes back to how it was before; applications stay

# The "sh -c" pieces expand their own variables.
# shellcheck disable=SC2016
set -euo pipefail

REPO="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
CONFIG="${XDG_CONFIG_HOME:-$HOME/.config}"
ANSWERS="$CONFIG/drg/install.conf"
SHARE=/usr/local/share/drg
SNAPPER="${DRG_SNAPPER:-/etc/snapper/configs/root}"
KEEP=/etc/drg/before # how things were, for --uninstall
ETC=/etc
BIN=/usr/local/bin
SYS="${DRG_SYS:-/sys}"
UPDATES=/usr/local/lib/drg/updates.sh
HEALTH=/usr/local/lib/drg/health.sh
SIGNERS="${DRG_SIGNERS:-/etc/drg/signers}" # who may sign a new version: system/release.sh
AUR="${DRG_AUR:-https://aur.archlinux.org}"
WAKE_CPUS=/usr/local/lib/drg/wake-cpus.sh
FIREWALL_HELPER=/usr/local/lib/drg/firewall.sh
BOOT_IMAGE=/usr/local/lib/drg/boot-image.sh
FIREWALL_POLICY=/usr/share/polkit-1/actions/com.ssdragons.drg.policy
CAMERA=/usr/local/lib/drg/camera.sh
DOCKER_HELPER=/usr/local/lib/drg/docker
CAMERA_RULES=/etc/udev/rules.d/72-drg-camera.rules
DEVICE_RULES=/etc/udev/rules.d/72-drg-devices.rules
# In place of the file with the same name in the package.
LIGHTS_RULES=/etc/udev/rules.d/60-openrgb.rules
OPENRGB_RULES=/usr/lib/udev/rules.d/60-openrgb.rules
LIGHTS=/etc/systemd/system/drg-lights.service
WAKE_CPUS_CONF=/etc/systemd/system/systemd-suspend.service.d/drg-wake-cpus.conf
BINARIES=(drg drg-shell drg-scene drg-lock drg-greeter drg-docker)

DRY=0 YES=0 WHAT=all
WARNINGS=() NOTES=()

# shellcheck source=system/ui.sh
source "$REPO/system/ui.sh"

# ── What it installs ───────────────────────────────────────────────────────
# Without these there is no desktop.
BASE=(
  git openssh hyprland hypridle hyprlock hyprsunset hyprpolkitagent
  xdg-desktop-portal-hyprland xdg-desktop-portal-gtk xdg-user-dirs xdg-utils
  gvfs-mtp gvfs-afc gvfs-smb gvfs-wsdd gvfs-dnssd avahi nss-mdns # phones and network folders, in Thunar
  kitty thunar gvfs tumbler thunar-archive-plugin file-roller 7zip unrar
  pipewire pipewire-pulse pipewire-alsa wireplumber libpulse playerctl mpv yt-dlp
  brightnessctl grim slurp swappy wf-recorder tesseract tesseract-data-eng tesseract-data-spa wl-clipboard cliphist jq libnotify fastfetch
  smartmontools fwupd # the health of the disks, and firmware
  gnome-keyring gcr-4 libsecret networkmanager bluez bluez-utils power-profiles-daemon curl hwdata sqlite
  noto-fonts noto-fonts-cjk noto-fonts-emoji ttf-jetbrains-mono-nerd adw-gtk-theme papirus-icon-theme
  qt5-wayland qt6-wayland pkgconf gcc wayland libxkbcommon pam vulkan-icd-loader
)

# name | recommended | what it is
TOOLS=(
  "vim|on|text editor"
  "github-cli|on|GitHub from the terminal"
  "base-devel|on|to build programs"
  "openssh|on|ssh"
  "ripgrep|on|searches inside files"
  "fd|on|searches files by name"
  "fzf|on|picks from a list"
  "btop|on|processes, memory and network"
  "unzip|on|zip files"
  "man-db|on|manuals (man)"
)
# Without a name, the title of a section.
APPS=(
  "|Internet"
  "firefox|on|Firefox, web browser"
  "ublock|on|uBlock Origin, blocks ads and trackers in Firefox"
  "thunderbird|on|Thunderbird, mail"
  "discord|on|Discord"
  "|Documents and files"
  "onlyoffice|on|ONLYOFFICE, documents, spreadsheets and presentations"
  "libreoffice|off|LibreOffice, documents, spreadsheets and presentations"
  "papers|off|Papers, PDF reader"
  "autofirma|off|AutoFirma, to sign for the Spanish administration, with the FNMT's program for its certificate"
  "nextcloud|on|Nextcloud, your files"
  "pika|on|Pika Backup, copies of your files"
  "localsend|on|LocalSend, files to and from the phones and computers nearby"
  "|Pictures and video"
  "loupe|on|Loupe, photo viewer"
  "vlc|off|VLC, video"
  "|Security and network"
  "bitwarden|on|Bitwarden, passwords, with its Firefox extension"
  "firewall|on|Firewall, closes the computer to the network (ufw)"
  "netbird|on|NetBird, private network"
  "|Development"
  "claude|on|Claude, the app (Super + C)"
  "docker|on|Docker, containers, with Docker Compose"
  "|Games"
  "steam|on|Steam"
  "gaming|on|CachyOS gaming packages: Proton, Lutris, Heroic..."
  "|Devices"
  "printers|on|Printers, with CUPS"
  "qidi|on|QIDI Studio, 3D printing"
  "headsetcontrol|off|HeadsetControl, for the wireless headsets that drg does not know by itself"
  "openrgb|off|OpenRGB, for the lights of the computer (RGB) to follow the theme"
  "lcd|off|th-linux-lcd, the Thermaltake screen"
)
# name | recommended | title | address | icon
WEBAPPS=(
  "whatsapp|on|WhatsApp|https://web.whatsapp.com|whatsapp"
  "telegram|off|Telegram|https://web.telegram.org|telegram"
  "youtube|off|YouTube|https://www.youtube.com|youtube"
  "gmail|off|Gmail|https://mail.google.com|gmail"
  "calendar|off|Google Calendar|https://calendar.google.com|google-calendar"
)

# ── Helpers ────────────────────────────────────────────────────────────────
bold() { printf '\n\033[1;38;2;150;120;240m%s\033[0m\n' "$*"; }
say() { printf '  %s\n' "$*"; }
warn() { WARNINGS+=("$*"); printf '  \033[33m%s\033[0m\n' "$*" >&2; }
# For the end, where it will be read.
note() { NOTES+=("$*"); }
die() { printf '\n\033[31m%s\033[0m\n' "$*" >&2; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

# Everything that changes something goes through these two.
run() {
  if ((DRY)); then printf '  + %s\n' "$*"; else "$@"; fi
}
root() { run sudo "$@"; }

# put MODE FROM TO: copies a file of the system, owned by root.
put() { root install -D -o root -g root -m "$1" "$2" "$3"; }

# try WHAT COMMAND...: for the optional things. If it fails, it says so and goes on.
try() {
  local what="$1"
  shift
  "$@" || warn "$(tf "Not done: {}" "$what")"
}

# Keeps the previous version of a system file, the first time only.
keep() {
  [[ -e "$1" ]] || return 0
  root sh -c 'to="$1$2"; [ -e "$to" ] || { mkdir -p "$(dirname "$to")" && cp -a "$2" "$to"; }' sh "$KEEP" "$1"
}
# Puts back what "keep" kept.
put_back() { root sh -c 'if [ -e "$1$2" ]; then cp -a "$1$2" "$2"; fi' sh "$KEEP" "$1"; }

# Translations come from i18n/, like those of the desktop.
t() {
  local there=""
  if [[ "$DRG_LANGUAGE" != en ]]; then
    there="$(awk -v k="\"$1\" = \"" 'index($0, k) == 1 { s = substr($0, length(k) + 1); sub(/"[[:space:]]*$/, "", s); print s; exit }' "$REPO/i18n/$DRG_LANGUAGE.toml")"
  fi
  printf '%s' "${there:-$1}"
}
tf() {
  local text
  text="$(t "$1")"
  printf '%s' "${text/\{\}/"$2"}"
}

in_list() { [[ " $2 " == *" $1 "* ]]; }

# ── Questions ──────────────────────────────────────────────────────────────
# menu TITLE CURRENT key text key text...
menu() {
  local title="$1" current="$2"
  shift 2
  ((YES)) && { printf '%s' "$current"; return; }
  ui_ask one "$title" "$current" "$@"
}

yesno() { menu "$1" "$2" yes "$(t "Yes")" no "$(t "No")"; } # TITLE CURRENT(yes|no)

# checklist TITLE CHOSEN|- "name|on|text"...   With "-", the recommended ones. What was
# not on offer the last time is ticked, or not, as recommended. "|text" titles a section.
checklist() {
  local title="$1" chosen="$2" item name recommended text list=() default=()
  shift 2
  for item in "$@"; do
    IFS='|' read -r name recommended text _ <<<"$item"
    if [[ -z "$name" ]]; then list+=("" "$(t "$recommended")"); continue; fi
    if [[ "$chosen" != - ]] && in_list "$name" "$OFFERED"; then
      in_list "$name" "$chosen" && recommended=on || recommended=off
    fi
    list+=("$name" "$(t "$text")")
    [[ "$recommended" == on ]] && default+=("$name")
  done
  ((YES)) && { printf '%s' "${default[*]}"; return; }
  ui_ask many "$title" "${default[*]}" "${list[@]}"
}

# The Thermaltake screen this program is for (USB 264a:233c).
has_lcd() {
  local d
  for d in "$SYS"/bus/usb/devices/*; do
    [[ "$(cat "$d/idVendor" 2>/dev/null)" == 264a && "$(cat "$d/idProduct" 2>/dev/null)" == 233c ]] && return 0
  done
  return 1
}

# The Intel Macs from 2013 to 2017. Seen in 11,2, 11,4, 12,1 and 14,2; on the others it
# does no harm. Those with a T2 chip are fixed in their own kernel.
has_slow_wake() {
  is_mac && [[ "$(cat "$SYS/class/dmi/id/product_name" 2>/dev/null)" == MacBookPro1[1-4],* ]]
}

# The BCM43602 Wi-Fi card of the 2015 MacBook Pro.
has_bcm43602() {
  local d
  for d in "$SYS"/bus/pci/devices/*; do
    [[ "$(cat "$d/vendor" 2>/dev/null)" == 0x14e4 && "$(cat "$d/device" 2>/dev/null)" == 0x43ba ]] && return 0
  done
  return 1
}

# The webcam of the Macs from 2013 to 2017. Linux does not bring its driver.
has_facetimehd() {
  local d
  for d in "$SYS"/bus/pci/devices/*; do
    [[ "$(cat "$d/vendor" 2>/dev/null)" == 0x14e4 && "$(cat "$d/device" 2>/dev/null)" == 0x1570 ]] && return 0
  done
  return 1
}

is_mac() { [[ "$(cat "$SYS/class/dmi/id/sys_vendor" 2>/dev/null)" == Apple* ]]; }

# has_graphics VENDOR
has_graphics() {
  local d
  for d in "$SYS"/bus/pci/devices/*; do
    [[ "$(cat "$d/class" 2>/dev/null)" == 0x03* && "$(cat "$d/vendor" 2>/dev/null)" == "$1" ]] && return 0
  done
  return 1
}

# The Vulkan drivers of this computer. Without them, pacman would choose for Steam the
# first ones in the alphabet, those of NVIDIA. NVIDIA's own are a matter for the system:
# CachyOS already installs the right version.
graphics() { # PREFIX: nothing, or "lib32-"
  local list=()
  if has_graphics 0x8086; then list+=("$1vulkan-intel"); fi
  if has_graphics 0x1002; then list+=("$1vulkan-radeon"); fi
  printf '%s' "${list[*]}"
}

# setting NAME: from the settings of the desktop, if it is there.
setting() { sed -nE "s/^$1[[:space:]]*=[[:space:]]*\"?([A-Za-z0-9_,()-]+)\"?.*/\1/p" "$CONFIG/drg/settings.toml" 2>/dev/null | head -n1 || true; }

load_answers() {
  DRG_LANGUAGE=en KEYBOARD="" LOGIN=yes SPLASH=yes
  CHOSEN_TOOLS=- CHOSEN_APPS=- CHOSEN_WEBAPPS=-
  OPEN_WEB=firefox OPEN_MAIL=thunderbird OPEN_VIDEO=mpv OPEN_PDF=firefox
  OLD_OPEN="" WEATHER="" SWAP_KEYS=no INVERT_SCROLL=yes REMOVE=""
  # What the first version offered; it did not write it down.
  OFFERED="vim github-cli base-devel openssh ripgrep fd fzf btop unzip man-db claude firefox thunderbird discord netbird qidi steam gaming ssct lcd vlc papers whatsapp telegram youtube gmail calendar"
  OLD_APPS=-
  local key value
  [[ -f "$ANSWERS" ]] || return 0
  # It is read, not run.
  while IFS='=' read -r key value; do
    case "$key" in
      DRG_LANGUAGE | KEYBOARD | LOGIN | SPLASH | CHOSEN_TOOLS | CHOSEN_APPS | CHOSEN_WEBAPPS | OPEN_WEB | OPEN_MAIL | OPEN_VIDEO | OPEN_PDF | OLD_OPEN | WEATHER | SWAP_KEYS | INVERT_SCROLL | OFFERED | REMOVE)
        printf -v "$key" '%s' "$value" ;;
    esac
  done <"$ANSWERS"
  OLD_APPS="$CHOSEN_APPS"
  # These can also be changed on the desktop, and what was chosen there is the latest.
  value="$(setting language)"
  DRG_LANGUAGE="${value:-$DRG_LANGUAGE}"
  value="$(setting keyboard)"
  KEYBOARD="${value:-$KEYBOARD}"
  case "$(setting swap_mac_keys)" in true) SWAP_KEYS=yes ;; false) SWAP_KEYS=no ;; esac
  case "$(setting invert_mouse_scroll)" in true) INVERT_SCROLL=yes ;; false) INVERT_SCROLL=no ;; esac
  [[ "$DRG_LANGUAGE" == en || -f "$REPO/i18n/$DRG_LANGUAGE.toml" ]] || DRG_LANGUAGE=en
}

save_answers() {
  local key text=""
  for key in DRG_LANGUAGE KEYBOARD LOGIN SPLASH CHOSEN_TOOLS CHOSEN_APPS CHOSEN_WEBAPPS OPEN_WEB OPEN_MAIL OPEN_VIDEO OPEN_PDF OLD_OPEN WEATHER SWAP_KEYS INVERT_SCROLL OFFERED REMOVE; do
    text+="$key=${!key}"$'\n'
  done
  ((DRY)) && { say "+ $ANSWERS"; return; }
  mkdir -p "$(dirname "$ANSWERS")"
  printf '%s' "$text" >"$ANSWERS"
}

# Each question leaves its answer in its variable. "|| return" is for going back.
ask_language() {
  local languages=(en English) f code answer
  for f in "$REPO"/i18n/*.toml; do
    code="$(basename "$f" .toml)"
    case "$code" in es) languages+=(es Español) ;; *) languages+=("$code" "$code") ;; esac
  done
  answer="$(menu "Language / Idioma" "$DRG_LANGUAGE" "${languages[@]}")" || return
  DRG_LANGUAGE="$answer"
}

ask_keyboard() {
  # The one the system already uses is the best guess.
  [[ -n "$KEYBOARD" ]] || KEYBOARD="$(localectl status 2>/dev/null | awk '/X11 Layout/ { print $3 }' | cut -d, -f1 || true)"
  [[ -n "$KEYBOARD" ]] || KEYBOARD=us
  local answer keyboards=(us "English (US)" es Español latam "Español (Latinoamérica)" fr Français gb "English (UK)" de Deutsch it Italiano pt Português)
  in_list "$KEYBOARD" "${keyboards[*]}" || keyboards+=("$KEYBOARD" "$KEYBOARD")
  answer="$(menu "$(t "Keyboard")" "$KEYBOARD" "${keyboards[@]}")" || return
  KEYBOARD="$answer"
}

ask_apple_keys() {
  is_mac || return "$UI_SKIP"
  local answer
  answer="$(yesno "$(t "Swap the º and < keys? Say yes if the key next to the 1 writes < and the one next to the left Shift writes º. You can change it later in the settings.")" "$SWAP_KEYS")" || return
  SWAP_KEYS="$answer"
}

ask_mouse_scroll() {
  local answer
  answer="$(yesno "$(t "Invert the mouse scroll? Yes: the page follows your finger on the wheel, as on a phone. No: as in Windows. The touchpad stays as it is, and you can change it later in the settings.")" "$INVERT_SCROLL")" || return
  INVERT_SCROLL="$answer"
}

# The weather goes next to the time. The city comes from the internet connection, if the
# person wants, and if not, or if that is wrong, it is asked for.
ask_place() {
  ((YES)) && { WEATHER="${WEATHER:-auto}"; return; }
  local answer
  answer="$(yesno "$(t "Find your city by the internet connection, for the weather? It asks ipinfo.io, which sees your address on the internet.")" yes)" || return
  if [[ "$answer" == yes ]]; then
    [[ -n "${HERE+x}" ]] || HERE="$(curl -fsS --max-time 8 https://ipinfo.io/city 2>/dev/null | head -n1 | tr -cd '[:alnum:][:space:].,-' || true)"
    if [[ -n "$HERE" ]]; then
      answer="$(yesno "$(tf "Is this your city, for the weather? {}" "$HERE")" yes)" || return
      if [[ "$answer" == yes ]]; then
        WEATHER=auto
        return
      fi
    fi
  fi
  answer="$WEATHER"
  [[ "$WEATHER" != auto && "$WEATHER" != none ]] || answer=""
  answer="$(ui_ask text "$(t "Your city, for the weather. Leave it empty for no weather.")" "$answer")" || return
  WEATHER="${answer:-none}"
}

ask_tools() {
  local answer
  answer="$(checklist "$(t "Tools for the terminal")" "$CHOSEN_TOOLS" "${TOOLS[@]}")" || return
  CHOSEN_TOOLS="$answer"
}

ask_apps() {
  local i answer
  if has_lcd; then
    for i in "${!APPS[@]}"; do APPS[i]="${APPS[i]/#lcd|off/lcd|on}"; done
  fi
  answer="$(checklist "$(t "Applications")" "$CHOSEN_APPS" "${APPS[@]}")" || return
  CHOSEN_APPS="$answer"
}

# Only what was ticked the last time and is not any more: an application that was never
# chosen here belongs to somebody else. REMOVE also remembers what an installation that
# stopped halfway left to be done.
ask_remove() {
  local app names="" gone="" answer
  for app in $OLD_APPS $REMOVE; do
    if in_list "$app" "$CHOSEN_APPS" || in_list "$app" "$gone" || ! app_installed "$app"; then continue; fi
    gone+="${gone:+ }$app"
    names+="${names:+, }$(app_title "$app")"
  done
  # Without questions, nothing goes that was not agreed on before.
  if ((YES)); then
    answer=""
    for app in $REMOVE; do in_list "$app" "$gone" && answer+="${answer:+ }$app"; done
    REMOVE="$answer"
    return 0
  fi
  if [[ -z "$gone" ]]; then REMOVE=""; return "$UI_SKIP"; fi
  answer="$(yesno "$(tf "Uninstall what you have just unticked? {}. Your files and its settings stay." "$names")" yes)" || return
  if [[ "$answer" == yes ]]; then REMOVE="$gone"; else REMOVE=""; fi
}

ask_webapps() {
  local item name on title answer list=()
  for item in "${WEBAPPS[@]}"; do
    IFS='|' read -r name on title _ <<<"$item"
    list+=("$name|$on|$title")
  done
  answer="$(checklist "$(t "Web pages as applications, in a window of their own")" "$CHOSEN_WEBAPPS" "${list[@]}")" || return
  CHOSEN_WEBAPPS="$answer"
}

# opener VARIABLE TITLE key text...
opener() {
  local answer variable="$1" title="$2"
  shift 2
  answer="$(menu "$title" "${!variable}" "$@" keep "$(t "Leave it as it is")")" || return
  printf -v "$variable" '%s' "$answer"
}
ask_open_web() { opener OPEN_WEB "$(t "What opens web pages?")" firefox Firefox; }
ask_open_mail() { opener OPEN_MAIL "$(t "What opens mail links?")" thunderbird Thunderbird; }
ask_open_video() { opener OPEN_VIDEO "$(t "What opens videos?")" mpv mpv vlc VLC; }
ask_open_pdf() { opener OPEN_PDF "$(t "What opens PDF files?")" firefox Firefox papers Papers; }

ask_login() {
  local answer
  answer="$(yesno "$(t "Use SSDragons-hypr's login screen? If it ever fails, the plain text one appears instead.")" "$LOGIN")" || return
  LOGIN="$answer"
}
ask_splash() {
  local answer
  answer="$(yesno "$(t "Use SSDragons-hypr's boot screen? It also asks for the password of an encrypted disk.")" "$SPLASH")" || return
  SPLASH="$answer"
}

ask_start() { menu "$(t "All set. It can take a good while, and you can leave it alone.")" go go "$(t "Install")" >/dev/null; }

ask() {
  local all=(ask_tools ask_apps ask_remove ask_webapps ask_open_web ask_open_mail ask_open_video ask_open_pdf) item
  if [[ "$WHAT" == all ]]; then all=(ask_language ask_keyboard ask_apple_keys ask_mouse_scroll ask_place "${all[@]}" ask_login ask_splash); fi
  if ((YES)); then
    for item in "${all[@]}"; do "$item" || (($? == UI_SKIP)); done
  else
    ui_questions "${all[@]}" ask_start
  fi
  for item in "${TOOLS[@]}" "${APPS[@]}" "${WEBAPPS[@]}"; do [[ "$item" == "|"* ]] || in_list "${item%%|*}" "$OFFERED" || OFFERED+=" ${item%%|*}"; done
}

# ── Steps ──────────────────────────────────────────────────────────────────
check_computer() {
  [[ "$EUID" != 0 ]] || die "$(t "Run it as your own user, without sudo: it asks for the password when it needs it.")"
  have pacman || die "$(t "This installer is for Arch and CachyOS.")"
  [[ "$(uname -m)" == x86_64 ]] || die "$(t "Only for 64-bit PCs and Intel Macs.")"
}

become_root() {
  ((DRY)) && return 0
  sudo -v || die "$(t "Without sudo it cannot install anything.")"
  # makepkg would forget the password on purpose and ask again, behind the progress.
  export PACMAN_AUTH=sudo
  # Building takes longer than sudo remembers the password.
  (while sleep 50; do sudo -n true 2>/dev/null || exit; kill -0 "$$" 2>/dev/null || exit; done) &
  SUDO_LOOP=$!
}

packages() {
  local list=("${BASE[@]}") tool
  have cargo || list+=(rust)
  for tool in $CHOSEN_TOOLS; do list+=("$tool"); done
  for tool in $(graphics ""); do list+=("$tool"); done
  [[ "$LOGIN" == yes ]] && list+=(greetd greetd-agreety)
  [[ "$SPLASH" == yes ]] && list+=(plymouth)
  root pacman -Syu --needed --noconfirm "${list[@]}"
  # Newer Hyprland versions close the applications nicely with this one.
  if pacman -Si hyprshutdown >/dev/null 2>&1; then try hyprshutdown root pacman -S --needed --noconfirm hyprshutdown; fi
}

version() { git -C "$REPO" rev-parse HEAD 2>/dev/null || echo unknown; }

build() {
  run cargo build --release --locked --manifest-path "$REPO/rust/Cargo.toml"
  local b
  for b in "${BINARIES[@]}"; do
    put 755 "$REPO/rust/target/release/$b" "/usr/local/bin/$b"
  done
  # Not for anybody to call: drg-docker does, through pkexec.
  put 755 "$REPO/rust/target/release/drg-docker-root" "$DOCKER_HELPER"
  put 755 "$REPO/system/webapp.py" /usr/local/bin/drg-web
  # For --update to know whether there is something newer.
  root install -d -m 755 /etc/drg
  # A copy of root's: from now on, only a version signed by one of them gets in.
  if [[ -f "$REPO/system/signers" ]]; then put 644 "$REPO/system/signers" "$SIGNERS"; fi
  root sh -c 'echo "$1" >/etc/drg/version' sh "$(version)"
}

# What was there is kept beside it with the date.
set_aside() {
  local kept
  kept="$1.before-drg-$(date +%Y%m%d-%H%M%S)"
  run mv "$1" "$kept"
  note "$(tf "Your previous configuration is in {}" "$kept")"
}

# link FROM TO
link() {
  [[ "$(readlink -f "$2" 2>/dev/null)" == "$(readlink -f "$1")" ]] && return
  if [[ -e "$2" || -L "$2" ]]; then set_aside "$2"; fi
  run mkdir -p "$(dirname "$2")"
  run ln -s "$1" "$2"
}

desktop() { run env DRG_REPO="$REPO" /usr/local/bin/drg "$@"; }

# A few settings of the file manager, unless they were already chosen.
files() {
  have xfconf-query || return 0
  local name type value
  while read -r name type value; do
    xfconf-query -c thunar -p "/$name" >/dev/null 2>&1 || run xfconf-query -c thunar -p "/$name" -n -t "$type" -s "$value" || true
  done <<'EOF'
last-menubar-visible bool false
last-location-bar string ThunarLocationButtons
misc-symbolic-icons-in-sidepane bool true
EOF
}

# The folders on the left of the file manager. Each one is only put there once: whoever takes
# it away does not find it again after an update.
sidebar() {
  local file="$CONFIG/gtk-3.0/bookmarks" given="${XDG_STATE_HOME:-$HOME/.local/state}/drg/sidebar"
  local name folder uri
  for name in DEVELOPMENT DOWNLOAD DOCUMENTS; do
    if grep -qsxF "$name" "$given"; then continue; fi
    # The last two may have another name, in the language of the system.
    if [[ "$name" == DEVELOPMENT ]]; then folder="$HOME/Development"; else folder="$(xdg-user-dir "$name" 2>/dev/null || true)"; fi
    # The home itself is the answer for those that are switched off.
    if [[ ! -d "$folder" || "${folder%/}" == "${HOME%/}" ]]; then continue; fi
    if ((DRY)); then say "+ $file: $folder"; continue; fi
    uri="file://$(jq -rn --arg path "${folder%/}" '$path | split("/") | map(@uri) | join("/")')" || return 1
    mkdir -p "$(dirname "$file")" "$(dirname "$given")"
    # After the address there may be a name chosen by the person.
    if ! cut -d' ' -f1 "$file" 2>/dev/null | grep -qxF "$uri"; then
      # A last line without its end would swallow this one.
      if [[ -s "$file" && -n "$(tail -c1 "$file")" ]]; then echo >>"$file"; fi
      echo "$uri" >>"$file"
    fi
    echo "$name" >>"$given"
  done
}

# "Open Terminal Here" of Thunar asks Xfce which terminal to use, and there it is nobody's
# job to say so. One that was already chosen stays.
terminal() {
  local file="$CONFIG/xfce4/helpers.rc"
  if grep -qsE '^[[:space:]]*TerminalEmulator[[:space:]]*=' "$file"; then return 0; fi
  if ((DRY)); then say "+ $file"; return 0; fi
  mkdir -p "$CONFIG/xfce4"
  # A last line without its end would swallow this one.
  if [[ -s "$file" && -n "$(tail -c1 "$file")" ]]; then echo >>"$file"; fi
  echo 'TerminalEmulator=kitty' >>"$file"
}

# The greeting of the terminal, instead of the one CachyOS brings. One written by the person stays.
greeting() {
  have fish || return 0
  local config="$CONFIG/fish/config.fish" line
  line="test -r $REPO/system/drg.fish; and source $REPO/system/drg.fish"
  if grep -qsF "$line" "$config" || grep -qsE '^[[:space:]]*function[[:space:]]+fish_greeting' "$config"; then return 0; fi
  if ((DRY)); then say "+ $config"; return 0; fi
  mkdir -p "$CONFIG/fish"
  printf '\n# drg: the greeting of the terminal\n%s\n' "$line" >>"$config"
}

# One that somebody else put there is kept. Ours, from before, is not worth keeping.
keyboard_rules() {
  local file="$ETC/xkb/rules/evdev"
  if ! grep -qsF 'drg:swap_mac_keys' "$file"; then keep "$file"; fi
  put 644 "$REPO/system/xkb/rules/evdev" "$file"
  put 644 "$REPO/system/xkb/keycodes/drg" "$ETC/xkb/keycodes/drg"
}
forget_keyboard_rules() {
  root rm -f "$ETC/xkb/rules/evdev" "$ETC/xkb/keycodes/drg"
  put_back "$ETC/xkb/rules/evdev"
}

configure() {
  local state="${XDG_STATE_HOME:-$HOME/.local/state}/drg"
  link "$REPO/hypr" "$CONFIG/hypr"
  link "$REPO/fonts" "${XDG_DATA_HOME:-$HOME/.local/share}/fonts/drg"
  link "$REPO/system/drg-session.target" "$CONFIG/systemd/user/drg-session.target"
  link "$REPO/system/drg-equalizer.service" "$CONFIG/systemd/user/drg-equalizer.service"
  if [[ ! -e "$CONFIG/kitty/kitty.conf" ]]; then
    run mkdir -p "$CONFIG/kitty"
    ((DRY)) || printf '# Colors and font come from the theme. What you write below wins.\ninclude %s/kitty.conf\nwindow_padding_width 10\nconfirm_os_window_close 0\n' "$state" >"$CONFIG/kitty/kitty.conf"
  elif ! grep -qF "$state/kitty.conf" "$CONFIG/kitty/kitty.conf"; then
    ((DRY)) || printf '\n# drg: colors and font of the theme\ninclude %s/kitty.conf\n' "$state" >>"$CONFIG/kitty/kitty.conf"
  fi
  local gtk
  # "drg apply" writes the one of GTK 4, but never over somebody else's.
  gtk="$CONFIG/gtk-4.0/gtk.css"
  if [[ -e "$gtk" || -L "$gtk" ]] && ! grep -qsF 'Generated by "drg apply"' "$gtk"; then set_aside "$gtk"; fi
  # The colors of the Noctalia desktop that CachyOS brings would win over the theme.
  gtk="$CONFIG/gtk-3.0/gtk.css"
  if grep -qsF noctalia.css "$gtk"; then set_aside "$gtk"; fi
  files
  terminal
  greeting
  run fc-cache -f
  run xdg-user-dirs-update
  # The login screen reads this copy; "drg apply" keeps it up to date.
  root install -d -m 755 /etc/drg
  [[ -e /etc/drg/settings.toml ]] || root install -o "$(id -u)" -g "$(id -g)" -m 644 /dev/null /etc/drg/settings.toml
  # Here, and not in the home of each one, so that the login screen has it too.
  keyboard_rules
  desktop language "$DRG_LANGUAGE"
  desktop keyboard "$KEYBOARD"
  if is_mac; then desktop mac-keys "$([[ "$SWAP_KEYS" == yes ]] && echo on || echo off)"; fi
  desktop mouse-scroll "$([[ "$INVERT_SCROLL" == yes ]] && echo inverted || echo normal)"
  # Without questions, the city chosen on the desktop stays.
  local once=()
  if ((YES)); then once=(--if-missing); fi
  if [[ "$WEATHER" != none ]]; then
    try "$(t "Weather")" desktop weather "$WEATHER" "${once[@]}"
  elif ((!YES)); then
    desktop weather off
  fi
  run mkdir -p "$HOME/Development"
  try "$(t "Folders on the left of Thunar")" sidebar
  desktop wallpaper-folders
  run systemctl --user daemon-reload
  # The ssh agent, with the passwords in the keyring. hypr/environment.lua says where it is.
  try ssh run systemctl --user enable --now gcr-ssh-agent.socket
}

services() {
  put 644 "$REPO/system/drg-lock.pam" /etc/pam.d/drg-lock
  put 644 "$REPO/system/drg-watts.service" /etc/systemd/system/drg-watts.service
  root systemctl daemon-reload
  root systemctl enable drg-watts.service
  # The new version starts now, not at the next boot.
  try drg-watts root systemctl restart drg-watts.service
  try Bluetooth root systemctl enable --now bluetooth.service
  put 755 "$REPO/system/updates.sh" "$UPDATES"
  put 644 "$REPO/system/drg-updates.service" /etc/systemd/system/drg-updates.service
  put 644 "$REPO/system/drg-updates.timer" /etc/systemd/system/drg-updates.timer
  put 644 "$REPO/system/drg.rules" /etc/polkit-1/rules.d/50-drg.rules
  put 755 "$REPO/system/firewall.sh" "$FIREWALL_HELPER"
  put 755 "$REPO/system/boot-image.sh" "$BOOT_IMAGE"
  put 644 "$REPO/system/com.ssdragons.drg.policy" "$FIREWALL_POLICY"
  root systemctl daemon-reload
  try "$(t "Updates")" root systemctl enable --now drg-updates.timer
  try "$(t "Computer health")" health
  try power-profiles-daemon root systemctl enable --now power-profiles-daemon.service
  [[ -e /etc/systemd/system/multi-user.target.wants/iwd.service ]] || try NetworkManager root systemctl enable NetworkManager.service
  try "$(t "Network folders")" network_folders
  webcam
  try "$(t "Devices")" devices
  # The bar does its job now, with the same settings. The program stays.
  if compgen -G "$CONFIG/systemd/user/*.wants/ssct.service" >/dev/null; then try ssct run systemctl --user disable --now ssct.service; fi
  wifi_sleep
  fast_wake
}

health() {
  put 755 "$REPO/system/health.sh" "$HEALTH" || return 1
  put 644 "$REPO/system/drg-health.service" /etc/systemd/system/drg-health.service || return 1
  put 644 "$REPO/system/drg-health.timer" /etc/systemd/system/drg-health.timer || return 1
  quiet_fwupd || return 1
  root systemctl daemon-reload
  root systemctl enable --now drg-health.timer
}

# fwupd shares its downloads with the local network through passim, which would leave a port
# listening. Whoever chose something about it keeps it.
quiet_fwupd() {
  local file="$ETC/fwupd/fwupd.conf"
  keep "$file"
  # Only root may be able to read it.
  root sh -c 'grep -qsE "^[[:space:]]*P2pPolicy[[:space:]]*=" "$1" && exit 0
    mkdir -p "$(dirname "$1")"
    if grep -qsxF "[fwupd]" "$1"; then sed -i "/^\[fwupd\]\$/a P2pPolicy=nothing" "$1"; else printf "[fwupd]\nP2pPolicy=nothing\n" >>"$1"; fi' sh "$file"
}

# Off until it is switched on in the bar. The service is not enabled: each start begins with it off.
webcam() {
  local before=1
  [[ -e "$CAMERA_RULES" ]] || before=0
  put 755 "$REPO/system/camera.sh" "$CAMERA"
  put 644 "$REPO/system/drg-camera.service" /etc/systemd/system/drg-camera.service
  put 644 "$REPO/system/72-drg-camera.rules" "$CAMERA_RULES"
  root systemctl daemon-reload
  root udevadm control --reload
  # From now on, and not from the next start. One that is switched on stays on.
  try "$(t "Webcam")" root udevadm trigger --action=change --subsystem-match=video4linux --subsystem-match=media
  if ((!before)) && { has_facetimehd || compgen -G "$SYS/class/video4linux/video*" >/dev/null; }; then
    note "$(t "The webcam is off until you switch it on, with the camera in the bar or in Settings, Privacy.")"
  fi
}

# What OpenRGB may open: the devices that its own list has, and not for every program of this
# computer, as its package does, but only for its service. Logitech is left out: drg talks to
# those mice by itself, and so is what their receivers share with the keyboards. Of the i2c
# buses, only those of the graphics card: the lights of the memory are in that of the board,
# with the chip that holds its XMP profile, and there is an open report in OpenRGB of that chip
# getting corrupted with DDR5. Up to DDR4 that bus is open too, because some boards have their
# lights there; the memory itself is off in system/lights.json.
lights_rules() { # RULES_OF_OPENRGB MEMORY
  local kinds
  echo '# Written by install.sh of SSDragons-hypr in place of those of the openrgb package. Do not edit.'
  grep -E '^[^#]*ATTRS\{idVendor\}=="[0-9a-fA-F]{4}", ATTRS\{idProduct\}=="[0-9a-fA-F]{4}", TAG\+="uaccess"' "$1" |
    grep -vi 'ATTRS{idVendor}=="046d"' | sed 's/TAG+="uaccess".*/GROUP="drg-lights"/' || return 1
  # Not with a group: there are others that use these buses for the brightness of the monitors.
  echo 'SUBSYSTEM=="i2c-dev", SUBSYSTEMS=="pci", ATTRS{class}=="0x03*", RUN+="/usr/bin/setfacl -m g:drg-lights:rw $devnode"'
  kinds="$(sed -nE 's/^E:MEMORY_DEVICE_[0-9]+_TYPE=//p' "$2" 2>/dev/null | sort -u)"
  if [[ -n "$kinds" ]] && ! grep -qvE '^DDR[234]?$' <<<"$kinds"; then
    echo 'SUBSYSTEM=="i2c-dev", RUN+="/usr/bin/setfacl -m g:drg-lights:rw $devnode"'
  fi
}

lights() {
  local rules
  repo_app openrgb || return 1
  put 644 "$REPO/system/drg-lights.conf" /etc/sysusers.d/drg-lights.conf
  root systemd-sysusers /etc/sysusers.d/drg-lights.conf || return 1
  put 644 "$REPO/system/lights.json" /usr/local/lib/drg/lights.json
  rules="$(mktemp)"
  if ! { lights_rules "$OPENRGB_RULES" /run/udev/data/+dmi:id >"$rules" && put 644 "$rules" "$LIGHTS_RULES"; }; then
    rm -f "$rules"
    return 1
  fi
  rm -f "$rules"
  root udevadm control --reload || return 1
  root modprobe i2c-dev || true
  root udevadm trigger --action=change --subsystem-match=hidraw --subsystem-match=usb --subsystem-match=i2c-dev
  root udevadm settle --timeout=10 || true
  put 644 "$REPO/system/drg-lights.service" "$LIGHTS"
  root systemctl daemon-reload
  root systemctl enable drg-lights.service
  root systemctl restart drg-lights.service
}

forget_lights() {
  root systemctl disable --now drg-lights.service || true
  root rm -f "$LIGHTS" "$LIGHTS_RULES" /etc/sysusers.d/drg-lights.conf /usr/local/lib/drg/lights.json
  root systemctl daemon-reload
  root udevadm control --reload || true
}

# So that the mice and the headsets that are in the devices folder can be talked to without being
# root, and no other.
devices() {
  local rules
  rules="$(mktemp)"
  # Without root, and whole before it goes to its place.
  if ! { DRG_REPO="$REPO" /usr/local/bin/drg device rules >"$rules" && put 644 "$rules" "$DEVICE_RULES"; }; then
    rm -f "$rules"
    return 1
  fi
  rm -f "$rules"
  root udevadm control --reload || return 1
  # The one that is already plugged in, too.
  root udevadm trigger --action=change --subsystem-match=hidraw
}

# facetimehd: builds itself again for each new kernel, so it needs the headers of all of them.
webcam_driver() {
  has_facetimehd || return 0
  local headers=() base version dir="${XDG_CACHE_HOME:-$HOME/.cache}/drg/facetimehd"
  while read -r base; do
    if pacman -Si "$base-headers" >/dev/null 2>&1; then headers+=("$base-headers"); fi
  done < <(cat "${MODULES:-/usr/lib/modules}"/*/pkgbase 2>/dev/null | sort -u)
  repo_app base-devel dkms "${headers[@]}" || return 1
  # Apple's firmware, taken from one of its updates: it cannot be handed out with drg.
  aur_app facetimehd-firmware || return 1
  version="$(sed -n -E 's/^pkg(ver|rel)=//p' "$REPO/system/facetimehd/PKGBUILD" | paste -sd-)"
  if [[ "$(pacman -Q drg-facetimehd-dkms 2>/dev/null)" != "drg-facetimehd-dkms $version" ]]; then
    run rm -rf "$dir" || return 1
    run install -D -m 644 "$REPO/system/facetimehd/PKGBUILD" "$dir/PKGBUILD" || return 1
    run env -C "$dir" PKGDEST="$dir" makepkg --install --needed --noconfirm || return 1
  fi
  # With a kernel that has just been updated, not until it starts.
  root modprobe facetimehd || note "$(t "The webcam of this Mac will work after restarting.")"
}

# Macs and most NAS say on the network that they are there through Avahi. Those with Windows
# are looked for by gvfs itself, and phones need no service.
network_folders() {
  local_names || return 1
  root systemctl enable --now avahi-daemon.service
}

# Nothing to enable: it is a piece of systemd-suspend.service, and acts at the next sleep.
fast_wake() {
  has_slow_wake || return 0
  put 755 "$REPO/system/wake-cpus.sh" "$WAKE_CPUS"
  put 644 "$REPO/system/wake-cpus.conf" "$WAKE_CPUS_CONF"
  root systemctl daemon-reload
}

# The firmware of this card hangs when the Mac wakes up. The unit unloads the driver
# before sleeping. It is enabled but never started here: starting it would cut the Wi-Fi.
wifi_sleep() {
  if ! has_bcm43602; then
    say "$(t "This computer does not have the BCM43602 Wi-Fi card: nothing to fix.")"
    return 0
  fi
  put 644 "$REPO/system/brcmfmac-sleep.service" /etc/systemd/system/brcmfmac-sleep.service
  root systemctl daemon-reload
  root systemctl enable brcmfmac-sleep.service
  note "$(t "The Wi-Fi of this Mac will come back after sleeping.")"
}

login_screen() {
  [[ "$LOGIN" == yes ]] || return 0
  # Its own copy, owned by root: nobody can change what runs before the password.
  root rm -rf "$SHARE.new"
  root install -d -m 755 "$SHARE.new"
  root cp -r --no-preserve=ownership "$REPO/hypr" "$REPO/themes" "$REPO/i18n" "$REPO/system" "$SHARE.new/"
  root chmod -R u=rwX,go=rX "$SHARE.new"
  root rm -rf "$SHARE"
  root mv "$SHARE.new" "$SHARE"

  keep /etc/greetd/config.toml
  put 644 "$REPO/system/greetd.toml" /etc/greetd/config.toml
  # So that the password also opens the keyring, where Claude and others keep the session.
  if ! grep -qs pam_gnome_keyring /etc/pam.d/greetd; then
    keep /etc/pam.d/greetd
    root sh -c 'printf "%s\n" "-auth     optional  pam_gnome_keyring.so" "-session  optional  pam_gnome_keyring.so auto_start" >>/etc/pam.d/greetd'
  fi
  local now="" link=/etc/systemd/system/display-manager.service
  [[ ! -L "$link" ]] || now="$(basename "$(readlink "$link")")"
  if [[ "$now" != greetd.service ]]; then
    if [[ "$now" == *.service ]]; then
      root sh -c 'mkdir -p "$1" && echo "$2" >"$1/display-manager"' sh "$KEEP" "$now"
      root systemctl disable "$now"
    fi
    root systemctl enable --force greetd.service
  fi
  root systemctl set-default graphical.target
}

rebuild_initramfs() {
  if have limine-mkinitcpio; then root limine-mkinitcpio; else root mkinitcpio -P; fi
}

boot_screen() {
  [[ "$SPLASH" == yes ]] || return 0
  if ! [[ -f /etc/mkinitcpio.conf ]]; then
    warn "$(t "This system does not use mkinitcpio, so the boot screen stays as it was.")"
    return 0
  fi
  local dir=/usr/share/plymouth/themes/drg f changed=0 before
  for f in "$REPO"/system/plymouth/*; do
    cmp -s "$f" "$dir/$(basename "$f")" && continue
    put 644 "$f" "$dir/$(basename "$f")"
    changed=1
  done
  before="$(plymouth-set-default-theme 2>/dev/null || true)"
  if [[ "$before" != drg ]]; then
    [[ -z "$before" ]] || root sh -c 'mkdir -p "$1" && echo "$2" >"$1/plymouth-theme"' sh "$KEEP" "$before"
    root plymouth-set-default-theme drg
    changed=1
  fi
  if ! grep -hsE '^[[:space:]]*HOOKS=' /etc/mkinitcpio.conf /etc/mkinitcpio.conf.d/*.conf | grep -qw plymouth; then
    keep /etc/mkinitcpio.conf
    # Right after udev or systemd, so that it is ready before the disk asks for its password.
    root sed -i -E '/^[[:space:]]*HOOKS=/ s/\b(udev|systemd)\b/\1 plymouth/' /etc/mkinitcpio.conf
    changed=1
  fi
  if ! grep -qw splash /proc/cmdline && ! grep -qsw splash /etc/default/limine; then
    if [[ -f /etc/default/limine ]]; then
      keep /etc/default/limine
      root sh -c 'echo "KERNEL_CMDLINE[default]+=\" quiet splash\"" >>/etc/default/limine'
      changed=1
    else
      warn "$(t "Add these two to the kernel options of your boot loader to see the boot screen: quiet splash")"
    fi
  fi
  if ((changed)); then rebuild_initramfs; fi
}

# ── Applications ───────────────────────────────────────────────────────────
repo_app() { root pacman -S --needed --noconfirm "$@"; }

# Whether the version on offer is the one installed: then there is nothing to build.
aur_current() { # NAME .SRCINFO
  local offered installed
  offered="$(aur_version "$2")" || return 1
  installed="$(pacman -Q "$1" 2>/dev/null)" || return 1
  [[ "$installed" == "$1 $offered" ]]
}
aur_version() { awk '$1 == "epoch" { e = $3 ":" } $1 == "pkgver" { v = $3 } $1 == "pkgrel" { r = $3 } END { print e v "-" r }' "$1" 2>/dev/null; }

# The first time only. The new versions go through aur_updates, which shows them.
aur_app() {
  local name dir new=()
  for name in "$@"; do have_package "$name" || new+=("$name"); done
  ((${#new[@]})) || return 0
  set -- "${new[@]}"
  if have paru; then
    run paru -S --needed --noconfirm --skipreview "$@"
    return
  fi
  for name in "$@"; do
    dir="${XDG_CACHE_HOME:-$HOME/.cache}/drg/$name"
    run rm -rf "$dir"
    run git clone --quiet --depth 1 "https://aur.archlinux.org/$name.git" "$dir" || return 1
    if aur_current "$name" "$dir/.SRCINFO"; then continue; fi
    run env -C "$dir" makepkg --syncdeps --install --needed --noconfirm || return 1
  done
}

# Programs by the author of this desktop: each brings its installer.
own_app() { # REPO ARGUMENTS...
  local name="$1" dir="${XDG_DATA_HOME:-$HOME/.local/share}/drg/src/$1"
  shift
  if [[ -d "$dir/.git" ]]; then newest "$dir"; else run git clone --depth 1 "https://github.com/klatooine/$name" "$dir"; fi
  run bash "$dir/install.sh" "$@"
}

# QIDI only publishes an AppImage.
qidi() {
  local url sum dir="${XDG_DATA_HOME:-$HOME/.local/share}/drg/qidi" version icon
  repo_app fuse2 webkit2gtk-4.1
  if ((DRY)); then say "+ QIDIStudio.AppImage"; return; fi
  read -r url sum <<<"$(curl -fsSL https://api.github.com/repos/QIDITECH/QIDIStudio/releases/latest | qidi_file)" || return 1
  [[ "$url" == https://github.com/QIDITECH/QIDIStudio/* && "$sum" =~ ^[0-9a-f]{64}$ ]] || return 1
  version="$(basename "$url")"
  mkdir -p "$dir"
  if [[ "$(cat "$dir/version" 2>/dev/null)" != "$version" ]]; then
    curl -fL --progress-bar -o "$dir/new" "$url" || return 1
    if ! sha256sum --check --quiet <<<"$sum  $dir/new"; then
      rm -f "$dir/new"
      return 1
    fi
    chmod +x "$dir/new"
    mv "$dir/new" "$dir/QIDIStudio.AppImage"
    echo "$version" >"$dir/version"
  fi
  # The AppImage keeps its icon to itself.
  icon="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps/qidi-studio.svg"
  if [[ ! -s "$icon" ]]; then
    mkdir -p "$(dirname "$icon")"
    curl -fsSL -o "$icon" https://raw.githubusercontent.com/QIDITECH/QIDIStudio/main/resources/images/QIDIStudio.svg || rm -f "$icon"
  fi
  qidi_launcher "$dir/QIDIStudio.AppImage"
}

# The address of the AppImage and the SHA-256 that GitHub worked out when it was uploaded.
qidi_file() {
  jq -r '[.assets[] | select(.browser_download_url | test("AppImage$"; "i"))]
    | (map(select(.browser_download_url | test("24"))) + .)[0] // empty
    | "\(.browser_download_url) \(.digest // "" | ltrimstr("sha256:"))"'
}

# With NVIDIA's driver, WebKit's DMA-BUF renderer does not let it start.
qidi_launcher() { # APPIMAGE
  local command="\"$1\" %F"
  if has_graphics 0x10de; then command="env WEBKIT_DISABLE_DMABUF_RENDERER=1 $command"; fi
  desktop_file qidi-studio "QIDI Studio" "$command" qidi-studio "Graphics;3DGraphics;" \
    "MimeType=model/stl;model/3mf;application/vnd.ms-3mfdocument;"
}

# The extensions come from Mozilla's own store, and Firefox keeps them up to date.
BITWARDEN_ID="{446900e4-71c2-419f-a6a7-df9c091e268b}"
UBLOCK_ID="uBlock0@raymondhill.net"
extension() { # ID NAME IN THE STORE
  policy firefox ".policies.ExtensionSettings[\"$1\"] = {
    installation_mode: \"normal_installed\",
    install_url: \"https://addons.mozilla.org/firefox/downloads/latest/$2/latest.xpi\"
  }"
}
has_extension() { grep -qsF "\"$1\"" "$ETC/firefox/policies/policies.json"; }
forget_extension() {
  has_extension "$1" || return 0
  policy firefox "del(.policies.ExtensionSettings[\"$1\"])"
}

bitwarden() {
  repo_app bitwarden || return 1
  extension "$BITWARDEN_ID" bitwarden-password-manager
}

# Changes what a program of Mozilla does for everyone, and keeps what others put there.
policy() { # firefox|thunderbird CHANGE
  local file="$ETC/$1/policies/policies.json" new
  new="$(mktemp)"
  { cat "$file" 2>/dev/null || echo '{}'; } | jq "$2" >"$new" || { rm -f "$new"; return 1; }
  put 644 "$new" "$file"
  rm -f "$new"
}

# Only the starting point: what you change in its settings wins. Always in the bar, no
# reminders of its own, because drg gives them, no button that closes it by accident, no
# welcome page in the place of the message, and a list with names instead of addresses in
# two lines, as rust/core/src/mail.css expects.
MAIL_DEFAULTS='({"mail.biff.show_tray_icon_always": true, "calendar.alarms.show": false, "mail.tabs.drawInTitlebar": false,
  "mail.threadpane.cardsview.rowcount": 2, "mail.addressDisplayFormat": 2, "mailnews.start_page.enabled": false,
  "mail.shell.checkDefaultClient": false} | map_values({Value: ., Status: "default"}))'
thunderbird() {
  mozilla thunderbird || return 1
  policy thunderbird ".policies.Preferences = $MAIL_DEFAULTS + .policies.Preferences"
}
forget_mail_defaults() {
  grep -qs show_tray_icon_always "$ETC/thunderbird/policies/policies.json" || return 0
  policy thunderbird "$MAIL_DEFAULTS as \$ours | .policies.Preferences |= with_entries(select(.value != \$ours[.key]))"
}

# Most printers of today need no driver: those of the network are found by their name
# (Avahi) and those with a cable through ipp-usb. Gutenprint is for the older ones.
printers() {
  repo_app cups cups-filters cups-pk-helper ghostscript system-config-printer avahi nss-mdns ipp-usb \
    gutenprint foomatic-db-gutenprint-ppds || return 1
  local_names
  root systemctl enable --now avahi-daemon.service cups.socket
}
# So that the names ending in .local, those of printers and other computers, lead somewhere.
local_names() {
  local file="$ETC/nsswitch.conf"
  if grep -qsE '^hosts:.*mdns' "$file"; then return 0; fi
  keep "$file"
  root sed -i -E '/^hosts:/ s/\b(resolve|dns)\b/mdns_minimal [NOTFOUND=return] \1/' "$file"
}

# The socket starts it with the first order, so it spends nothing until then. Nobody goes
# into the "docker" group: whoever is in it is root without a password.
docker_app() {
  repo_app docker docker-compose docker-buildx || return 1
  desktop_file drg-docker Docker drg-docker docker-desktop "Development;System;" "StartupWMClass=drg-docker"
  root systemctl enable --now docker.socket
}

# ── Firewall ──
# ufw, the one CachyOS turns on: nothing comes in that was not asked for, everything goes
# out. The rules of the person and the policies of ufw are never touched.
FIREWALL=/etc/drg/firewall # what was already done, so as not to insist
PROC_IPV6=/proc/sys/net/ipv6

firewall_on() { grep -qsx 'ENABLED=yes' "$ETC/ufw/ufw.conf"; }
firewall_did() { grep -qsxF -- "$1" "$FIREWALL"; }
firewall_note() { root sh -c 'mkdir -p "$(dirname "$2")" && echo "$1" >>"$2"' sh "$1" "$FIREWALL"; }

# Somebody else's, which would fight with this one.
other_firewall() {
  local name
  for name in firewalld nftables iptables; do
    [[ ! -e "$ETC/systemd/system/multi-user.target.wants/$name.service" ]] || { echo "$name"; return 0; }
  done
  return 1
}

# Without it, ufw refuses the rules that name an IPv6 address.
ufw_ipv6() { [[ -d "$PROC_IPV6" ]] && ! grep -qsiE '^IPV6="?no' "$ETC/default/ufw"; }

# What has to come in for the rest of drg to work, as "ufw allow" takes it.
firewall_rules() {
  local from port ports="3702"
  # Its own list of who may come in goes on top: this only lets it decide.
  if in_list netbird "$CHOSEN_APPS"; then echo "in on wt0"; fi
  # From the containers to this computer. What they publish does not go through ufw.
  if in_list docker "$CHOSEN_APPS"; then printf '%s\n' "in on docker0" "in on br-+"; fi
  # These ask the whole network at once, so the kernel does not know the answers as such:
  # Windows computers (3702), printers without Avahi (161) and those of QIDI (8989). Only
  # from the local network, and only to the ports that programs get to ask from.
  if in_list printers "$CHOSEN_APPS"; then ports+=" 161"; fi
  if in_list qidi "$CHOSEN_APPS"; then ports+=" 8989"; fi
  for from in 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 $(ufw_ipv6 && echo fe80::/10); do
    for port in $ports; do echo "in proto udp from $from port $port to any port 32768:60999"; done
    # Windows computers that say hello.
    if [[ "$from" == *::* ]]; then port=ff02::c; else port=239.255.255.250; fi
    echo "in proto udp from $from to $port port 3702"
    # Whoever sends something knocks on this port, and says hello to everybody on it.
    if in_list localsend "$CHOSEN_APPS"; then printf '%s\n' "in proto tcp from $from to any port 53317" "in proto udp from $from to any port 53317"; fi
  done
}
# The port of LocalSend closes when it goes. Written off too, so that it opens if it comes back.
close_localsend() {
  local rule rules words
  mapfile -t rules < <(grep -s ' to any port 53317$' "$FIREWALL" || true)
  for rule in "${rules[@]}"; do
    read -ra words <<<"$rule"
    root ufw --force delete allow "${words[@]}" </dev/null || return 1
  done
  ((${#rules[@]} == 0)) || root sed -i '/ to any port 53317$/d' "$FIREWALL"
}

# Whoever comes in by ssh today must not be left outside.
ssh_ports() {
  local wants="$ETC/systemd/system" ports=""
  [[ -e "$wants/multi-user.target.wants/sshd.service" || -e "$wants/sockets.target.wants/sshd.socket" ]] || return 0
  ((DRY)) || ports="$(sudo sshd -T 2>/dev/null | awk '$1 == "port" { print $2 }' || true)"
  echo "${ports:-22}"
}

firewall() {
  local other rule words port
  if other="$(other_firewall)"; then
    note "$(tf "There is already another firewall, {}, so ufw is not turned on." "$other")"
    return 0
  fi
  # Turned off in Settings, or by hand, after drg turned it on: it stays off.
  if in_list firewall "$OLD_APPS" && firewall_did on && ! firewall_on; then return 0; fi
  repo_app ufw || return 1
  if ! firewall_on; then
    for port in $(ssh_ports); do root ufw allow "$port/tcp" comment "drg: ssh" || return 1; done
  fi
  while read -r rule; do
    # Only once: if the person takes one away, it does not come back.
    if firewall_did "$rule"; then continue; fi
    read -ra words <<<"$rule"
    root ufw allow "${words[@]}" comment drg </dev/null || return 1
    firewall_note "$rule" || return 1
  done < <(firewall_rules)
  if ! firewall_on && ! root ufw --force enable; then
    # After a new kernel, its modules are not there until the computer restarts.
    [[ ! -d "/usr/lib/modules/$(uname -r)" ]] || return 1
    root sed -i 's/^ENABLED=.*/ENABLED=yes/' "$ETC/ufw/ufw.conf" || return 1
    note "$(t "The firewall starts when you restart the computer.")"
  fi
  root systemctl enable ufw.service || return 1
  firewall_did on || firewall_note on
}

# Firefox finds both by the links they open. The first use of AutoFirma makes the certificate
# it talks to Firefox with, so it is used once here.
autofirma() {
  # The FNMT's program runs with the default Java, which is the first one to arrive, and
  # AutoFirma brings an older one.
  pacman -T 'java-runtime>=22' >/dev/null 2>&1 || repo_app jre-openjdk || return 1
  aur_app configuradorfnmt autofirma || return 1
  put 755 "$REPO/system/autofirma.sh" "$BIN/autofirma" || return 1
  run "$BIN/autofirma" -help || return 1
  if ((!DRY)) && (($(default_java) < 22)); then
    warn "$(t "The FNMT's program needs Java 22 or later as the default one. To choose it: archlinux-java status, and sudo archlinux-java set with its name.")"
  fi
}
default_java() {
  local version
  version="$(archlinux-java get 2>/dev/null | tr -cd '[:digit:]-' | tr -s - '\n' | sed '/^$/d' | head -n1 || true)"
  echo "${version:-0}"
}

netbird() {
  aur_app netbird-bin netbird-ui-bin && root systemctl enable --now netbird@main.service
}

steam() {
  local drivers
  read -ra drivers <<<"$(graphics lib32-)"
  repo_app "${drivers[@]}" steam
}

desktop_file() { # FILE NAME COMMAND ICON CATEGORIES [MORE]
  local to="${XDG_DATA_HOME:-$HOME/.local/share}/applications/$1.desktop"
  if ((DRY)); then say "+ $to"; return; fi
  mkdir -p "$(dirname "$to")"
  printf '[Desktop Entry]\nType=Application\nName=%s\nExec=%s\nIcon=%s\nCategories=%s\n%s\n' "$2" "$3" "$4" "$5" "${6:-}" >"$to"
}

# In Spanish, its translation goes too.
mozilla() { # firefox|thunderbird
  repo_app "$1" || return 1
  [[ "$DRG_LANGUAGE" != es ]] || repo_app "$1-i18n-es-es"
}

# CachyOS has it ready; on plain Arch it comes from the AUR.
onlyoffice() {
  if ((DRY)) || pacman -Si onlyoffice-bin >/dev/null 2>&1; then repo_app onlyoffice-bin; else aur_app onlyoffice-bin; fi
}

# The same.
localsend() {
  if ((DRY)) || pacman -Si localsend >/dev/null 2>&1; then repo_app localsend; else aur_app localsend-bin; fi
}

libreoffice() {
  repo_app libreoffice-fresh || return 1
  [[ "$DRG_LANGUAGE" != es ]] || repo_app libreoffice-fresh-es
}

# A window with the page and nothing of a browser: system/webapp.py. Google does not let
# anyone sign in like that, so its pages open in a window of Firefox.
web_app() { # NAME TITLE ADDRESS ICON
  local command="firefox --new-window $3"
  if [[ "$3" != *google.com* && "$3" != *youtube.com* ]]; then
    repo_app python-pyqt6-webengine || return 1
    command="drg-web $1"
  fi
  desktop_file "drg-web-$1" "$2" "$command" "$4" "Network;"
}

# What each application is made of. Drivers and the like are not only theirs.
app_packages() {
  case "$1" in
    claude) echo claude-desktop ;;
    firefox | thunderbird) echo "$1" "$1-i18n-es-es" ;;
    nextcloud) echo nextcloud-client ;;
    pika) echo pika-backup ;;
    localsend) echo localsend localsend-bin ;;
    onlyoffice) echo onlyoffice-bin ;;
    libreoffice) echo libreoffice-fresh libreoffice-fresh-es ;;
    netbird) echo netbird-bin netbird-ui-bin ;;
    autofirma) echo autofirma configuradorfnmt ;;
    gaming) echo cachyos-gaming-meta cachyos-gaming-applications ;;
    docker) echo docker docker-compose docker-buildx ;;
    # Not Avahi and its names: other programs use them too.
    printers) echo cups system-config-printer cups-pk-helper ipp-usb gutenprint foomatic-db-gutenprint-ppds ;;
    bitwarden | discord | headsetcontrol | loupe | openrgb | papers | steam | vlc) echo "$1" ;;
  esac
}

app_title() {
  local item text
  for item in "${APPS[@]}"; do
    [[ "${item%%|*}" == "$1" ]] || continue
    text="$(t "${item##*|}")"
    echo "${text%%[,:]*}"
  done
}

have_package() { pacman -Qq "$1" >/dev/null 2>&1; }

app_installed() {
  local package data="${XDG_DATA_HOME:-$HOME/.local/share}/drg"
  case "$1" in
    qidi) [[ -e "$data/qidi/QIDIStudio.AppImage" ]] ;;
    lcd) [[ -d "$data/src/th-linux-lcd" ]] ;;
    ublock) has_extension "$UBLOCK_ID" ;;
    firewall) firewall_on ;;
    *)
      for package in $(app_packages "$1"); do have_package "$package" && return 0; done
      return 1
      ;;
  esac
}

# With what nobody else needs. If another program needs it, pacman refuses and it stays.
remove_app() {
  local package list=() keep=() app data="${XDG_DATA_HOME:-$HOME/.local/share}"
  case "$1" in
    qidi)
      run rm -rf "$data/drg/qidi"
      run rm -f "$data/applications/qidi-studio.desktop" "$data/icons/hicolor/scalable/apps/qidi-studio.svg"
      return
      ;;
    lcd)
      app="$data/drg/src/th-linux-lcd"
      # Only if it knows how to.
      grep -q -- --uninstall "$app/install.sh" || return 1
      run bash "$app/install.sh" --uninstall || return 1
      run rm -rf "$app"
      return
      ;;
    # ufw came with CachyOS, and its rules may be of the person: it is only turned off.
    firewall)
      root ufw disable && root systemctl disable ufw.service
      return
      ;;
    netbird) root systemctl disable --now netbird@main.service || true ;;
    openrgb) forget_lights ;;
    docker)
      run rm -f "$data/applications/drg-docker.desktop"
      root systemctl disable --now docker.socket docker.service || true
      ;;
    printers) root systemctl disable --now cups.socket cups.service || true ;;
    bitwarden) forget_extension "$BITWARDEN_ID" ;;
    ublock) forget_extension "$UBLOCK_ID" ;;
    thunderbird) forget_mail_defaults ;;
    autofirma) root rm -f "$BIN/autofirma" ;;
    localsend) close_localsend || return 1 ;;
  esac
  for package in $(app_packages "$1"); do if have_package "$package"; then list+=("$package"); fi; done
  ((${#list[@]})) || return 0
  # What arrived because of this one but is also wanted for itself has to stay.
  for package in "${BASE[@]}" $CHOSEN_TOOLS $(for app in $CHOSEN_APPS; do app_packages "$app"; done); do
    if have_package "$package"; then keep+=("$package"); fi
  done
  if ((${#keep[@]})); then root pacman -D --quiet --asexplicit "${keep[@]}" || return 1; fi
  root pacman -Rs --noconfirm "${list[@]}"
}

remove_apps() {
  local app
  [[ -n "$REMOVE" ]] || return 0
  for app in $REMOVE; do
    in_list "$app" "$CHOSEN_APPS" || optional "$(tf "Uninstalling {}" "$(app_title "$app")")" remove_app "$app"
  done
  REMOVE=""
  save_answers
}

apps() {
  remove_apps
  local app item name title url icon
  for app in $CHOSEN_APPS; do
    case "$app" in
      claude) optional Claude run "$REPO/system/claude-desktop/build.sh" ;;
      firefox) optional Firefox mozilla firefox ;;
      ublock) optional "uBlock Origin" extension "$UBLOCK_ID" ublock-origin ;;
      thunderbird) optional Thunderbird thunderbird ;;
      bitwarden) optional Bitwarden bitwarden ;;
      nextcloud) optional Nextcloud repo_app nextcloud-client ;;
      pika) optional "Pika Backup" repo_app pika-backup ;;
      localsend) optional LocalSend localsend ;;
      onlyoffice) optional ONLYOFFICE onlyoffice ;;
      libreoffice) optional LibreOffice libreoffice ;;
      vlc) optional VLC repo_app vlc ;;
      discord | loupe | papers) optional "${app^}" repo_app "$app" ;;
      steam) optional Steam steam ;;
      gaming) optional "$(t "gaming packages")" repo_app cachyos-gaming-meta cachyos-gaming-applications ;;
      printers) optional "$(t "Printers")" printers ;;
      firewall) optional "$(t "Firewall")" firewall ;;
      docker) optional Docker docker_app ;;
      netbird) optional NetBird netbird ;;
      autofirma) optional AutoFirma autofirma ;;
      qidi) optional "QIDI Studio" qidi ;;
      headsetcontrol) optional HeadsetControl repo_app headsetcontrol ;;
      openrgb) optional OpenRGB lights ;;
      # It asks its own questions.
      lcd) try th-linux-lcd own_app th-linux-lcd ;;
    esac
  done
  for item in "${WEBAPPS[@]}"; do
    IFS='|' read -r name _ title url icon <<<"$item"
    if in_list "$name" "$CHOSEN_WEBAPPS"; then
      optional "$title" web_app "$name" "$title" "$url" "$icon"
    else
      run rm -f "${XDG_DATA_HOME:-$HOME/.local/share}/applications/drg-web-$name.desktop"
    fi
  done
  open_with
}

# Only when the answer is new: if you changed it somewhere else, that stays.
open_with() {
  local old photos=keep answers
  if in_list loupe "$CHOSEN_APPS"; then photos=loupe; fi
  answers="$OPEN_WEB $OPEN_MAIL $OPEN_VIDEO $OPEN_PDF $photos"
  [[ "$answers" != "$OLD_OPEN" ]] || return 0
  read -ra old <<<"$OLD_OPEN"
  opens "$OPEN_WEB" "${old[0]:-}" x-scheme-handler/http x-scheme-handler/https text/html
  opens "$OPEN_MAIL" "${old[1]:-}" x-scheme-handler/mailto message/rfc822
  opens "$OPEN_VIDEO" "${old[2]:-}" video/mp4 video/x-matroska video/webm video/quicktime video/x-msvideo video/mpeg
  opens "$OPEN_PDF" "${old[3]:-}" application/pdf
  opens "$photos" "${old[4]:-}" image/jpeg image/png image/gif image/webp image/avif image/heic image/jxl image/bmp image/tiff image/svg+xml
  # Written down only now: an installation that stops earlier will do it next time.
  OLD_OPEN="$answers"
  save_answers
}
opens() { # ANSWER PREVIOUS TYPES...
  local app="$1" file
  [[ "$1" != keep && "$1" != "$2" ]] || return 0
  shift 2
  # Arch calls some of these files by their long name.
  for file in "$app" "org.mozilla.$app" "org.gnome.${app^}"; do
    if [[ -e "/usr/share/applications/$file.desktop" ]] || ((DRY)); then
      run xdg-mime default "$file.desktop" "$@"
      return 0
    fi
  done
  warn "$(tf "{} is not installed, so nothing changes for the files it would open." "$app")"
}

# ── Updates ────────────────────────────────────────────────────────────────
# If the repo is private, GitHub's own tool, when it is signed in, opens the door.
newest() { # [FOLDER]
  local dir="${1:-$REPO}" with=() tag
  if have gh && gh auth token >/dev/null 2>&1; then with=(-c credential.helper= -c 'credential.helper=!gh auth git-credential'); fi
  if [[ ! -f "$SIGNERS" ]]; then
    run env GIT_TERMINAL_PROMPT=0 git -C "$dir" "${with[@]}" pull --ff-only --quiet
    return
  fi
  # Whoever got into the account on GitHub could push anything, but not sign it.
  run env GIT_TERMINAL_PROMPT=0 git -C "$dir" "${with[@]}" fetch --quiet --tags origin || return
  [[ -n "$(git -C "$dir" tag --list 'v*')" ]] || return 0
  tag="$(newest_signed "$dir")" || return
  run git -C "$dir" merge --ff-only --quiet "refs/tags/$tag^{commit}"
}

# The highest version with a good signature. One without it does not hide the others.
newest_signed() { # FOLDER
  local tag
  while read -r tag; do
    # The name goes inside what is signed: an old version cannot pass for a new one.
    [[ "$(git -C "$1" cat-file tag "refs/tags/$tag" 2>/dev/null | sed -n '/^$/q; s/^tag //p')" == "$tag" ]] || continue
    if git -C "$1" -c gpg.format=ssh -c gpg.ssh.program=ssh-keygen -c gpg.ssh.allowedSignersFile="$SIGNERS" verify-tag "refs/tags/$tag" 2>/dev/null; then
      printf '%s' "$tag"
      return 0
    fi
  done < <(git -C "$1" tag --list 'v*' --sort=-version:refname)
  return 1
}

# ── New versions from the AUR ──
# Anyone can publish there, and a package that was fine may change hands. So here nothing
# is built without showing first what changed, and sudo is closed while it is built.

aur_pending() { jq -r '.pending[]? | select(.aur) | .name' "${DRG_PENDING:-/var/lib/drg/updates.json}" 2>/dev/null | grep -E '^[a-z0-9@_+][a-z0-9@._+-]*$' || true; }

aur_updates() {
  local name base dir app mine="" others="" wanted="" bases=() ready=() packages=()
  for app in $CHOSEN_APPS; do mine+=" $(app_packages "$app")"; done
  if has_facetimehd; then mine+=" facetimehd-firmware"; fi
  for name in $(aur_pending); do
    if in_list "$name" "$mine"; then wanted+="${wanted:+ }$name"; else others+="${others:+, }$name"; fi
  done
  if [[ -n "$others" ]]; then note "$(tf "From the AUR, and not installed by drg, so you update them yourself: {}" "$others")"; fi
  [[ -n "$wanted" ]] || return 0
  if ((DRY)); then say "+ AUR: $wanted"; return 0; fi
  if ! aur_can_ask; then
    warn "$(tf "Not done: {}" "AUR ($wanted)")"
    return 0
  fi
  bold "AUR"
  for name in $wanted; do
    # Several packages may come from the same place.
    base="$(curl -fsS --max-time 30 --get --data-urlencode "arg[]=$name" "$AUR/rpc/v5/info" | jq -r '.results[0].PackageBase // empty')" || base=""
    if [[ ! "$base" =~ ^[a-z0-9@_+][a-z0-9@._+-]*$ ]]; then warn "$(tf "Not done: {}" "$name")"; continue; fi
    in_list "$base" "${bases[*]}" && continue
    bases+=("$base")
    dir="${XDG_CACHE_HOME:-$HOME/.cache}/drg/aur/$base"
    rm -rf "$dir"
    mkdir -p "$(dirname "$dir")"
    if ! git clone --quiet "$AUR/$base.git" "$dir"; then warn "$(tf "Not done: {}" "$name")"; continue; fi
    if aur_current "$name" "$dir/.SRCINFO"; then continue; fi
    aur_changes "$name" "$dir" | aur_show
    if aur_agrees "$(tf "Install this version of {}?" "$name")"; then
      ready+=("$dir")
    else
      note "$(tf "You left this one as it was: {}" "$name")"
    fi
  done
  ((${#ready[@]})) || return 0
  # What they need comes from the repositories, and sudo is still open for it.
  local needs=()
  mapfile -t needs < <(for dir in "${ready[@]}"; do aur_needs "$dir/.SRCINFO"; done | sort -u)
  if ((${#needs[@]})); then mapfile -t needs < <(pacman -T "${needs[@]}"); fi
  if ((${#needs[@]})); then root pacman -S --needed --noconfirm --asdeps "${needs[@]}" || return 1; fi
  close_sudo
  for dir in "${ready[@]}"; do
    optional "$(basename "$dir")" env -u PACMAN_AUTH -C "$dir" PKGDEST="$dir/drg-built" makepkg --noconfirm
    while IFS= read -r name; do
      if in_list "$(pacman -Qpq "$name" 2>/dev/null)" "$wanted"; then packages+=("$name"); fi
    done < <(compgen -G "$dir/drg-built/*.pkg.tar*" | grep -v '\.sig$')
  done
  ((${#packages[@]})) || return 0
  # With "-k", sudo asks again and does not remember the answer.
  say "$(t "They are built. Your password again, to install them:")"
  try AUR sudo -k pacman -U --noconfirm "${packages[@]}"
}

aur_can_ask() { [[ -t 0 && -t 1 ]]; }

# What a package needs to be built and to run.
aur_needs() { awk '$1 ~ /^(depends|makedepends|checkdepends)(_x86_64)?$/ && $2 == "=" { print $3 }' "$1"; }

# From the version that is installed to the new one; the whole of it, if that one is not there.
aur_changes() { # NAME FOLDER
  local commit from="" installed
  installed="$(pacman -Q "$1" 2>/dev/null | cut -d' ' -f2)"
  # The oldest one with that version, of them all: whatever was changed later without saying
  # so shows, even if the number went back to hide it.
  while read -r commit; do
    if [[ "$(aur_version <(git -C "$2" show "$commit:.SRCINFO" 2>/dev/null))" == "$installed" ]]; then from="$commit"; break; fi
  done < <(git -C "$2" rev-list --reverse HEAD)
  # The empty folder, as git calls it.
  git -C "$2" diff --no-color --no-ext-diff --no-textconv --text "${from:-4b825dc642cb6eb9a060e54bf8d69288fbee4904}" HEAD -- . ':!.SRCINFO'
}

# Without the codes that would let a file hide part of itself from the terminal.
aur_show() {
  local colors='s/^(\+.*)$/\x1b[32m\1\x1b[0m/; s/^(-.*)$/\x1b[31m\1\x1b[0m/; s/^(@@.*|diff .*)$/\x1b[1m\1\x1b[0m/'
  # Those of one byte, those of two, and the ones that turn the text around.
  LC_ALL=C tr -d '\000-\010\013-\037\177' | LC_ALL=C sed -E 's/\xc2[\x80-\x9f]|\xe2\x80[\xaa-\xae]|\xe2\x81[\xa6-\xa9]/?/g' | sed -E "$colors" | if have less; then less -FRX; else cat; fi
}

aur_agrees() {
  local answer
  read -r -p "  $1 [$(t "y")/N] " answer </dev/tty || return 1
  [[ "${answer,,}" == y || "${answer,,}" == "$(t "y")" ]]
}

# From here on nobody becomes root without typing the password.
close_sudo() {
  [[ -z "${SUDO_LOOP:-}" ]] || kill "$SUDO_LOOP" 2>/dev/null || true
  SUDO_LOOP=""
  sudo -k
}

# The packages keep their own copies on each change. This one has a name, is kept longer
# and goes before everything else.
copy_of_system() {
  have snapper && [[ -e "$SNAPPER" ]] || return 0
  root snapper -c root create --type single --cleanup-algorithm number --userdata important=yes --description "Before drg update"
}

update() {
  optional "$(t "Copy of the system")" copy_of_system
  optional "$(t "Looking for a new version of SSDragons-hypr")" newest
  if [[ "$(cat /etc/drg/version 2>/dev/null)" != "$(version)" ]]; then
    # The new version installs itself, and the packages with it.
    run "$REPO/install.sh" --yes || warn "drg"
  else
    step "$(t "Packages")" root pacman -Syu --noconfirm
    if in_list claude "$CHOSEN_APPS"; then optional Claude run "$REPO/system/claude-desktop/build.sh"; fi
    if in_list qidi "$CHOSEN_APPS"; then optional "QIDI Studio" qidi; fi
    if has_facetimehd; then optional "$(t "Webcam")" webcam_driver; fi
  fi
  aur_updates || warn "$(tf "Not done: {}" AUR)"
  # So that the bar knows. Without sudo, which may be closed by now: system/drg.rules allows it.
  optional "$(t "Updates")" run systemctl --no-ask-password start drg-updates.service
}

# The list, the question and the change are of limine-snapper-restore.
undo() {
  if ! have limine-snapper-restore || [[ ! -e "$SNAPPER" ]]; then die "$(t "This computer does not keep copies of the system.")"; fi
  bold "$(t "Go back to how it was")"
  say "$(t "Choose a copy by its date. The system and its applications go back; your files and settings do not change.")"
  say "$(t "If the computer does not even start, the same copies are in the boot menu.")"
  echo
  run sudo limine-snapper-restore
}

# ── The way back ───────────────────────────────────────────────────────────
uninstall() {
  bold "$(t "Uninstalling. Applications and your settings stay.")"
  local unit before link kept
  for unit in brcmfmac-sleep.service drg-watts.service drg-updates.timer drg-health.timer; do
    [[ -e "/etc/systemd/system/$unit" ]] || continue
    # Not "--now": stopping the Wi-Fi unit is harmless, but there is no need.
    root systemctl disable "$unit"
    root rm -f "/etc/systemd/system/$unit"
  done
  root rm -f "$WAKE_CPUS_CONF" "$FIREWALL_POLICY"
  # Without the rule, and with a look at each camera, they work again.
  root rm -f "$CAMERA_RULES" "$DEVICE_RULES" /etc/systemd/system/drg-camera.service
  root rm -rf /run/drg-camera
  [[ ! -e "$LIGHTS" ]] || forget_lights
  root udevadm control --reload || true
  root udevadm trigger --action=change --subsystem-match=video4linux --subsystem-match=media --subsystem-match=hidraw || true
  if grep -qs "$SHARE" /etc/greetd/config.toml; then
    root systemctl disable greetd.service
    put_back /etc/greetd/config.toml
    put_back /etc/pam.d/greetd
    before="$(cat "$KEEP/display-manager" 2>/dev/null || true)"
    # Without the login screen there was before, the text one is the way in.
    if [[ -z "$before" ]] || ! root systemctl enable --force "$before"; then
      root systemctl set-default multi-user.target
    fi
  fi
  if [[ "$(plymouth-set-default-theme 2>/dev/null || true)" == drg ]]; then
    before="$(cat "$KEEP/plymouth-theme" 2>/dev/null || echo spinner)"
    root plymouth-set-default-theme "$before"
    # mkinitcpio.conf and limine stay: they work with any boot screen, and they may
    # hold later changes of yours.
    root rm -rf /usr/share/plymouth/themes/drg
    rebuild_initramfs
  fi
  # Without drg nobody else would give the reminders.
  forget_mail_defaults || true
  root systemctl daemon-reload
  # Before /etc/drg goes, which is where the previous ones are.
  forget_keyboard_rules
  put_back "$ETC/fwupd/fwupd.conf"
  root rm -rf "$SHARE" "$(dirname "$UPDATES")" /var/lib/drg /etc/pam.d/drg-lock /etc/drg /etc/systemd/system/drg-{updates,health}.service \
    /etc/polkit-1/rules.d/50-drg.rules
  for unit in "${BINARIES[@]}" drg-web; do root rm -f "/usr/local/bin/$unit"; done
  for link in "$CONFIG/hypr" "${XDG_DATA_HOME:-$HOME/.local/share}/fonts/drg" "$CONFIG"/systemd/user/drg-{session.target,equalizer.service}; do
    [[ -L "$link" ]] || continue
    run rm "$link"
    kept="$(compgen -G "$link.before-drg-*" | sort | tail -n1 || true)"
    [[ -z "$kept" ]] || run mv "$kept" "$link"
  done
  # Of the web pages added in Settings, their sessions stay, like the rest of your files.
  run rm -f "${XDG_DATA_HOME:-$HOME/.local/share}"/applications/drg-{web-*,app-*,docker}.desktop
  run rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}"/{themes,icons}/drg-*
  if grep -qsF 'Generated by "drg apply"' "$CONFIG/gtk-4.0/gtk.css"; then run rm "$CONFIG/gtk-4.0/gtk.css"; fi
  for link in "$HOME"/.thunderbird/*/chrome/user{Chrome,Content}.css "$CONFIG"/thunderbird/*/chrome/user{Chrome,Content}.css; do
    if grep -qsF 'Generated by "drg apply"' "$link"; then run rm "$link"; fi
  done
  for link in "$CONFIG"/gtk-{3,4}.0/gtk.css; do
    [[ ! -e "$link" ]] || continue
    kept="$(compgen -G "$link.before-drg-*" | sort | tail -n1 || true)"
    [[ -z "$kept" ]] || run mv "$kept" "$link"
  done
  if [[ -e "$CONFIG/fish/config.fish" ]]; then
    run sed -i -e '/^# drg: the greeting of the terminal$/d' -e '\#^test -r .*/system/drg\.fish; and source #d' "$CONFIG/fish/config.fish"
  fi
  for unit in gtk-theme icon-theme font-name color-scheme; do
    run gsettings reset org.gnome.desktop.interface "$unit" || true
  done
  say "$(t "Done.")"
}

# The bar and the wallpaper start again with the new version, if they were open. As soon as
# they can: the old ones would apply the themes in the old way while the applications install.
restart_bar() {
  if ((DRY)) || [[ -z "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]] || ! have pidof || ! pidof -q drg-shell; then return 0; fi
  drg apply || true
  pkill -x drg-shell || true
  hyprctl dispatch 'hl.dsp.exec_cmd("drg-shell")' >/dev/null || true
  # The wallpaper too: it is open from the start of the session to its end.
  pkill -xf 'drg-scene --wallpaper' || true
  hyprctl dispatch 'hl.dsp.exec_cmd("drg-scene --wallpaper")' >/dev/null || true
}

finish() {
  bold "$(t "Done.")"
  if ((!DRY)); then
    drg check >/dev/null || warn "drg check"
    # The ones added from the gallery.
    drg theme update || warn "drg theme update"
  fi
  local w
  for w in "${NOTES[@]}"; do say "$w"; done
  for w in "${WARNINGS[@]}"; do printf '  \033[33m%s\033[0m\n' "$w"; done
  if ((${#WARNINGS[@]})) && [[ "$LOG" != /dev/null ]]; then say "$(tf "The details are in {}" "$LOG")"; fi
  [[ "$WHAT" != all ]] || say "$(t "Restart the computer to enter the new desktop. Super + H shows the shortcuts.")"
}

goodbye() {
  local code=$?
  [[ -z "${SUDO_LOOP:-}" ]] || kill "$SUDO_LOOP" 2>/dev/null || true
  if ((code)) && [[ -n "${UI_SPIN:-}" ]]; then
    ui_spin_end "$UI_BAD" 31 "$UI_TITLE"
    # Why, right here.
    awk '/^=== / { text = ""; next } { text = text $0 "\n" } END { printf "%s", text }' "$LOG" | tail -n 15 | sed 's/^/    /' >&2
    printf '\n  %s\n' "$(tf "The details are in {}" "$LOG")" >&2
  fi
  ((code == 0)) || printf '\n\033[31m%s\033[0m\n' "$(t "It stopped halfway. Run it again: what is done stays done.")" >&2
}

main() {
  # First of all, for the language of whatever goes wrong.
  load_answers
  while (($#)); do
    case "$1" in
      --apps) WHAT=apps ;;
      --update) WHAT=update YES=1 ;;
      --uninstall) WHAT=uninstall ;;
      --undo) WHAT=undo ;;
      --yes | -y) YES=1 ;;
      --dry-run) DRY=1 ;;
      -h | --help) sed -n '2,/^$/s/^# \{0,1\}//p' "$REPO/install.sh"; return ;;
      *) die "$(tf "I do not know {}. Try --help." "$1")" ;;
    esac
    shift
  done
  check_computer
  if [[ "$WHAT" == undo ]]; then
    undo
    return
  fi
  trap goodbye EXIT
  # Ctrl + C in a question leaves the terminal as it was.
  trap 'ui_close; exit 130' INT
  if [[ "$WHAT" == all || "$WHAT" == apps ]]; then
    ((YES)) || [[ -t 0 && -t 1 ]] || die "$(t "Without a terminal it cannot ask: use --yes.")"
    ask
    save_answers
  fi
  if ((!DRY)); then
    LOG="${XDG_STATE_HOME:-$HOME/.local/state}/drg/install.log"
    mkdir -p "$(dirname "$LOG")"
    : >"$LOG"
  fi
  become_root
  if [[ "$WHAT" == uninstall ]]; then
    uninstall
    return
  fi
  if [[ "$WHAT" == update ]]; then
    update
    finish
    return
  fi
  if [[ "$WHAT" == all ]]; then
    step "$(t "Packages")" packages
    step "$(t "Building SSDragons-hypr. The first time takes a few minutes.")" build
    step "$(t "Configuration")" configure
    step "$(t "Services")" services
    if has_facetimehd; then optional "$(t "Webcam")" webcam_driver; fi
    restart_bar >>"$LOG" 2>&1
    if [[ "$LOGIN" == yes ]]; then step "$(t "Login screen")" login_screen; fi
    if [[ "$SPLASH" == yes ]]; then optional "$(t "Boot screen")" boot_screen; fi
  fi
  apps
  finish
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then main "$@"; fi
