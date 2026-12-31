# SSDragons-hypr

![The boot screen: the SuperSonic Dragons logo](art/screenshots/boot.jpg)

A hand-built Hyprland desktop, written in Rust, for CachyOS and Arch: bar, launcher, notifications,
settings, lock and login screens, boot screen and an installer. Its themes change everything at once:
window shapes, wallpaper, animations, terminal, files and icons.

| | |
|---|---|
| ![Space](art/screenshots/space.jpg) | ![Neon Tokyo](art/screenshots/neon.jpg) |
| **Space.** The calendars of Thunderbird and the greeting of the terminal. As a screensaver, the radars of the cabin sweep and the galaxy turns | **Neon Tokyo.** The launcher, which is a calculator too |
| ![Matrix](art/screenshots/matrix.jpg) | ![Ember](art/screenshots/ember.jpg) |
| **Matrix**, after [bjarneo's](https://github.com/bjarneo/omarchy-matrix-theme). Sound, with the equalizer. As a screensaver, code rain that writes the dragon | **Ember.** Notifications: the lower edge says how long they have left |
| ![Supersonic Dragons](art/screenshots/supersonic.jpg) | ![de_dust](art/screenshots/de_dust.jpg) |
| **Supersonic Dragons.** Sound: where it comes out, the equalizer and where it goes in | **de_dust.** The launcher again. As a screensaver, somebody leaves a bomb in the crate |
| ![Blade Rainner](art/screenshots/blade-rainner.jpg) | ![Arctic](art/screenshots/arctic.jpg) |
| **Blade Rainner**, after [Jan Wunsch's](https://github.com/yumhum/omarchy-blade-rainner-theme). Settings, with its six wallpapers. As a screensaver, the rain falls on the street | **Arctic.** Settings |
| ![Lock screen](art/screenshots/lock.jpg) | ![All the workspaces](art/screenshots/workspaces.jpg) |
| **Lock screen**, in Neon Tokyo | **All the workspaces**, in Space |

Taken in a test session without a graphics card, with made-up networks, mail and events.

Inside, the command, the folders and the programs are called `drg`.

## Install

On a fresh CachyOS or Arch, as your own user, paste this line:

```sh
sudo pacman -Syu --needed git; git clone https://github.com/klatooine/SSDragons-hypr ~/drg; bash ~/drg/install.sh
```

It asks for the language, the keyboard, the mouse scroll, the city for the weather and which applications you
want, and remembers the answers. Run the same line, or `~/drg/install.sh`, whenever you want to repeat it.

| | |
|---|---|
| `drg update` | update everything: system, AUR, Claude and the desktop itself |
| `drg install` | choose applications again (also in Settings, Applications) |
| `~/drg/install.sh --dry-run` | see what it would do |
| `~/drg/install.sh --uninstall` | go back; applications and settings stay |

What it does, in order:

1. Installs the packages of the desktop and the terminal tools you ticked.
2. Builds the programs and leaves them in `/usr/local/bin`.
3. Links `~/.config/hypr` to this folder. What was there is kept beside it, with the date.
4. Enables the services: processor watts, power profiles, network, Bluetooth, Avahi (which finds other
   computers and printers on the network), the daily look at the updates and, only on a Mac with the
   BCM43602 Wi-Fi card, the fix described below.
5. Login screen (greetd) and boot screen (Plymouth), if you want them.
6. Applications, and which one opens web pages, mail, videos and PDF files. Loupe opens the photos. Bitwarden brings
   its Firefox extension, and uBlock Origin blocks the ads there.

### The Claude app

Anthropic publishes [Claude for Linux](https://code.claude.com/docs/en/desktop-linux.md) for
Debian and Ubuntu only; **Arch is not officially supported**. `system/claude-desktop/build.sh`
downloads their package, checks their signature and turns it into an Arch one. The app does not
update itself: run that script, or the installer, to get a new version. Super + C opens it.

### Hardware

- **MacBook Pro 15" 2015 (MacBookPro11,4)**: its BCM43602 Wi-Fi card (`14e4:43ba`) hangs when
  the computer wakes up. `system/brcmfmac-sleep.service` unloads the driver before sleeping and
  loads it again afterwards. The installer only enables it: starting it by hand cuts the Wi-Fi.
- **MacBook Pro from 2013 to 2017 (MacBookPro11 to 14)**: after deep sleep their firmware makes
  the kernel take many seconds to turn the processors on. `system/wake-cpus.sh` turns off all but
  the first just before sleeping, and turns them on again afterwards. It sleeps as deeply as before.
- **Any other computer**: automatic resolution and scale. For settings of its own, copy
  `hypr/hosts/generic.lua` as `hypr/hosts/<name-of-the-computer>.lua`.

## Use

`Super + H` shows every shortcut. These are the first ones to know:

| | |
|---|---|
| `Super + Space` | launcher and calculator |
| `Super + A` | all the applications |
| `Super + W` | all the workspaces |
| `Super + Enter` | terminal |
| `Super + C` | Claude |
| `Super + B` / `F` / `E` | browser, files, mail |
| `Super + V` | sound: output, input and equalizer |
| `Super + Shift + Space` | settings: themes, screen, animations, keyboard and mouse, printers, updates... |
| `Super + Ctrl + G` | game mode |
| `Super + Esc` | lock, log out, suspend, restart, shut down |

Everything can be changed from the terminal too: `drg help`.

**All the applications.** `Super + A`, or three fingers up on the touchpad: the whole screen, in order.
Type to search, move with the arrows and open with Enter.

**Power menu.** `Super + Esc`. Type to leave only the options that match, such as `res` for Restart, and
Enter does it; the arrows move too. The English names work in every language.

![The power menu with "res" typed](art/screenshots/power.jpg)

**All the workspaces.** `Super + W`, or three fingers down: a picture of each one with its windows. A
click, or the arrows and Enter, goes there; the last one is new. The pictures are taken on opening it,
stay in memory and are not kept anywhere.

**Touchpad.** Settings, Touchpad, chooses what each swipe does; `drg gesture` does too. They act when the
fingers lift, and taking them back first cancels them. On a computer without a touchpad that section
does not show. The other things they can do: the launcher, full screen, close the window,
notifications, settings or nothing.

| Swipe | As it comes |
|---|---|
| 3 fingers sideways | the workspace beside, following the fingers; this one does not change |
| 3 fingers up | all the applications |
| 3 fingers down | all the workspaces |
| 4 fingers up | maximizes the window, or puts it back; with the drop-down terminal in view, puts it away |
| 4 fingers down | drop-down terminal |
| 4 fingers left or right | nothing |

**Games.** Game mode turns off effects, animated wallpaper and notifications. To have it only
while a game runs, put `drg play %command%` in its Steam launch options.

**Wallpapers.** They are the pictures in `~/Documents/wallpapers/<theme>`. Put one there and it
shows up in the settings. `drg wallpaper add picture.jpg` does it too. The new ones that come with an
update are put there once: the ones you delete do not come back. If a theme drops one, the update
takes away the copy it gave you, never a picture of yours.

**Updates.** Once a day `system/updates.sh` looks for updates and the bar tells about them. The
security ones that Arch marks as high or critical are installed on their own, with everything
they need; if they need the kernel, the drivers or a package that would break another, they wait
for a whole update. Arch does not support updating only a part, so doing the whole one often is
still the best. The [security tracker](https://security.archlinux.org) of Arch is kept by hand
and misses many recent problems: it is a help, not a guarantee.

From the AUR, `drg update` only updates what the installer put there. It shows what changed since the
version you have and asks before building it; while it builds, sudo is closed, and it asks for the
password again to install it. The first installation shows nothing.

**Signed versions.** With `system/signers` in the repo, a computer only updates drg to a version (a tag
such as `v2026.12.31`) signed by one of them, so getting into the GitHub account is not enough to get
into the computers. Without that file, which is how it comes, `drg update` takes the latest there is.
`system/release.sh --key` makes your key and that file, once; then `system/release.sh` signs and
publishes each version. `ssct` and `th-linux-lcd` go by the same rule: `system/release.sh <folder>`.

**Files and icons.** Thunar and the other GTK programs take the colors, corners and font of the
theme, and Thunar the transparency too. The icons are Papirus, with the folders in the color of
the theme. `drg apply` writes both (`rust/core/src/gtk.rs`), and open windows change on the spot;
only GTK 4 programs have to be opened again.

"Open Terminal Here", with the right button on a folder, opens kitty there. `Ctrl + H` shows and hides
the hidden files (also in the ⋮ menu, View, Show Hidden Files), and Thunar remembers it.

On the left it has Development, Downloads and Documents. Drag another folder there to add it; the right
button takes one away, and an update does not bring it back.

**Compressed files.** File Roller opens them, and Thunar extracts and creates them with the right button:
zip, 7z (with password too) and tar. The rar ones only open. Its windows float, and when it asks whether
to replace a file, the question stays in front of everything until it is answered.

**Firewall.** On by default, with ufw, the one of CachyOS: nothing comes in from the network that was not
asked for, and everything goes out. drg only opens what its own parts need: NetBird's network, which has its own
rules; the containers of Docker, towards this computer; and, from the local network, the answers of printers and
of computers with shared folders. If the ssh server was on, it stays open.

Settings, Firewall, turns it on and off, lets in ssh or Steam's Remote Play, opens other ports for the local
network and takes away the rules given by hand. "Apply" asks for the password once, whatever the number of
changes. The rest of ufw stays at hand: `sudo ufw status numbered` shows every rule.

Your rules stay, and one of drg's that you delete does not come back; neither does the firewall, if you turn
it off. The ports that a container publishes do not go through ufw: `-p 127.0.0.1:8080:80` keeps one for this
computer only. Where firewalld, nftables or iptables already runs as a service, drg leaves it alone.

![Settings, Firewall](art/screenshots/firewall.jpg)

**Phones.** With the cable and unlocked, they show up on the left in Thunar. On an Android, choose "File
transfer" in the notice about the USB; on an iPhone, answer "Trust". The iPhone shows its photos and the
documents of the applications that share them; Apple does not let anyone see the rest.

**Network folders.** "Browse Network", on the left in Thunar, shows the computers with Windows, the Macs
and the NAS that share folders; those with Windows can take half a minute. For one that does not show,
`Ctrl + L` and its address: `smb://computer/folder`, `sftp://user@computer` or `davs://address`. The
password can stay in the keyring.

**Printers.** Settings, Printers, finds them on its own: those of the network, which take a second or two,
and those with a cable. "Add" leaves one ready to print, and a click on an added one prints a test page,
makes it the default, resumes it or removes it. It shows too when one is out of paper, jammed or does not
answer. Whoever can use sudo changes them without a password. CUPS comes by default; most printers need
no driver, and Gutenprint brings those of many older ones. For one that does not show, "Other settings"
adds it by its address.

![Settings, Printers, with made-up ones](art/screenshots/printers.jpg)

**Docker.** With Compose and Buildx: `sudo docker compose up`. It starts with the first order, not with
the computer, so containers with a `restart` policy also wait for it; `sudo systemctl enable
docker.service` changes that. Its images and volumes are in `/var/lib`, which belongs to the system:
`drg undo` takes them back too.

**Terminal.** A new terminal greets with the dragon and the computer (`drg hello`, with fastfetch).
The dragon comes in three sizes, in the colors of the theme, and the width of the window decides
which one, beside the text or above it. Until the first command it follows the window.

**SSH.** The agent starts with the session, so `ssh-add` and `git` find it. The first time a key with
a password is used, a window asks for it and can keep it in the keyring, which opens on logging in.

**WhatsApp.** `Super + G` opens it in a window with nothing of a browser: `system/webapp.py`, with
its own session apart from Firefox. What it links to opens in the browser. The window never
leaves its page, because it does not show the address.

**Permissions.** The webcam is off until you switch it on, with the camera in the bar, in Settings, Privacy,
or with `drg camera on`, and each start of the computer begins with it off. Off, no application can open
it, and one that was using it loses it. While it is in use, the bar shows in red which application has it.
A call with the camera off says that there is none: switch it on and choose it again.

The webcam of the Macs from 2013 to 2017 needs a driver that Linux does not bring. On those, and only on
those, the installer adds [facetimehd](https://github.com/patjak/facetimehd) (`system/facetimehd`) and
Apple's firmware, from the AUR. There, switching off does not cut an application that already has the
camera, and the Mac does not go to sleep until that one closes it: the red name in the bar says which.

WhatsApp and Telegram ask before using the camera, the microphone or the screen; Settings, Privacy, takes
back what was allowed for good. Hyprland asks when a program captures the screen on its own
(`hypr/permissions.lua`), except for the captures of the desktop. That starts with the next session.

This stops applications that take more than they should, not a program made to do harm: running as you, it
could flip the same switch or use the capture tools of the desktop. Folders such as Downloads are not covered.

![Settings, Privacy, and the camera in the bar](art/screenshots/privacy.jpg)

**Clipboard.** `Super + Alt + V` shows what was copied in this session. It is forgotten when the next one
starts, since passwords go through there too.

**Digital certificate.** Settings, Certificate, loads yours into Firefox: choose the `.p12` or `.pfx`
file and type its password, which is not kept anywhere. AutoFirma, an option in the applications that is
not ticked, signs with it from the web pages. With it comes the FNMT's program to ask for a certificate,
which Firefox opens from their page. The AUR's AutoFirma only finds the certificates of a Firefox from
before version 147; `system/autofirma.sh` shows it where the new ones keep them.

![Settings, Certificate, with a made-up one](art/screenshots/certificate.jpg)

**QIDI Studio.** With an NVIDIA card its launcher sets `WEBKIT_DISABLE_DMABUF_RENDERER=1`; without it,
it does not start there. From a terminal, the variable goes before the AppImage by hand.

**Applications.** Settings, Applications (`drg install`) installs what is ticked. Unticking one that
was ticked before uninstalls it, after asking; files and settings stay. What was installed some
other way is left alone.

**Going back.** `drg update` keeps a copy of the system first, when there is Btrfs with snapper, as
CachyOS sets it up. `drg undo`, or Settings, Updates, goes back to one of them; if the computer does
not even start, they are in the boot menu too. The files and settings of the person stay as they
are, so a later `drg update` brings the new version again.

**Copies of your files.** Going back only covers the system. For the files there is Pika Backup, which
comes by default; Settings, Updates opens it too. It copies nothing until it is told where to: "Setup
Backup" asks for the place, an external disk or a server, and a password. Keep that password somewhere
else too, because without it nobody can open the copies. Then turn on the regular ones in its "Schedule"
tab. They are made while the session is open, and a notice says when the disk is missing or one fails.
With Steam, leave out `~/.local/share/Steam`, which takes a lot of room and can be downloaded again.

![Pika Backup, and where Settings opens it](art/screenshots/backup.jpg)

**Captures.** `Print` draws on an area; with `Super`, `Super + Shift` or `Alt` it saves the screen,
an area or the window. `Super + Shift + T` copies the text of an area, in Spanish or English, read
on this computer. `Super + Shift + R` records an area, or a whole screen with a click, with the
sound of the computer and never the microphone; the same keys, or the red mark in the bar, stop it.

**Sound.** `Super + V`: where it comes out and where it goes in, their volumes and an **equalizer**: flat,
natural, bass, rock, pop or voice. **+ Advanced** unfolds its 16 bands: moving one, with the mouse or its
wheel, makes a curve of your own, "Custom", from the one that was on. It acts on whichever output is in use
and goes from one to another without cutting the music; `drg equalizer rock` does it too. Flat, which is how
it comes, is the sound with nothing in between. The others lower everything a little first, so that what
they raise does not distort, and leave it in stereo. Screen recordings keep the sound from before the
equalizer.

**Night light.** Off, always on, or from dusk to dawn with the sun of the city of the weather
(without a city, from 20:00 to 7:00). By hand, `Super + N` lasts until the sun changes it.

**Monitors.** Settings, Screen, draws them as they stand on the desk: drag each one to its place, and
turn it with the arrow in its corner; the thick line is its foot. They always end up side by side, so
the mouse can go from one to another. Click one to see its size, refresh rate and scale. Nothing is
kept until you say that it looks right, and each one is remembered by what it is, not by where it is
plugged in. On a narrow screen the bar leaves out the graphics card, the disk and the song. The login
screen turns too.

<img src="art/screenshots/vertical.jpg" width="420" alt="A vertical monitor, with Settings, Screen">

With two or more, any of them can be **fixed**, in the same place: `Super + 1…0` and the rest of the
workspace shortcuts change only the other one, and the fixed one keeps its windows. Bring a window to
it with the mouse or with `Super + Ctrl + arrows`. When you switch it on, it keeps what it is showing.
If it is unplugged, its windows wait behind a small screen in the bar, and go back when it returns.

**Themes.** Each says with `rotation` whether it takes its turn when they are random; Settings,
Themes, changes it. "Your wallpaper" (`from_wallpaper = true`) takes its colors from the picture.

**Calendars.** The ones added to Thunderbird show up in the calendar of the bar, with a notice
before each event. Those of the internet need "Offline Support" ticked in their properties, in
Thunderbird. drg ticks it for the new ones, from the next time Thunderbird starts, and leaves alone
the ones you untick. They are as recent as the last time Thunderbird was open.

**Mail.** Once it has an account, Thunderbird starts with the session and waits in the bar, with a red
mark when there is unread mail. Super + Q hides its window; its menu in the bar is where it quits.
New mail arrives as a notice.

**Weather.** From [Open-Meteo](https://open-meteo.com), which only gets the coordinates of the
city. Finding the city by the connection asks ipinfo.io, only when you say yes; `--yes` counts as one.

**A Mac with º and < swapped.** The settings, under Keys and mouse, swap them back. It only
touches the Apple keyboard.

**Mouse scroll.** It comes inverted: the page follows your finger on the wheel, as on a phone. The
installer asks, and Settings, Keys and mouse, or `drg mouse-scroll normal` turn it the other way.
The touchpad does not change.

**Languages.** The desktop speaks English and Spanish. For another one, copy `i18n/es.toml` as
`i18n/<language>.toml` and translate the right side; the tests say if anything is missing.

## Inside

| | |
|---|---|
| `rust/core` | themes, settings, translations, generated files |
| `rust/shell` | bar, panels, notifications, wallpaper and screensaver |
| `rust/lock` | lock screen and login screen |
| `rust/drg` | the `drg` command |
| `themes/<name>` | colors, shapes, wallpapers and the animated scene |
| `hypr` | Hyprland configuration, in Lua |
| `system` | services, login, boot screen, the webcam's switch, the Claude package |

```sh
cd rust && cargo test --workspace && cargo clippy --workspace --all-targets
tests/installer.sh
xvfb-run tests/webapp.py     # what WhatsApp and Telegram may use; needs PyQt6-WebEngine
python3 tests/fixed.py .   # fixed monitors, in a hidden Hyprland; from a session with drg
```

Before and after touching the scene of a theme, see what each frame costs the graphics card:

```sh
cd rust && WGPU_BACKEND=gl DRG_REPO=$PWD/.. cargo run --release -p scenes --example cost -- space 2880 1800 60
```

GitHub runs the same checks on every push, and looks once a week for known problems in the libraries. A change that people can see changes this file too, and its
screenshot if there is one.

If the login screen ever fails, a plain text one takes its place. If the lock screen fails,
`hyprlock` does. If both do, `Ctrl + Alt + F3` opens a terminal.

The code is [MIT](LICENSE). The wallpapers, the logo and the fonts have their own terms, and some themes
are copied from others: [CREDITS.md](CREDITS.md) says whose each thing is.
