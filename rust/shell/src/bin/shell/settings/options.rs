//! Every option there is, declared once: what it is called, where it is and the other words
//! for it. The pages take the name from here and the search looks here, so an option that can
//! be seen can be found.

use drg_core::{
    i18n::{t, tr},
    lights::Glow,
    settings::Animations,
    wallpapers,
};
use shell::apps::plain_text;

use super::{Section, headset, headset::Flag, lights, mouse, send};
use crate::{Message, Setting, Shell};

/// As many as are seen at once.
pub const MOST: usize = 10;

/// With `N_`, the test of the translations knows that it is a text.
macro_rules! options {
    ($($name:ident = $page:ident, N_($text:literal), $words:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Opt { $($name),* }

        impl Opt {
            pub const ALL: &[Self] = &[$(Self::$name),*];

            /// Where it is, what it is called in English and other words for it, in any
            /// language: whoever looks for it may not know what it is called here.
            const fn told(self) -> (Section, &'static str, &'static str) {
                match self { $(Self::$name => (Section::$page, $text, $words)),* }
            }

            #[cfg(test)]
            const fn variant(self) -> &'static str {
                match self { $(Self::$name => stringify!($name)),* }
            }
        }
    };
}

options! {
    Theme = Themes, N_("Theme"), "themes look skin colors colours aspecto colores apariencia dark oscuro";
    Wallpaper = Themes, N_("Wallpaper"), "background picture photo image fondo foto imagen escritorio";
    WallpaperEvery = Themes, N_("Change the wallpaper every"), "automatic background minutes automatico fondo minutos";
    BootTheme = Themes, N_("Theme on boot"), "random fixed startup aleatorio fijo arranque inicio";
    Rotation = Themes, N_("Themes that take turns"), "random rotation aleatorio rotacion turnos";
    BootWallpaper = Themes, N_("Wallpaper on boot"), "random fixed background startup aleatorio fijo fondo arranque inicio";
    MailStyle = Themes, N_("Thunderbird like the theme"), "mail email colors correo colores";
    Opacity = Motion, N_("Opacity of the bar, the panels and the terminal"), "transparency transparent glass kitty transparencia transparente opacidad cristal";
    Blur = Motion, N_("Blur what is behind"), "glass transparency desenfoque borroso cristal";
    Animations = Motion, N_("Animation style"), "animations motion effects smooth fast sharp none animaciones movimiento efectos";
    Speed = Motion, N_("Animation speed"), "animations motion fast slow velocidad animaciones rapido lento";
    Entrance = Motion, N_("Windows appear"), "animations open growing sliding fading ventanas aparecer abrir animaciones";
    Travel = Motion, N_("Workspaces change"), "animations desktops virtual escritorios espacios animaciones";
    BootPicture = Startup, N_("Picture of the boot screen"), "plymouth logo dragon splash imagen arranque inicio";
    Brightness = Screen, N_("Brightness"), "light backlight screen brillo luz pantalla";
    Monitors = Screen, N_("Your monitors"), "arrange position rotate displays pantallas monitores colocar girar mover";
    Resolution = Screen, N_("Resolution"), "pixels 4k 1440p 1080p size pixeles tamano";
    Rate = Screen, N_("Refresh rate"), "hz hertz fps frequency hercios refresco frecuencia";
    Scale = Screen, N_("Size of everything"), "scale scaling zoom dpi bigger smaller text escala grande pequeno letra";
    Mirror = Screen, N_("Same picture as the first one"), "mirror duplicate clone copy projector duplicar espejo copiar proyector";
    Fixed = Screen, N_("Fixed: changing workspace leaves it as it is"), "monitor workspace still fijo escritorio quieto";
    Night = Night, N_("Night light"), "blue filter warm eyes sleep redshift luz azul filtro calida ojos dormir";
    Warmth = Night, N_("How warm"), "night temperature kelvin noche temperatura calidez color";
    Screensaver = Saver, N_("Screensaver"), "idle minutes inactive salvapantallas inactivo minutos";
    LockAfter = Saver, N_("Lock, after the screensaver"), "password idle bloquear bloqueo contrasena inactivo";
    Devices = Devices, N_("What is plugged in"), "devices hardware peripherals dispositivos aparatos conectado";
    HeadsetSwitch = Headset, N_("The sound goes to the headset when it turns on"), "output autoswitch headphones salida sonido auriculares cascos";
    HeadsetBack = Headset, N_("And goes back when it turns off"), "output speakers headphones salida sonido altavoces auriculares cascos";
    ChatMix = Headset, N_("ChatMix"), "chat game balance wheel dial steelseries rueda mezcla juego auriculares cascos";
    ChatMixInvert = Headset, N_("Turn the wheel the other way"), "chatmix dial invert invertir rueda auriculares cascos";
    ChatApps = Headset, N_("Programs that count as chat, with commas"), "chatmix discord teamspeak mumble aplicaciones programas";
    Voice = Headset, N_("Hear your own voice"), "sidetone microphone retorno voz microfono auriculares cascos";
    Idle = Headset, N_("Turn off when nobody uses it"), "headset idle auto power battery inactivo apagar apagado auriculares cascos bateria";
    HeadsetPreset = Headset, N_("Equalizer of the headset"), "steelseries arctis preset bass treble ecualizador graves agudos auriculares cascos";
    Lights = Lights, N_("What the lights shine with"), "rgb led argb openrgb aura colors luces colores iluminacion tema";
    LightColor = Lights, N_("Color of the lights"), "rgb led argb luces colores";
    LightBrightness = Lights, N_("Brightness of the lights"), "rgb led argb luces brillo intensidad";
    LightsLocked = Lights, N_("Lights off while the screen is locked"), "rgb led lock luces apagar apagadas bloqueo bloqueada";
    LightsAsleep = Lights, N_("Lights off when the computer sleeps or shuts down"), "rgb led suspend luces apagar apagadas suspender dormir";
    LightParts = Lights, N_("Each part"), "rgb led argb fans motherboard graphics card header count luces ventiladores placa grafica tira";
    Dpi = Mouse, N_("Sensitivity (DPI)"), "cpi logitech superlight sensibilidad raton";
    SavedDpi = Mouse, N_("Saved values"), "dpi presets guardados raton sensibilidad";
    PollingRate = Mouse, N_("Polling rate (Hz)"), "hertz report mouse hercios sondeo raton tasa";
    GameMouse = Mouse, N_("Other values in game mode"), "dpi polling games profile juego juegos perfil raton";
    GameDpi = Mouse, N_("DPI in games"), "sensitivity sensibilidad juego juegos raton";
    GameRate = Mouse, N_("Polling rate in games (Hz)"), "hertz sondeo juego juegos raton";
    PointerSpeed = Mouse, N_("Pointer speed"), "cursor fast slow sensitivity velocidad puntero raton rapido lento";
    Acceleration = Mouse, N_("Acceleration"), "pointer precision flat adaptive aceleracion puntero raton";
    LeftHanded = Mouse, N_("Left-handed"), "swap buttons zurdo zurda botones raton izquierda";
    MouseProfile = Mouse, N_("DPI and polling rate come from"), "profile onboard memory ghub perfil memoria raton";
    Scroll = Mouse, N_("Invert the mouse scroll"), "wheel natural direction raton rueda desplazamiento natural invertir";
    KeysLight = Keyboard, N_("Light of the keys"), "backlight brightness teclado retroiluminacion brillo";
    SwapKeys = Keyboard, N_("Swap the º and < keys"), "mac apple teclado macbook teclas";
    Layout = Keyboard, N_("Keyboard layout"), "spanish english distribucion teclado";
    Gestures = Touchpad, N_("Swipes of the touchpad"), "gestures trackpad fingers gestos dedos deslizar";
    Printers = Printers, N_("Your printers"), "print scanner cups paper ink impresora imprimir escaner papel tinta";
    Install = Apps, N_("Install new applications"), "programs software packages uninstall remove programas paquetes desinstalar quitar";
    WebApps = Apps, N_("Web pages as applications"), "webapp pwa firefox site paginas";
    Shortcuts = Shortcuts, N_("Keys of each action"), "shortcuts keybindings hotkeys combination super atajos teclas combinacion teclado";
    Language = Region, N_("Language"), "english spanish espanol ingles castellano idioma lengua";
    Zone = Region, N_("Time zone"), "clock hour time date reloj hora fecha";
    City = Region, N_("City of the weather"), "forecast temperature location clima pronostico tiempo ubicacion";
    Webcam = Privacy, N_("Webcam"), "camera video camara";
    AskAgain = Privacy, N_("WhatsApp and Telegram"), "permissions microphone camera permisos microfono camara";
    Firewall = Firewall, N_("Firewall"), "ufw network security cortafuegos red seguridad";
    Ssh = Firewall, N_("SSH"), "remote terminal server remoto servidor";
    Steam = Firewall, N_("Steam at home"), "remote play games streaming juegos";
    Ports = Firewall, N_("Other ports"), "open allow tcp udp abrir puertos";
    Certificate = Certificate, N_("Your certificate"), "fnmt p12 pfx autofirma digital signature dni firma certificado";
    Update = Updates, N_("Update everything"), "upgrade packages system pacman actualizar sistema paquetes";
    Undo = Updates, N_("Go back to how it was"), "undo restore snapshot rollback deshacer restaurar volver";
    Security = Updates, N_("Install critical security updates on its own"), "automatic seguridad automatico";
    Notices = Updates, N_("Tell me once a day about the rest"), "update notifications daily avisos notificaciones diario";
    Disks = Health, N_("Disks"), "ssd nvme hard drive smart health temperature discos duro salud temperatura";
    Space = Health, N_("Free space"), "storage disk full gb espacio libre lleno almacenamiento";
    Firmware = Health, N_("Firmware"), "bios uefi fwupd";
    Copies = Backup, N_("Copies of your files"), "backup pika restore borg copia seguridad respaldo";
    Game = Game, N_("Game mode"), "gaming performance steam fps juego juegos rendimiento";
}

