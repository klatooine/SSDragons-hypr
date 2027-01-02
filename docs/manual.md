# Manual

What each part does, how to change it and what it does not cover. To install, see the
[README](../README.md#install).

**Desktop:**
[settings](#settings) ·
[launcher](#launcher) ·
[applications and workspaces](#applications-and-workspaces) ·
[power menu](#power-menu) ·
[touchpad](#touchpad) ·
[mouse and keyboard](#mouse-and-keyboard) ·
[shortcuts](#shortcuts) ·
[monitors](#monitors) ·
[themes and wallpapers](#themes-and-wallpapers) ·
[startup picture](#startup-picture) ·
[night light](#night-light) ·
[sound](#sound) ·
[captures](#captures) ·
[clipboard](#clipboard) ·
[games](#games) ·
[terminal and SSH](#terminal-and-ssh) ·
[languages](#languages)

**Applications and files:**
[applications](#applications) ·
[files](#files) ·
[mail and calendars](#mail-and-calendars) ·
[weather](#weather) ·
[WhatsApp and Telegram](#whatsapp-and-telegram) ·
[web pages as applications](#web-pages-as-applications) ·
[Claude](#claude) ·
[printers](#printers) ·
[Docker](#docker) ·
[digital certificate](#digital-certificate) ·
[QIDI Studio](#qidi-studio)

**System:**
[updates](#updates) ·
[going back](#going-back) ·
[backups](#backups) ·
[computer health](#computer-health) ·
[firewall](#firewall) ·
[webcam and permissions](#webcam-and-permissions) ·
[MacBook Pro](#macbook-pro) ·
[settings for one computer](#settings-for-one-computer) ·
[if the screen stays locked](#if-the-screen-stays-locked) ·
[development](#development)

## Launcher

`Super + Space`. Type the name of an application, a document or a folder, or a sum: `20% of 350`,
`15 in to cm`. Choose with the arrows. Enter opens it, or copies the result. Right click on a file shows it
in its folder.

![The launcher with "lis" typed, showing applications and files](../art/screenshots/launcher.jpg)

It looks for files from the second letter, by name, not by what they say inside. Several words can go in any
order, and some of them can be in the name of the folder: `lisbon tickets`. The closest name goes first and,
among equals, the last one that changed.

It looks in your home folder. It leaves out hidden files, network folders, and what programs make for
themselves, such as `node_modules`. What is inside git repositories goes after the rest. The list is made
when the launcher opens and stays in memory.

A file opens with the program chosen for its kind. If there is none, its folder opens.

## Applications and workspaces

`Super + A`, or three fingers up, shows all the applications. Type to search, move with the arrows, open
with Enter.

`Super + W`, or three fingers down, shows a picture of each workspace. Click one, or use the arrows and
Enter; the last one is new. The pictures are taken when it opens and stay in memory.

`Alt + Tab` shows a picture of each window, of all the workspaces, with the last ones used first and the
number of the workspace of each one. Keep Alt down and press Tab to go on, or Shift + Tab to go back; the
arrows work too. Letting go of Alt jumps to the chosen window, a click jumps to any of them, and Esc stays
where you were. A quick `Alt + Tab` goes to the window before without showing anything. What is in a hidden
workspace only appears while that workspace is in view.

![Alt + Tab with six windows open](../art/screenshots/alt-tab.jpg)

## Power menu

`Super + Esc`. Type to filter: `res` leaves Restart, and Enter runs it without asking again. The English
names work in every language.

![The power menu with "res" typed](../art/screenshots/power.jpg)

## Touchpad

Change the swipes in Settings, Devices, Touchpad, or with `drg gesture <which> <what>`. They act when the fingers
lift; moving them back first cancels.

| Swipe | Default |
|---|---|
| 3 fingers sideways | next or previous workspace; this one is fixed |
| 3 fingers up | all the applications |
| 3 fingers down | all the workspaces |
| 4 fingers up | maximize the window or restore it; hides the drop-down terminal if it is in view |
| 4 fingers down | drop-down terminal |
| 4 fingers left or right | nothing |

They can also open the launcher, notifications or settings, make the window full screen, or close it.

## Settings

The cog of the bar, or `Super + Shift + Space`. There are seven sections, in alphabetical order, and each one
has its pages at the top. A number on the cog and on System says how many updates are waiting.

**Search.** Start typing, wherever you are in Settings. The arrows choose, Enter goes to the option and marks
it, and those that are only on or off can be changed from the results. It knows other words too, in English and
in Spanish: "hz", "raton", "wallpaper" or "cortafuegos" find theirs in either language. The launcher
(`Super + Space`) also finds the options.

![Searching in Settings](../art/screenshots/settings.jpg)

## Mouse and keyboard

Settings, Devices, shows what is plugged in, and a way to the options of each.

![Settings, Devices](../art/screenshots/devices.jpg)

The mouse wheel comes inverted, as on a phone. The installer asks, and Settings, Devices, Mouse, or
`drg mouse-scroll normal` changes it. The same page has the speed of the pointer, its acceleration and the
buttons for left-handed people (`drg mouse speed 60`, `drg mouse acceleration off`, `drg mouse left-handed on`).
None of this affects the touchpad.

If a Mac has the `º` and `<` keys swapped, Settings, Devices, Keyboard, swaps them back, only for the Apple keyboard.

### DPI and polling rate

The battery of a wireless mouse is in the bar, next to the notifications, while the mouse is on. This
works with any mouse whose battery Linux can read.

With a mouse that drg knows, Settings, Devices, Mouse, also has the DPI, the polling rate and other values that
come and go with game mode. It only lists what the mouse supports as it is connected.
Today they are the Logitech Pro X Superlight, the Superlight 2 and the G Pro Wireless, and
[anybody can add theirs](../devices/README.md) with a small file that `drg device report` writes.

![Settings, Devices, Mouse, with a Superlight 2](../art/screenshots/mouse.jpg)

| Command | |
|---|---|
| `drg mouse` | what the mouse has now |
| `drg mouse dpi 800` | change the DPI |
| `drg mouse rate 1000` | change the polling rate, in Hz |
| `drg mouse game 800 4000` | other DPI and polling rate while game mode is on; `drg mouse game off` removes them |
| `drg mouse default` | go back to the profile stored in the mouse |
| `drg device` | the mice and headsets that drg knows |

drg does not write to the memory of the mouse. It keeps your values in `~/.config/drg/settings.toml` and
applies them each time the mouse wakes up. While they apply, the profile stored in the mouse is off,
including any buttons you changed in G HUB.

It needs no other program. Do not use it together with Solaar or Piper: both change the same values.
Through the receiver of the Superlight 2 (`046d:c54d`) it needs a kernel that supports it; with an older
one, use the cable.

## Headset

With a headset that drg knows, Settings, Devices, Headset, has its options, and the bar its battery.

- **The sound goes to the headset when it turns on**, and back to the output that was there when it turns off.
- **ChatMix.** The wheel of the headset turns up the chat programs and turns down everything else, or the other
  way around. You choose which programs count as chat.
- **Inside the headset:** hearing your own voice, turning itself off when nobody uses it, and its equalizer.
  The headset does not say what it has, so nothing is marked until you choose.

![Settings, Devices, Headset, with an Arctis Nova 7](../art/screenshots/headset.jpg)

drg talks by itself to the SteelSeries Arctis Nova 7 family: 7, 7X and 7P, their Gen 2 and 2026 versions, and the
Diablo and World of Warcraft editions. [Anybody can add others](../devices/README.md#a-headset) that speak the same
language. For other wireless headsets, install
[HeadsetControl](https://github.com/Sapd/HeadsetControl) from Settings, Apps and shortcuts: drg uses it with the
ones that it supports, with the options that each one has.

| Command | |
|---|---|
| `drg headset` | its battery and its wheel |
| `drg headset voice medium` | hear your own voice: `off`, `low`, `medium` or `high` |
| `drg headset off-after 30` | minutes without use until it turns off; 0 is never |
| `drg headset equalizer bass` | `flat`, `bass`, `focus` or `smiley` |

This is what [ssct](https://github.com/klatooine/ssct) does, and the settings are in the same file,
`~/.config/ssct/config.toml`. Only one of the two can do it: installing drg stops the service of ssct, and if ssct is
running, drg only shows the headset and offers to take over. ssct is still there for other desktops.

## Lights

The lights of the computer (RGB) can follow the theme. Tick OpenRGB in Settings, Apps and shortcuts, and Settings,
Devices, Lights, appears.

- **Like the theme**, from its first color to the second along each strip, one color for everything, or off.
- **Each part** can have its own color, or be off.
- They go off while the screen is locked, and when the computer sleeps or shuts down. Both can be changed.
- **Fans and strips plugged into the motherboard** shine with it, but a connector does not know how many lights it
  has: turn the number up until the last one shines. It is once for each connector.

![Settings, Devices, Lights](../art/screenshots/lights.jpg)

| Command | |
|---|---|
| `drg lights` | the parts there are, and their connectors |
| `drg lights theme` | like the theme; also `off`, or a color such as `"#22dcf5"` |
| `drg lights "#ff0000" "<part>"` | only that part; `drg lights rest "<part>"` undoes it |
| `drg lights brightness 50` | of 100 |

[OpenRGB](https://openrgb.org) is the one that talks to the hardware, and what it does not know does not appear.
It runs as `drg-lights.service`, which only listens inside the computer, with a user of its own that can
open the devices with lights and nothing else. Its window, if you open it, connects to that service.

**The memory is left out.** Its lights share a wire with the chip that holds its XMP profile, and OpenRGB has an
[open report](https://gitlab.com/CalcProgrammer1/OpenRGB/-/issues/4934) of that chip getting corrupted with DDR5.
The memory is off in OpenRGB and, unless the memory is known to be DDR4 or older, the service cannot open that wire at all. Some
motherboards have their own lights on it, and those do not appear either.
Logitech is left out too, because drg talks to those mice by itself.

## Shortcuts

`Super + H` lists them. To change one, open Settings, Apps and shortcuts, Shortcuts, click it and press
the new keys: a letter, F1 to F12 or a key such as Space or Enter, with Super or Alt, and Ctrl or Shift if you like. If another
shortcut has those keys, it asks before taking them. Any of them can also be left without keys, or go back to
the ones it came with.

![Settings, Shortcuts](../art/screenshots/shortcuts.jpg)

**New shortcut for an application**, at the top, works with any in the menu: search for it, choose it
and press its keys.

The numbers, the arrows, the comma, the period, Print, the mouse and the media keys always do the same.

The changes are in `~/.config/drg/settings.toml`, which updates do not touch. If an update brings a new
shortcut with keys that you gave to another, yours stays and the new one comes without keys.

`drg shortcut` lists the names, `drg shortcut browser super+i` changes one, and `none` or `default` in place
of the keys leaves it without them or as it came. `drg shortcut app:org.gimp.GIMP.desktop super+i` adds one for an
application, by its `.desktop` file. The rest of this manual gives the keys they come with.

## Monitors

Settings, Screens, draws the monitors. Drag each one to its place and turn it with the arrow in its corner;
the thick line marks its foot. Click one for its resolution, refresh rate and scale. A change has to be
confirmed to be kept. Monitors are remembered by what they are, not by port, and the login screen uses the same
layout.

<img src="../art/screenshots/vertical.jpg" width="420" alt="A vertical monitor with Settings, Screens, open">

With two or more, any of them can be **fixed**: `Super + 1…0` and the other workspace shortcuts then act on
the rest, and the fixed one keeps its windows. Move a window to it with the mouse or with
`Super + Ctrl + arrows`. If it is unplugged, its windows wait behind an icon in the bar until it returns.

On a narrow screen the bar leaves out the graphics card, the disk and the song.

## Themes and wallpapers

Settings, Appearance, or `drg theme <name>`. The theme and the wallpaper can be fixed or random at each start.
Only the themes ticked there take part in the random rotation.

The wallpaper changes by itself every 30 minutes, always among those of the theme in use. Settings, Appearance, or
`drg wallpaper-every 15|30|off`, changes that. It waits while game mode is on.

Wallpapers are the pictures in `~/Documents/wallpapers/<theme>`. Put one there, or run
`drg wallpaper add picture.jpg`. An update adds new wallpapers once, so the ones you delete do not come
back. If a theme drops one, only the copy drg gave you is removed.

Your own themes go in `~/.local/share/drg/themes/<name>`, with a name that drg does not use. `drg check` says what is wrong with a theme. The options are explained in
[Space's `theme.toml`](../themes/space/theme.toml).

### Themes of other people

`drg theme gallery` lists the reviewed ones and `drg theme add <name>` installs one, which then shows up in
Settings, Appearance. It stays out of the random rotation until you tick it. `drg theme remove <name>` takes it out with
its wallpapers, except the ones you added or changed.

`drg update` brings them to the last version reviewed. With the address of a git repo instead of a name,
`drg theme add` installs a theme that nobody has reviewed; to update it, add it again.

They have no animated scene of their own: drg moves the wallpaper slowly instead. The login screen cannot read
your folder, so with one of these themes it shows Space. [How to send yours](../gallery/README.md#sending-yours).

## Startup picture

Settings, Appearance, Startup, changes the picture of the boot screen: the dragon, the green dragon, a wallpaper of the
theme in use or one of your own. Yours are the pictures in `~/Documents/wallpapers/startup`. One without a
background, such as a logo, takes the place of the dragon; any other fills the screen.

![Settings, Startup, with a picture chosen](../art/screenshots/startup.jpg)

It asks for your password and makes the startup files again, which takes about a minute: do not turn the
computer off meanwhile. If they cannot be made, the previous picture comes back. The dragon is never replaced:
if yours could not be read, it is what shows, and the password of an encrypted disk is asked for all the same.

![The password of an encrypted disk, over a picture](../art/screenshots/startup-password.jpg)

From a terminal: `drg boot-image picture.jpg`, or `drg boot-image default`. It needs the boot screen of drg,
which the installer offers.

## Night light

Off, on, or from dusk to dawn using the sun of the weather city; without a city, from 20:00 to 7:00.
`Super + N` switches it by hand until the sun changes it. `drg night-light 3500` sets the warmth in kelvin.

## Sound

`Super + V` chooses the output and the input, and has an equalizer: flat, natural, bass, rock, pop or voice.
**+ Advanced** shows its 16 bands; moving one makes a curve of your own, "Custom". It follows the output in
use without cutting the sound.

Flat bypasses the equalizer. The other curves lower the volume a little first, to avoid distortion, and
output stereo. Screen recordings take the sound from before the equalizer.

## Captures

| Keys | |
|---|---|
| `Super + Shift + S` | copy an area, without saving a file |
| `Super + Shift + A` | an area, to draw on it |
| `Super + F6` or `Super + Print` | the whole screen |
| `Super + Shift + F6` or `Super + Shift + Print` | an area |
| `Alt + F6` or `Alt + Print` | the active window |
| `Super + Shift + T` | copy the text of an area, in Spanish or English; tesseract reads it on your computer |
| `Super + Shift + R` | record an area, or a whole screen with a click; again, or the red mark in the bar, to stop |

Wherever an area is chosen, `Space` changes to choosing a window, and back. `Esc` cancels.

Recordings have the sound of the computer and never the microphone.

## Clipboard

`Super + Alt + V` shows what was copied in this session. It is erased when the next one starts, because
passwords go through it too.

## Games

Game mode, `Super + Ctrl + G`, turns off effects, the animated wallpaper and notifications. To use it only
while a game runs, put this in its Steam launch options:

```
drg play %command%
```

## Terminal and SSH

A new terminal shows the dragon and the details of the computer, sized to the window. `drg hello` prints it
again.

The SSH agent starts with the session, and `ssh-add` and `git` find it. The first time a key with a password
is used, a window asks for it and can save it in the keyring, which opens when you log in.

## Languages

English and Spanish. For another one, copy [`i18n/es.toml`](../i18n/es.toml) to `i18n/<language>.toml` and
translate the right-hand side. The tests report anything missing.

## Applications

`drg install`, or Settings, Apps and shortcuts. It installs what you tick. Unticking something ticked before
uninstalls it, after asking; its files and settings stay. Anything installed another way is left alone.
The list goes by sections. Move with the arrows or `j` and `k`; `Space` ticks, `Enter` goes on and `Esc` goes back.

| | |
|---|---|
| Ticked | Claude, Firefox, uBlock Origin, Thunderbird, Bitwarden, Nextcloud, Pika Backup, [LocalSend](https://localsend.org), ONLYOFFICE, Discord, Loupe, firewall, printers, Docker, NetBird, QIDI Studio, Steam, CachyOS gaming packages, WhatsApp |
| Not ticked | HeadsetControl (wireless headsets that drg does not know by itself), OpenRGB ([lights](#lights)), VLC, Papers, LibreOffice, AutoFirma, [th-linux-lcd](https://github.com/klatooine/th-linux-lcd) (Thermaltake screen; ticked if there is one), Telegram, YouTube, Gmail, Google Calendar |
| Terminal tools | vim, GitHub CLI, base-devel, openssh, ripgrep, fd, fzf, btop, unzip, man-db; all ticked |

The CachyOS gaming packages are only in the repositories of CachyOS. The installer also asks which
application opens web pages, mail, videos and PDF files.

## Files

Thunar and the GTK programs use the colors, corners and font of the theme, and the Papirus folders its
color. `Ctrl + H` shows hidden files. "Open Terminal Here", in the menu of a folder, opens kitty.

Development, Downloads and Documents are on the left. Drag a folder there to add it. One you remove does not
come back with an update.

**Compressed files.** zip, 7z (also with a password) and tar can be opened, extracted and created from the
menu of a file. rar archives can be opened, not created.

**Phones.** Connect the cable and unlock the phone. On Android, choose "File transfer" in the USB notice. On
an iPhone, tap "Trust"; Apple only gives access to the photos and to the documents that applications share.

**Network folders.** "Browse Network" shows the Windows computers, Macs and NAS that share folders. Windows
ones can take half a minute. If one does not appear, press `Ctrl + L` and type its address:
`smb://computer/folder`, `sftp://user@computer` or `davs://address`.

## Mail and calendars

Once Thunderbird has an account, it starts with the session and waits in the bar, with a red mark for unread
mail. `Super + Q` hides its window; quit it from its menu in the bar. New mail arrives as a notification.

Thunderbird's calendars appear in the calendar of the bar, with a notice before each event. drg only reads
them. Online calendars need "Offline Support" ticked in their properties; drg ticks it for new ones the next
time Thunderbird starts. The events are as recent as the last time Thunderbird was open.

![Thunderbird with the folders as icons, and open over the list](../art/screenshots/thunderbird-folders.jpg)

**Look.** Thunderbird takes the colors, corners and fonts of the theme, with only the list and the message in
view. The usual folders, such as Inbox and Sent, are a column of icons; with the pointer or the keyboard it opens
over the list with all of them. The events beside the mail start closed (`F11` opens them). Letters with
a design of their own are adapted to the dark by Thunderbird; its button, which appears with the pointer over
the header, shows them as they were sent. What you send does not change.

Thunderbird reads its look only when it starts. When you change the theme, drg reopens it if it is hidden in the
bar; if it is in view or you are writing, it does so when you close it with `Super + Q`. With a theme made from the
wallpaper it always waits for the next time.

Settings, Appearance, "Thunderbird like the theme", or `drg mail-style off`, gives Thunderbird its own look back.
drg writes `userChrome.css` and `userContent.css` in each profile, and leaves alone those you made yourself.
Mozilla does not promise that these files keep working, so a new version of Thunderbird can leave something out
of place until drg is updated.

## Weather

From [Open-Meteo](https://open-meteo.com), which receives only the coordinates of the city. Finding the city
from your connection asks ipinfo.io, and only if you say yes; `install.sh --yes` counts as a yes.

## WhatsApp and Telegram

`Super + G` opens WhatsApp in its own window, without a browser: [`system/webapp.py`](../system/webapp.py),
with a session separate from Firefox. Links open in the browser. Telegram works the same way.

## Web pages as applications

Settings, Apps and shortcuts: type a name and an address, such as `music.apple.com`, and the page shows up among
the applications. It opens with Firefox in its own window, without tabs, address bar or buttons. From a
terminal: `drg app add "Apple Music" music.apple.com`; to open it, `drg app open apple-music`.

- Each one has its own session, apart from your Firefox: you sign in once in each. Removing it deletes that
  session.
- `Ctrl + L` shows the address, to check where you are. A link that opens in another tab shows the tabs too
  until you close it, and the windows that a page opens, such as those to sign in, show their address.
- The extensions that drg puts in Firefox, uBlock Origin and Bitwarden, are there as well. They install the
  first time it opens.
- Updates leave them alone: they are in `~/.local/share/applications/drg-app-*.desktop` and
  `~/.local/share/drg/web-apps`.

What hides the browser is a style, [`system/web-app.css`](../system/web-app.css). Mozilla does not promise to
keep supporting those, so a new Firefox may need changes in it.

![Settings, Apps and shortcuts, with two web pages](../art/screenshots/web-apps.jpg)

## Claude

`Super + C`. Anthropic publishes the [Claude desktop app](https://code.claude.com/docs/en/desktop-linux) for
Debian and Ubuntu; **Arch is not supported by them**.
[`system/claude-desktop/build.sh`](../system/claude-desktop/build.sh) downloads their package, checks its
signature and repacks it for Arch. The app does not update itself: `drg update` does.

## Printers

Settings, Devices, Printers, finds the ones on the network and on USB. "Add" leaves one ready. Click an added one to
print a test page, make it the default, resume it or remove it. It also shows when one is out of paper,
jammed or not answering. Users with `sudo` can change printers without a password.

Most printers need no driver, and Gutenprint covers many older ones. "Other settings" adds one by address.

![Settings, Printers, with made-up printers](../art/screenshots/printers.jpg)

The test page has the dragon of the terminal in the colors of the theme, a summary of the computer and a strip
with the inks. It says the same as `drg hello`, without the shell: no user, computer name or address.

![The test page, with made-up data](../art/screenshots/test-page.jpg)

## Docker

Comes with Compose and Buildx, and is used with `sudo`: nobody is added to the `docker` group, because its
members are root without a password.

The Docker window, in the launcher, shows containers, images, volumes, networks and disk space. Containers
of the same Compose project go together, and start and stop together. It asks for your password once, each
time it opens, and only carries out the orders below: it cannot create containers.

| Key | What it does |
|---|---|
| `j` `k`, arrows | move; `g` and `G` go to the first and the last |
| `l` or Enter, `h` or Esc | open the details, close them |
| `s` | start or stop a container, or the whole project |
| `r` | restart |
| `o` | logs, the last 500 lines |
| `t` | a terminal inside the container, with `sudo` |
| `d` | remove, after asking |
| `/` | search |
| `1` to `5`, Tab | sections |

Images, volumes and networks in use cannot be removed from there. The values of the variables of a container
stay hidden until you ask for them, because there are often passwords among them. Disk space frees what is
not used: images, stopped containers, volumes and the build cache.

![The Docker window, with a container open](../art/screenshots/docker.jpg)

The window talks to Docker through [`drg-docker-root`](../rust/docker/src/daemon.rs), which runs as root
while the window is open. If your user can already use Docker without `sudo`, it does not ask for a password.

Docker starts with the first command, or when its window opens, not with the computer, so containers with a
`restart` policy wait for it too. To stop it: `sudo systemctl stop docker.socket docker`. To start it at boot: `sudo systemctl enable docker.service`. Images and volumes live in `/var/lib`, so
`drg undo` takes them back as well.

## Digital certificate

Settings, Privacy and security, Certificate, loads a `.p12` or `.pfx` into Firefox. The password is not saved.

AutoFirma, for signing with the Spanish administration, is in the list of applications, not ticked. It comes
with the FNMT's program for requesting a certificate. [`system/autofirma.sh`](../system/autofirma.sh) makes
the AUR package find the profiles of Firefox 147 and later.

![Settings, Certificate, with a made-up certificate](../art/screenshots/certificate.jpg)

## QIDI Studio

With an NVIDIA card, its launcher sets `WEBKIT_DISABLE_DMABUF_RENDERER=1`, because it does not start without
it. If you open the AppImage from a terminal, set the variable yourself.

## Updates

`drg update` updates the system, the applications and drg, in that terminal. Settings, System, Updates, opens it too.

![Settings, Updates, with seven waiting](../art/screenshots/updates.jpg)

**Daily check.** [`system/updates.sh`](../system/updates.sh) looks for updates once a day. The cog of the bar
and the Updates section show how many are waiting, without counting drg itself. Fixes that Arch rates high or
critical are installed on their own, unless they need the kernel, the drivers or a package that would break
another. Arch does not support partial updates, so a full `drg update`
is still the better choice. Arch's [security tracker](https://security.archlinux.org) is kept by hand and
misses many recent problems. The automatic fixes and the daily notice can be turned off in Settings, System, Updates.

**AUR.** Only the packages drg installed are updated. It shows the changes since your version and asks before
building. sudo is closed during the build and asks for the password again to install. The first installation
of a package does not show its contents.

**Signed versions.** Once installed, a computer only updates drg to a tag, such as `v2026.12.31`, signed by a
key in [`system/signers`](../system/signers). Access to the GitHub account is not enough to publish an
update. The first installation takes what is in `main`.

For a fork: replace `system/signers`. `system/release.sh --key` creates your key and adds it to that file,
and `system/release.sh` signs and publishes a version. Without the file, `drg update` follows `main`.

## Going back

On Btrfs with snapper, as CachyOS sets it up, `drg update` takes a snapshot first. `drg undo`, or Settings,
System, Updates, goes back to one. If the computer does not start, the snapshots are in the boot menu. Your files
and settings do not change.

## Backups

`drg undo` covers the system, not your files. For those there is Pika Backup, which copies nothing until you
set it up:

1. "Setup Backup" asks for an external disk or a server, and a password. Keep the password somewhere else:
   without it the backups cannot be opened.
2. Turn on the regular backups in its "Schedule" tab. They run while the session is open, and a notice says
   if one fails or the disk is missing.
3. If you use Steam, exclude `~/.local/share/Steam`. It is large and can be downloaded again.

![Settings, Backups](../art/screenshots/backup.jpg)

## Computer health

Settings, System, Computer health, shows the disks, the free space and the firmware updates. A notice says when
something changes for the worse; click it to open that section.

**Disks.** [`system/health.sh`](../system/health.sh) asks each internal or USB disk for its SMART data once a
day, with `smartctl`. A disk that is not spinning is not woken up.

| State | When | Notice |
|---|---|---|
| About to break | the disk reports itself as failing | every day |
| With errors | reallocated or unreadable sectors on a hard disk; data that could not be read on an SSD | once, and again if the number grows |
| Worn out | an SSD has written all that its maker promised | once |
| It does not say | the disk, or its USB adapter, gives no SMART data | no |

Disks also fail without warning, so this does not replace [backups](#backups).

**Free space.** It is checked every minute. A notice appears under 10% and 15 GB free, and another, urgent,
under 3% and 2 GB. Both limits must be met. USB sticks and disks opened from Thunar are left out.

**Firmware.** [fwupd](https://fwupd.org) looks once a day for updates of the computer and of what is plugged
into it. Nothing is installed on its own: `drg firmware`, or the button, asks before each one. Plug in the
charger first. Only makers that publish there are covered; Apple does not. With Secure Boot on, updates of the
computer itself need fwupd's EFI program signed with your own key. drg sets `P2pPolicy=nothing` in
`/etc/fwupd/fwupd.conf`, so that fwupd does not share its downloads with the local network; if the option was
already there, it is left alone.

The notice about firmware follows the switch of the daily notice in Settings, System, Updates.

![Settings, Computer health](../art/screenshots/health.jpg)

## Firewall

ufw, on by default. Incoming connections are blocked and outgoing ones are allowed. drg opens:

- NetBird's interface, which has its own access rules.
- Docker's networks, from the containers to this computer.
- From the local network, the replies of printers and of computers with shared folders.
- From the local network, port 53317 (TCP and UDP), if LocalSend is ticked. It closes when you untick it.
- ssh, if its server was already on.

Settings, Privacy and security, Firewall, turns it on and off, allows ssh and Steam Remote Play, and opens other ports for the
local network. `sudo ufw status numbered` shows every rule. Your own rules stay, and if you delete one of
drg's or turn the firewall off, an update does not undo it.

Ports published by a container bypass ufw. Use `-p 127.0.0.1:8080:80` to keep one on this computer. If
firewalld, nftables or iptables already runs as a service, drg does not turn ufw on.

![Settings, Firewall](../art/screenshots/firewall.jpg)

## Webcam and permissions

The webcam is off at every start. Switch it on in the bar, in Settings, Privacy and security, or with `drg camera on`.
While it is off, no application can open it, and one that was using a USB camera loses it. While it is in
use, the bar shows the application in red. If a call says there is no camera, switch it on and choose it
again.

WhatsApp and Telegram ask before using the camera, the microphone or the screen; the same section of Settings revokes
what you allowed. Hyprland asks when a program captures the screen on its own, except for the desktop's own
captures ([`hypr/permissions.lua`](../hypr/permissions.lua)).

This does not stop malware running as your user, which could flip the same switch, and it does not cover
folders such as Downloads.

![Settings, Privacy, and the camera in the bar](../art/screenshots/privacy.jpg)

## MacBook Pro

The installer applies each fix only on the models that need it.

| Models | Problem | Fix |
|---|---|---|
| With the BCM43602 Wi-Fi card (`14e4:43ba`), such as the 15" from 2015 | the card hangs on wake | [`brcmfmac-sleep.service`](../system/brcmfmac-sleep.service) unloads the driver before sleep and loads it afterwards. Do not start it by hand: it cuts the Wi-Fi |
| 2013 to 2017 (MacBookPro11 to 14) | the kernel takes many seconds to bring the processors back | [`wake-cpus.sh`](../system/wake-cpus.sh) turns off all but the first before sleep, and turns them on afterwards |
| 2013 to 2017, with the FaceTime HD webcam | Linux has no driver for it | builds [facetimehd](https://github.com/patjak/facetimehd), with Apple's firmware from the AUR |

With the FaceTime HD webcam, switching it off does not cut an application that already has it open, and the
Mac does not sleep until that application closes it.

## Settings for one computer

Copy [`hypr/hosts/generic.lua`](../hypr/hosts/generic.lua) to `hypr/hosts/<hostname>.lua`, with the name in
lower case, and edit it. Any MacBook without a file of its own uses `macbook.lua`.

## If the screen stays locked

If the login screen fails, a text one replaces it. If the lock screen fails, `hyprlock` does. If both fail,
`Ctrl + Alt + F3` opens a terminal.

## Development

GitHub runs these on every push to `main` and every pull request, and checks the libraries for known
vulnerabilities once a week:

```sh
(cd rust && cargo test --workspace && cargo clippy --workspace --all-targets)
tests/installer.sh
lua5.4 tests/shortcuts.lua
lua5.4 tests/switcher.lua
lua5.4 tests/mail.lua
tests/hyprland.sh           # the real Hyprland reads the settings files; it opens nothing
```

These two are run by hand, from the root of the repo:

```sh
xvfb-run tests/webapp.py    # permissions of WhatsApp and Telegram; needs PyQt6-WebEngine
python3 tests/fixed.py .    # fixed monitors, in a hidden Hyprland; from a running drg session
```

To see what each frame of a scene costs the graphics card, before and after changing it:

```sh
cd rust && WGPU_BACKEND=gl DRG_REPO=$PWD/.. cargo run --release -p scenes --example cost -- space 2880 1800 60
```

A visible change also updates this manual or the README, and its screenshot if it has one. Screenshots use
made-up data.
