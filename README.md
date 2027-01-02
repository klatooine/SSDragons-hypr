# SSDragons-hypr

![Boot screen with the SuperSonic Dragons logo](art/screenshots/boot.jpg)

[![check](https://github.com/klatooine/SSDragons-hypr/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/klatooine/SSDragons-hypr/actions/workflows/check.yml)
[![version](https://img.shields.io/github/v/tag/klatooine/SSDragons-hypr?label=version)](https://github.com/klatooine/SSDragons-hypr/tags)
[![license](https://img.shields.io/github/license/klatooine/SSDragons-hypr)](LICENSE)

Hyprland desktop for Arch and CachyOS. The bar, launcher, notifications, settings, lock screen, login
screen and animated wallpapers are written in Rust, on iced and wgpu. It does not use Waybar, Rofi or Mako.

[Website](https://www.ssdragons.com) ·
[Install](#install) ·
[Themes](#themes) ·
[Shortcuts](#shortcuts) ·
[Architecture](#architecture) ·
[Security](#security) ·
[Manual](docs/manual.md)

| | |
|---|---|
| ![Space theme with the calendar and a terminal open](art/screenshots/space.jpg) | ![Neon Tokyo theme with the launcher open](art/screenshots/neon.jpg) |
| **Space**: calendar and terminal | **Neon Tokyo**: launcher and calculator |
| ![Supersonic Dragons theme with the sound panel open](art/screenshots/supersonic.jpg) | ![Ember theme with three notifications](art/screenshots/ember.jpg) |
| **Supersonic Dragons**: 16-band equalizer | **Ember**: notifications |
| ![Overview of all the workspaces](art/screenshots/workspaces.jpg) | ![Lock screen in Neon Tokyo](art/screenshots/lock.jpg) |
| Workspace overview | Lock screen |
| ![Alt + Tab with a picture of each window](art/screenshots/alt-tab.jpg) | ![Thunderbird in the Supersonic Dragons theme](art/screenshots/thunderbird.jpg) |
| `Alt + Tab` | Thunderbird, drawn like the theme |

The screenshots come from a test session, with made-up networks, mail and events.

## Install

You need Arch or CachyOS on x86_64, and a user with `sudo`. Run this as that user, not as root:

```sh
sudo pacman -Syu --needed git; git clone https://github.com/klatooine/SSDragons-hypr ~/drg; bash ~/drg/install.sh
```

The installer asks for the language (English or Spanish), keyboard, weather city and applications, then:

1. Installs the packages and builds the Rust programs into `/usr/local/bin`.
2. Links `~/.config/hypr` to `~/drg/hypr`. An existing one is renamed to `hypr.before-drg-<date>`.
3. Enables the services, including a daily check for updates and another of the disks and the firmware.
4. Sets up the login screen (greetd) and the boot screen (Plymouth), if you said yes to them. Its
   [picture](docs/manual.md#startup-picture) can be changed.
5. Installs the applications you ticked. The [list](docs/manual.md#applications) comes with most of them
   ticked, so read it before accepting.

You can run it again at any time. It remembers your answers.

| Command | |
|---|---|
| `~/drg/install.sh --dry-run` | print what it would do, without changing anything |
| `drg update` | update the system, the AUR packages drg installed, and drg |
| `drg firmware` | update the firmware of the computer and its devices with fwupd, asking before each one |
| `drg undo` | go back to the Btrfs snapshot from before an update; needs snapper and limine-snapper-sync, as on CachyOS |
| `drg install` | change which applications are installed |
| `~/drg/install.sh --uninstall` | remove drg and restore the previous configuration; applications stay |

`drg` is the short name used for the command, the programs and the folders.

### Hardware

It runs on a 2015 MacBook Pro with Intel graphics and on a desktop with an NVIDIA card. Resolution
and scale are automatic. A computer that needs its own settings gets a file in [`hypr/hosts`](hypr/hosts).

On the MacBook Pros that need them, the installer also adds fixes for
[Wi-Fi after sleep, slow wake-up and the webcam](docs/manual.md#macbook-pro).

## Themes

A theme is a folder with a `theme.toml`, its wallpapers and a WGSL shader. The shader draws the animated
wallpaper and the screensaver. Each has its own font for the bar, the titles and the clock of the lock screen;
the rest is in one that is easier to read.

| Theme | Corners | Font | Animated scene |
|---|---|---|---|
| Space | round | Oxanium | ship's cabin, radar sweeps, a turning galaxy |
| Neon Tokyo | cut | Tilt Neon | rain, steam and failing neon signs |
| Matrix | square | VT323 | code rain that forms the dragon |
| Ember | cut | New Rocker | lava, smoke and sparks |
| Arctic | round | Comfortaa | aurora and snow over a frozen lake |
| de_dust | cut | Black Ops One | dust, lamps and a bomb being defused |
| Supersonic Dragons | cut | Racing Sans One | a synthwave grid and sonic booms |
| Blade Rainner | round | Zen Dots | rain and fog on a street at night |
| Dragon Ball | round | Bangers | the Kame House by day and by night, a turtle and a golden cloud that flies past |
| Your wallpaper | round | Righteous | takes its colors from any picture you choose |

<details>
<summary>Screenshots of Matrix, de_dust, Blade Rainner, Arctic and Dragon Ball</summary>

| | |
|---|---|
| ![Matrix theme with the sound panel open](art/screenshots/matrix.jpg) | ![de_dust theme with the launcher open](art/screenshots/de_dust.jpg) |
| **Matrix** | **de_dust** |
| ![Blade Rainner theme with Settings open](art/screenshots/blade-rainner.jpg) | ![Arctic theme with Settings open](art/screenshots/arctic.jpg) |
| **Blade Rainner** | **Arctic** |
| ![Dragon Ball theme with Settings open](art/screenshots/dragon-ball.jpg) | ![Dragon Ball theme at night, with the golden cloud](art/screenshots/dragon-ball-night.jpg) |
| **Dragon Ball** | **Dragon Ball**, at night |

</details>

`drg theme ember` changes these at once, without logging out:

| | |
|---|---|
| Hyprland | borders, corners, gaps, shadows, animations |
| Bar, panels, lock screen, login screen | colors, font, shape of the meters and workspace buttons |
| kitty | the 16 colors, font and transparency |
| Thunar and other GTK programs | colors, corners and font; open GTK 4 programs change when reopened |
| Thunderbird | [layout](docs/manual.md#mail-and-calendars), colors, corners and fonts; changes when reopened |
| Papirus icons | color of the folders |

To make one, copy a folder of [`themes`](themes) to `~/.local/share/drg/themes/<name>`, edit it and run
`drg check`. Wallpapers go in `~/Documents/wallpapers/<theme>`.

Themes made by other people are in the [gallery](gallery): `drg theme gallery` lists them and
`drg theme add <name>` installs one. Each is reviewed first, and can only have colors, shapes and pictures:
no shaders or other code.

## Shortcuts

`Super + H` lists all of them, and Settings, Apps and shortcuts, [changes their keys](docs/manual.md#shortcuts).

| Keys | |
|---|---|
| `Super + Space` | launcher: applications, [files](docs/manual.md#launcher) and sums |
| `Super + A` | all the applications |
| `Alt + Tab` | the windows, with a picture of each one |
| `Super + W` | all the workspaces |
| `Super + Enter` | terminal |
| `Super + Shift + Enter` | drop-down terminal |
| `Super + B` / `F` / `E` | browser, files, mail |
| `Super + V` | sound output, input and equalizer |
| `Super + Shift + S` | copy an area of the screen, or a window with `Space` |
| `Super + Shift + R` | record the screen; again to stop |
| `Super + Shift + T` | copy the text inside an area of the screen (OCR) |
| `Super + Ctrl + G` | game mode: no effects, no animated wallpaper, no notifications |
| `Super + Shift + Space` | settings |
| `Super + Esc` | lock, log out, suspend, restart, shut down |

On a touchpad, three fingers sideways change workspace, three up open the applications and three down show
the workspaces. The vertical swipes and the four-finger ones [can be changed](docs/manual.md#touchpad).

Settings, Apps and shortcuts, also turns web pages into applications, such as Apple Music: they
[open with Firefox, without tabs or address bar](docs/manual.md#web-pages-as-applications).

Typing in Settings [searches all the options](docs/manual.md#settings), in English or Spanish.
With a Logitech Superlight, Superlight 2 or G Pro Wireless, Settings, Devices, Mouse, also has its
[DPI and polling rate](docs/manual.md#dpi-and-polling-rate), and the bar its battery. With a SteelSeries Arctis Nova 7,
Settings, Devices, Headset, [moves the sound to it when it turns on](docs/manual.md#headset) and its wheel balances
the game and the chat. With OpenRGB, [the lights of the computer](docs/manual.md#lights) follow the theme.
Another mouse or headset is [a small file that you can add](devices/README.md).
Docker has [its own window](docs/manual.md#docker), with containers, images, volumes, networks and disk space.

Most settings are also commands, such as `drg night-light sun` or `drg equalizer rock`. `drg help` lists them.

## Architecture

About 45,000 lines of Rust, tests included, with `unsafe_code = "forbid"` in the workspace.

| Program | Draws | Wayland protocol | Talks to |
|---|---|---|---|
| `drg-shell` | bar, panels, notifications, tray | wlr-layer-shell | Hyprland over its socket; NetworkManager, BlueZ and power-profiles-daemon over D-Bus |
| `drg-scene` | animated wallpaper and screensaver, 30 fps | wlr-layer-shell | wgpu |
| `drg-lock` | lock screen | ext-session-lock | PAM |
| `drg-greeter` | login screen | wlr-layer-shell | greetd |
| `drg-docker` | the Docker window | Wayland window | `drg-docker-root`, as root, through a pipe |
| `drg` | nothing, it is the command | | the others, over a socket |

The wallpaper stays still on battery and in game mode. If the login screen fails, a text one takes its
place. If the lock screen fails, `hyprlock` does.

| Folder | |
|---|---|
| [`hypr`](hypr) | Hyprland configuration, in Lua: shortcuts, rules, gestures, permissions, one file per computer |
| [`rust`](rust) | the programs: `core`, `shell`, `scenes`, `lock`, `docker` and `drg` |
| [`rust/vendor`](rust/vendor) | patched `iced_wgpu`, `layershellev` and `sessionlockev`, with [the reasons](rust/vendor/README.md) |
| [`themes`](themes) | colors, shapes, wallpapers and shaders |
| [`gallery`](gallery) | where the themes of other people are, and how to send one |
| [`system`](system) | systemd units, udev and polkit rules, boot screen, login, update scripts |
| [`i18n`](i18n) | translations |

Measured on a MacBook Pro 15" from 2015 (i7-4770HQ, integrated graphics):

| Launcher | Clipboard | All the applications | Settings | Wake from sleep |
|---|---|---|---|---|
| 28 ms | 28 ms | 31 ms | 38 ms | 1.8 s |

For the panels, the median time to open. For the wake, the part of the kernel.

## Security

These defaults limit ordinary programs. They are not a sandbox: malware running as your user could flip the
same switches.

| | |
|---|---|
| Webcam | off at every start: udev leaves `/dev/video*` to root until you switch it on. The bar names the application using it |
| Screen | Hyprland asks before a program captures the screen on its own |
| Network | ufw blocks incoming connections, except [what drg's own parts need](docs/manual.md#firewall) and ssh if its server was already on |
| Security updates | a daily check installs the fixes Arch rates high or critical; those that need the kernel or drivers wait for `drg update` |
| AUR | `drg update` shows what changed in each package, asks, and builds it without sudo |
| Themes of other people | colors and pictures only, checked one by one, from the exact commit that was [reviewed](gallery#reviewing-one) |
| drg itself | after the first install, `drg update` only moves to versions signed with the key in [`system/signers`](system/signers) |

## Development

On Arch, the installer leaves everything needed to build. On Ubuntu, the
[CI workflow](.github/workflows/check.yml) lists the packages.

```sh
cd ~/drg/rust
cargo build --release
cargo test --workspace
cargo clippy --workspace --all-targets
../tests/installer.sh
```

The [manual](docs/manual.md#development) covers the tests that need a session, measuring what a shader costs,
and adding a language. Bugs and ideas go in [Issues](https://github.com/klatooine/SSDragons-hypr/issues).

## Credits and license

The code is [MIT](LICENSE). The logo, some of the wallpapers and the fonts have their own terms, listed in
[CREDITS.md](CREDITS.md).

Matrix takes its colors and wallpapers from [bjarneo](https://github.com/bjarneo/omarchy-matrix-theme), and
Blade Rainner from [Jan Wunsch](https://github.com/yumhum/omarchy-blade-rainner-theme).