impl Opt {
    pub const fn section(self) -> Section {
        self.told().0
    }

    pub fn name(self) -> &'static str {
        t(self.told().1)
    }

    /// Of the thing in the page, to scroll down to it.
    pub const fn id(self) -> &'static str {
        self.told().1
    }

    /// Not every computer has them all.
    fn is_here(self, i: &Shell) -> bool {
        let (a, now) = (&i.e.settings, &i.set.now);
        let many = now.monitors.len() > 1;
        match self {
            Self::KeysLight => now.keys_light.is_some(),
            Self::SwapKeys => now.mac || a.swap_mac_keys,
            Self::Brightness => now.light.is_some(),
            Self::Mirror | Self::Fixed => many,
            Self::Warmth => a.night_light || a.night_by_sun,
            Self::Speed | Self::Entrance | Self::Travel => a.animations != Animations::Off,
            Self::Rotation => a.boot_theme == drg_core::settings::OnBoot::Random,
            Self::Webcam => i.camera.is_some(),
            Self::Dpi | Self::SavedDpi | Self::PollingRate | Self::GameMouse | Self::MouseProfile => i.set.mouse.answers(),
            Self::ChatMix | Self::ChatMixInvert | Self::ChatApps => headset::known(i).is_some_and(|h| h.dial.is_some() || !h.on),
            Self::LightColor => matches!(a.lights, Glow::One(_)),
            Self::LightBrightness => a.lights != Glow::Off,
            Self::LightParts => !lights::parts(i).is_empty(),
            Self::Voice => headset::known(i).is_some_and(|h| h.sidetone),
            Self::Idle => headset::known(i).is_some_and(|h| h.off_after),
            Self::HeadsetPreset => headset::known(i).is_some_and(|h| !h.presets.is_empty()),
            Self::GameDpi | Self::GameRate => mouse::now(i, self).is_some(),
            _ => self.section().is_here(i),
        }
    }

    /// Those that are only on or off, and what changes them.
    pub fn switch(self, i: &Shell) -> Option<(bool, Message)> {
        let a = &i.e.settings;
        let flag = |key, on: bool| Some((on, Message::Save(Setting::Flag(key, !on))));
        match self {
            Self::MailStyle => flag("mail_style", a.mail_style),
            Self::Blur => flag("blur", a.blur),
            Self::LightsLocked => flag("lights_off_locked", a.lights_off_locked),
            Self::LightsAsleep => flag("lights_off_asleep", a.lights_off_asleep),
            Self::Scroll => flag("invert_mouse_scroll", a.invert_mouse_scroll),
            Self::Acceleration => flag("mouse_acceleration", a.mouse_acceleration),
            Self::LeftHanded => flag("left_handed", a.left_handed),
            Self::GameMouse => mouse::in_games(i),
            Self::HeadsetSwitch => headset::flag(i, Flag::Switch),
            Self::HeadsetBack => headset::flag(i, Flag::Back),
            Self::ChatMix => headset::flag(i, Flag::Mix),
            Self::ChatMixInvert => headset::flag(i, Flag::Invert),
            Self::SwapKeys => flag("swap_mac_keys", a.swap_mac_keys),
            Self::Security => flag("security_updates", a.security_updates),
            Self::Notices => flag("update_notices", a.update_notices),
            Self::Game => Some((i.game, Message::Game)),
            Self::Webcam => i.camera.as_ref().map(|c| (c.on, Message::SwitchCamera(!c.on))),
            _ => None,
        }
    }

    /// How it is now, in short.
    pub fn now(self, i: &Shell) -> Option<String> {
        let (a, now) = (&i.e.settings, &i.set.now);
        let minutes = |m: u16| if m == 0 { t("Off").to_owned() } else { format!("{m} min") };
        Some(match self {
            Self::Theme => tr(&i.e.theme.title),
            Self::Wallpaper => wallpapers::current(&i.e.theme, a)?.file,
            Self::WallpaperEvery => minutes(a.wallpaper_every),
            Self::Opacity => format!("{}%", 100 - a.transparency),
            Self::Speed => format!("{}%", a.animation_speed),
            Self::Brightness => format!("{:.0}%", now.light? * 100.0),
            Self::KeysLight => format!("{:.0}%", now.keys_light? * 100.0),
            Self::PointerSpeed => format!("{}%", a.mouse_speed),
            Self::Dpi | Self::PollingRate | Self::GameDpi | Self::GameRate => return mouse::now(i, self),
            Self::Warmth => format!("{} K", a.night_warmth),
            Self::Screensaver => minutes(a.screensaver),
            Self::Layout => a.keyboard.clone(),
            Self::Language => a.language.clone(),
            Self::Zone => now.zone.as_ref()?.replace('_', " "),
            Self::City => a.place.as_ref()?.name.clone(),
            Self::Update => Some(i.updates.pending.len()).filter(|n| *n > 0)?.to_string(),
            _ => return None,
        })
    }
}

/// How well what was typed fits. Every word has to be somewhere.
fn score(typed: &[String], name: &str, rest: &str) -> Option<u32> {
    let starts = |text: &str, w: &str| text.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w));
    typed.iter().try_fold(0, |sum, w| {
        Some(sum + if starts(name, w) { 5 } else if w.chars().count() > 2 && name.contains(w.as_str()) { 3 } else if starts(rest, w) { 1 } else { return None })
    })
}

fn look(q: &str, is_here: impl Fn(Opt) -> bool) -> Vec<(u32, Opt)> {
    let typed: Vec<String> = plain_text(q).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect();
    if typed.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u32, Opt)> = Opt::ALL
        .iter()
        .filter(|o| is_here(**o))
        .filter_map(|o| {
            let (page, english, words) = o.told();
            // Also by its English name: there are guides in that language.
            let rest = [english, words, page.name(), page.group().name()].join(" ");
            let name = plain_text(o.name());
            let is_it = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).eq(&typed);
            // Its whole name goes before those that also have it inside.
            Some((score(&typed, &name, &plain_text(&rest))? + if is_it { 100 } else { 0 }, *o))
        })
        .collect();
    // Of those that fit the same, in the order of the list.
    hits.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    hits
}

pub fn find(i: &Shell, q: &str) -> Vec<Opt> {
    look(q, |o| o.is_here(i)).into_iter().take(MOST).map(|(_, o)| o).collect()
}

/// For the launcher, where there are more things: only what is called like that, or a word
/// that is whole.
pub fn find_few(i: &Shell, q: &str) -> Vec<Opt> {
    if q.trim().chars().count() < 3 {
        return Vec::new();
    }
    let whole = |o: Opt| plain_text(q).split_whitespace().all(|w| plain_text(o.told().2).split(' ').any(|p| p == w));
    look(q, |o| o.is_here(i)).into_iter().filter(|(n, o)| *n >= 5 || whole(*o)).take(2).map(|(_, o)| o).collect()
}

/// What needs to be known for some of them to be found.
pub fn jump(o: Opt) -> Message {
    send(super::Event::Jump(o))
}

#[cfg(test)]
mod tests {
    use std::{collections::HashSet, fs, path::Path};

    use super::{Opt, Section, look};

    fn first(q: &str) -> Option<Opt> {
        look(q, |_| true).first().map(|(_, o)| *o)
    }

    #[test]
    fn found_by_other_words() {
        for (q, o) in [("raton", Opt::Dpi), ("zurdo", Opt::LeftHanded), ("puntero", Opt::PointerSpeed), ("game mode", Opt::Game), ("Ratón rueda", Opt::Scroll), ("cortafuegos", Opt::Firewall), ("refresco", Opt::Rate), ("hz", Opt::PollingRate), ("fondo", Opt::Wallpaper), ("salvapantallas", Opt::Screensaver), ("bright", Opt::Brightness), ("FNMT", Opt::Certificate), ("imprimir", Opt::Printers), ("night light", Opt::Night), ("idioma", Opt::Language)] {
            assert_eq!(first(q), Some(o), "{q}");
        }
        assert_eq!((first(""), first("  "), first("xyzzy"), first("night xyzzy")), (None, None, None, None));
    }

    #[test]
    fn each_one_is_found_and_seen() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin/shell");
        let mut pages = fs::read_to_string(here.join("settings.rs")).unwrap();
        for f in fs::read_dir(here.join("settings")).unwrap().flatten().filter(|f| f.file_name() != "options.rs") {
            pages += &fs::read_to_string(f.path()).unwrap();
        }
        let mut names = HashSet::new();
        for o in Opt::ALL {
            let (_, name, words) = o.told();
            assert!(names.insert(name), "{name}: twice");
            assert_eq!(first(name), Some(*o), "{name}");
            for w in words.split(' ') {
                assert!(look(w, |_| true).iter().any(|(_, x)| x == o), "{name}: {w}");
                assert!(w.is_ascii() && w == w.to_lowercase(), "{name}: {w}, in small letters and without accents");
            }
            let used = format!("Opt::{}", o.variant());
            assert!(pages.match_indices(&used).any(|(at, _)| !pages[at + used.len()..].starts_with(|c: char| c.is_alphanumeric())), "{name}: in no page");
        }
        for s in Section::ALL {
            assert!(Opt::ALL.iter().any(|o| o.section() == s), "{s:?}: with nothing to look for");
        }
    }
}
