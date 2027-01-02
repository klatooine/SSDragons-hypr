use std::{fs, path::Path};

use drg_core::{
    boot, generate, i18n,
    paths::Paths,
    settings::{self, OnBoot, Place, Prefs, Screen},
    theme::{self, Theme},
    wallpapers,
};

const JPG: &[u8] = b"\xff\xd8\xff\xe0aaaaaaaaaaaaaaaa";

fn repo() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn paths(root: &Path) -> Paths {
    Paths { repo: repo(), private: root.join("private"), wallpapers: root.join("wallpapers"), settings: root.join("config/settings.toml"), state: root.join("state"), data: root.join("data"), config: root.join("config") }
}

#[test]
fn the_bundled_themes_load() {
    let d = tempfile::tempdir().unwrap();
    let (themes, failures) = theme::all(&paths(d.path())).unwrap();
    assert!(failures.is_empty(), "{failures:?}");
    let ids: Vec<_> = themes.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["space", "neon", "matrix", "ember", "arctic", "de_dust", "supersonic", "blade-rainner", "dragon-ball", "picture"]);
    for t in &themes {
        assert!(!wallpapers::of(t).is_empty(), "{} has no wallpapers", t.id);
        assert!(repo().join("art").join(&t.logo).is_file(), "{}: {} is missing", t.id, t.logo);
    }
}

#[test]
fn each_theme_changes_the_shape() {
    let d = tempfile::tempdir().unwrap();
    let (themes, _) = theme::all(&paths(d.path())).unwrap();
    let lua: Vec<_> = themes.iter().map(|t| generate::hyprland(t, &Prefs::default(), false)).collect();
    assert!(lua[0].contains("corner = 16") && lua[0].contains("curve = 2.4"));
    assert!(lua[1].contains("corner = 16") && lua[1].contains("curve = 1.0"));
    assert!(lua[1].contains(r#"active_border = { colors = { "rgba(22dcf5ff)", "rgba(ff4fc8ff)" }"#));
    assert!(lua[2].contains("corner = 0") && lua[2].contains("shadow = false"));
}

#[test]
fn game_mode_drops_the_effects() {
    let d = tempfile::tempdir().unwrap();
    let (themes, _) = theme::all(&paths(d.path())).unwrap();
    for t in &themes {
        let lua = generate::hyprland(t, &Prefs::default(), true);
        for line in ["game = true", "shadow = false", "blur = false"] {
            assert!(lua.contains(line), "{}: {line}", t.id);
        }
    }
}

#[test]
fn several_wallpapers_per_theme() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let photo = d.path().join("My Phóto Ñoña (1).png");
    fs::write(&photo, JPG).unwrap();
    let own = r.wallpapers.join("neon");
    let find = || theme::all(&r).unwrap().0.into_iter().find(|t| t.id == "neon").unwrap();
    // With a folder that is missing or empty, those of the repo.
    assert_eq!(wallpapers::of(&find()).len(), 2);
    fs::create_dir_all(&own).unwrap();
    assert_eq!(wallpapers::of(&find()).len(), 2);
    fs::remove_dir(&own).unwrap();
    assert_eq!(wallpapers::hand_out(&find()).unwrap(), 2);
    let one = wallpapers::add(&photo, &own).unwrap();
    let two = wallpapers::add(&photo, &own).unwrap();
    // The name is cleaned, the extension comes from the content and nothing is overwritten.
    assert_eq!((one.file.as_str(), two.file.as_str()), ("my-photo-nona-1.jpg", "my-photo-nona-1-2.jpg"));

    let neon = &find();
    assert_eq!(wallpapers::of(neon).len(), 4);
    let mut a = settings::update(&r, &["wallpapers", "neon"], "tokyo-2.jpg").unwrap();
    assert_eq!(wallpapers::current(neon, &a).unwrap().file, "tokyo-2.jpg");
    assert_eq!(wallpapers::next(neon, &a).unwrap().file, "my-photo-nona-1-2.jpg");
    a.wallpapers.insert("neon".into(), "deleted.jpg".into());
    assert_eq!(wallpapers::current(neon, &a).unwrap().file, "my-photo-nona-1-2.jpg");

    fs::write(d.path().join("trick.jpg"), "#!/bin/sh\necho hello").unwrap();
    assert!(wallpapers::add(&d.path().join("trick.jpg"), &own).is_err());

    // What someone deletes does not come back.
    fs::remove_file(own.join("tokyo-1.jpg")).unwrap();
    assert_eq!(wallpapers::hand_out(neon).unwrap(), 0);
    assert_eq!(wallpapers::of(neon).len(), 3);
}

#[test]
fn wallpapers_take_turns() {
    use std::time::{Duration, Instant};
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let (themes, _) = theme::all(&r).unwrap();
    let (neon, matrix) = (&themes[1], &themes[2]);
    let (start, mut turn) = (Instant::now(), wallpapers::Turn::default());
    let at = |minutes: u64| start + Duration::from_secs(minutes * 60);
    // Every half an hour, if nobody says otherwise.
    assert_eq!(Prefs::load(&r).unwrap().wallpaper_every, 30);
    let mut a = settings::update(&r, &["wallpaper_every"], 0).unwrap();
    assert!(!turn.is_over(neon, &a, at(0)) && !turn.is_over(neon, &a, at(600)));
    a = settings::update(&r, &["wallpaper_every"], 15).unwrap();
    assert!(!turn.is_over(neon, &a, at(600)) && !turn.is_over(neon, &a, at(614)));
    assert!(turn.is_over(neon, &a, at(615)));
    // Once, even if nothing came of it.
    assert!(!turn.is_over(neon, &a, at(616)));
    // One chosen by hand, or another theme, gets its whole time.
    a = settings::update(&r, &["wallpapers", "neon"], "tokyo-2.jpg").unwrap();
    assert!(!turn.is_over(neon, &a, at(629)) && !turn.is_over(neon, &a, at(643)));
    assert!(!turn.is_over(matrix, &a, at(644)) && turn.is_over(matrix, &a, at(659)));
    assert!(settings::update(&r, &["wallpaper_every"], 7).is_err());
}

#[test]
fn new_wallpapers_reach_an_old_folder() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let find = |id: &str| theme::all(&r).unwrap().0.into_iter().find(|t| t.id == id).unwrap();
    // As an earlier version left them: its own picture there, or already deleted, and no record.
    let (matrix, neon) = (r.wallpapers.join("matrix"), r.wallpapers.join("neon"));
    fs::create_dir_all(&matrix).unwrap();
    fs::create_dir_all(&neon).unwrap();
    fs::write(matrix.join("matrix-1.jpg"), JPG).unwrap();
    assert_eq!(wallpapers::hand_out(&find("matrix")).unwrap(), 4);
    assert_eq!(wallpapers::of(&find("matrix")).len(), 5);
    assert_eq!(wallpapers::hand_out(&find("neon")).unwrap(), 0);
    // Only once.
    fs::remove_file(matrix.join("2-white-rabbit.webp")).unwrap();
    assert_eq!(wallpapers::hand_out(&find("matrix")).unwrap(), 0);
    assert_eq!(wallpapers::of(&find("matrix")).len(), 4);
}

#[test]
fn retired_wallpapers_go_only_if_they_are_ours() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let find = || theme::all(&r).unwrap().0.into_iter().find(|t| t.id == "blade-rainner").unwrap();
    assert_eq!(wallpapers::hand_out(&find()).unwrap(), 6);
    let own = r.wallpapers.join("blade-rainner");
    // Another picture with the name of a retired one.
    fs::write(own.join("6-wet-alley.webp"), JPG).unwrap();
    assert_eq!(wallpapers::hand_out(&find()).unwrap(), 0);
    assert_eq!(fs::read(own.join("6-wet-alley.webp")).unwrap(), JPG);
    // The real ones are only in the history of the repo: `DRG_RETIRED` is a folder with them.
    let Some(old) = std::env::var_os("DRG_RETIRED").map(std::path::PathBuf::from) else { return };
    let a = settings::update(&r, &["wallpapers", "blade-rainner"], "6-wet-alley.webp").unwrap();
    for file in ["4-weary-runner.webp", "6-wet-alley.webp"] {
        fs::copy(old.join(file), own.join(file)).unwrap();
    }
    assert_eq!(wallpapers::of(&find()).len(), 8);
    assert_eq!(wallpapers::hand_out(&find()).unwrap(), 0);
    assert_eq!(wallpapers::of(&find()).len(), 6);
    assert_eq!(wallpapers::current(&find(), &a).unwrap().file, "1-midnight-market.webp");
}

#[test]
fn settings_keep_comments() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    assert_eq!(Prefs::load(&r).unwrap(), Prefs::default());
    fs::create_dir_all(r.settings.parent().unwrap()).unwrap();
    fs::write(&r.settings, "# mine\ntheme = \"neon\" # I like it\n").unwrap();
    let a = settings::update(&r, &["transparency"], 20).unwrap();
    assert_eq!((a.theme.as_str(), a.transparency), ("neon", 20));
    assert!(fs::read_to_string(&r.settings).unwrap().contains("# I like it"));
    // A value out of range is never saved.
    assert!(settings::update(&r, &["transparency"], 90).is_err());
    assert!(settings::update(&r, &["screensaver"], 7).is_err());
    assert!(settings::update(&r, &["lock_after"], 3).is_err());
    assert!(settings::update(&r, &["language"], "../../etc/passwd").is_err());
    assert_eq!(Prefs::load(&r).unwrap(), a);
    settings::set_place(&r, Some(&Place { name: "Málaga".into(), latitude: 36.72, longitude: -4.42 })).unwrap();
    let screen = Screen { mode: "2880x1800@59.99".into(), scale: 1.5, position: None, transform: 0 };
    let a = settings::set_screen(&r, "eDP-1", Some(&screen)).unwrap();
    assert_eq!((a.place.unwrap().name.as_str(), a.screens.get("eDP-1")), ("Málaga", Some(&screen)));
    assert!(settings::set_screen(&r, "eDP-1", Some(&Screen { mode: "big\", evil = \"".into(), scale: 1.0, position: None, transform: 0 })).is_err());
    let a = settings::set_screen(&r, "eDP-1", None).unwrap();
    assert!(a.screens.is_empty() && settings::set_place(&r, None).unwrap().place.is_none());
}

#[test]
fn a_broken_theme_does_not_spoil_the_rest() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    fs::create_dir_all(r.private.join("broken")).unwrap();
    let good = fs::read_to_string(repo().join("themes/matrix/theme.toml")).unwrap();
    fs::write(r.private.join("broken/theme.toml"), good.replace("accent = \"#00ff41\"", "accent = \"green\"")).unwrap();
    let (themes, failures) = theme::all(&r).unwrap();
    assert_eq!((themes.len(), failures.len()), (10, 1));
    assert!(failures[0].to_string().contains("broken"));
    assert!(Theme::parse(&good.replace("size = 0", "size = 99")).is_err());
}

#[test]
fn nothing_escapes_when_generating() {
    let good = fs::read_to_string(repo().join("themes/matrix/theme.toml")).unwrap();
    let bad = good.replace("ui = \"JetBrains Mono\"", r#"ui = 'x" .. os.execute("ls") .. "'"#);
    let lua = generate::hyprland(&Theme::parse(&bad).unwrap(), &Prefs::default(), false);
    assert!(lua.contains(r#"font = "x\" .. os.execute(\"ls\") .. \"""#), "{lua}");
    assert!(Theme::parse(&good.replace("mono = \"JetBrains Mono\"", "mono = \"a\\nshell sh\"")).is_err());
}

#[test]
fn fixed_or_random_on_boot() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let draw = |n: u64| {
        boot::draw(&r, || Ok(n)).unwrap();
        Prefs::load(&r).unwrap()
    };
    let belongs = |a: &Prefs| repo().join("themes").join(&a.theme).join("wallpapers").join(&a.wallpapers[&a.theme]).is_file();
    // Random theme: never the same one twice in a row, always with a wallpaper of its own.
    let mut before = Prefs::default().theme;
    for n in 0..20 {
        let a = draw(n * 7 + 3);
        assert_ne!(a.theme, before);
        assert!(["space", "neon", "matrix"].contains(&a.theme.as_str()), "{} was not asked for", a.theme);
        assert!(belongs(&a), "{:?} mixes themes", a.wallpapers);
        before = a.theme;
    }
    // Each theme takes part or not, as one likes.
    for (id, on) in [("space", false), ("matrix", false), ("arctic", true)] {
        settings::update(&r, &["rotation", id], on).unwrap();
    }
    let seen: std::collections::BTreeSet<_> = (0..12).map(|n| draw(n * 5 + 1).theme).collect();
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), ["arctic", "neon"]);
    // Fixed theme, random wallpaper.
    settings::update(&r, &["boot_theme"], "fixed").unwrap();
    settings::update(&r, &["theme"], "neon").unwrap();
    let (a, b) = (draw(0), draw(0));
    assert_eq!((a.theme.as_str(), b.theme.as_str()), ("neon", "neon"));
    assert_ne!(a.wallpapers["neon"], b.wallpapers["neon"]);
    // Both fixed: nothing changes.
    let before = settings::update(&r, &["boot_wallpaper"], "fixed").unwrap();
    assert_eq!(draw(5), before);
    // Random theme, fixed wallpaper: each theme keeps the one that was chosen for it.
    settings::update(&r, &["boot_theme"], "random").unwrap();
    let a = draw(1);
    assert_ne!(a.theme, "neon");
    assert_eq!((a.boot_wallpaper, &a.wallpapers), (OnBoot::Fixed, &before.wallpapers));
}

#[test]
fn screensaver_and_lock() {
    let idle = |screensaver, lock_after| generate::hypridle(&Prefs { screensaver, lock_after, ..Prefs::default() });
    let later = idle(5, 10);
    assert!(later.contains("timeout = 300\n    on-timeout = drg-scene"));
    assert!(later.contains("timeout = 900\n    on-timeout = drg lock --screensaver"));
    // Both at once: the lock screen plays the scene, so there is no separate screensaver.
    let together = idle(15, 0);
    assert!(!together.contains("on-timeout = drg-scene"));
    assert!(together.contains("timeout = 900\n    on-timeout = drg lock --screensaver"));
}

/// Every text the desktop shows, found in the code itself.
fn texts_in_code() -> Vec<String> {
    let mut found = Vec::new();
    let mut dirs = vec![repo().join("rust/shell/src"), repo().join("rust/lock/src"), repo().join("rust/core/src"), repo().join("rust/docker/src")];
    while let Some(dir) = dirs.pop() {
        for e in fs::read_dir(dir).unwrap().flatten() {
            if e.path().is_dir() {
                dirs.push(e.path());
                continue;
            }
            let code = fs::read_to_string(e.path()).unwrap();
            for call in ["t(\"", "tf(\"", "N_(\""] {
                for (i, _) in code.match_indices(call) {
                    if code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') {
                        continue;
                    }
                    let rest = &code[i + call.len()..];
                    found.push(rest[..rest.replace("\\\"", "''").find('"').unwrap()].replace("\\\"", "\""));
                }
            }
        }
    }
    found
}

#[test]
fn every_text_is_translated() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let languages = i18n::all(&r);
    assert!(languages.contains(&"es".to_owned()));
    let mut texts = texts_in_code();
    assert!(texts.len() > 40, "only {} texts found", texts.len());
    // Shortcuts are described in the Hyprland configuration as "Group|What|Keys|name".
    for line in fs::read_to_string(repo().join("hypr/shortcuts.lua")).unwrap().lines().filter(|l| !l.trim_start().starts_with("--")) {
        for piece in line.split('"').filter(|p| matches!(p.matches('|').count(), 2 | 3)) {
            // With a name, its keys are put together by drg_core::shortcuts.
            let texts_in_it = if piece.matches('|').count() == 2 { 3 } else { 2 };
            texts.extend(piece.split('|').take(texts_in_it).map(str::to_owned));
        }
    }
    // The installer: t "text", and its lists, "name|on|text", with "|section".
    let installer = ["install.sh", "system/ui.sh"].map(|f| fs::read_to_string(repo().join(f)).unwrap()).join("\n");
    for line in installer.lines().filter(|l| !l.trim_start().starts_with('#')) {
        for call in ["$(t \"", "$(tf \""] {
            texts.extend(line.split(call).skip(1).filter_map(|rest| rest.split('"').next()).filter(|text| !text.starts_with('$')).map(str::to_owned));
        }
        if let [_, "on" | "off", text] = line.trim().trim_matches('"').split('|').collect::<Vec<_>>()[..] {
            texts.push(text.to_owned());
        }
        if let Some(section) = line.trim().strip_prefix("\"|").and_then(|l| l.strip_suffix('"')) {
            texts.push(section.to_owned());
        }
    }
    let (themes, _) = theme::all(&r).unwrap();
    texts.extend(themes.into_iter().map(|t| t.title));
    for language in languages.iter().filter(|l| *l != "en") {
        let file = fs::read_to_string(repo().join("i18n").join(format!("{language}.toml"))).unwrap();
        let table: toml_edit::DocumentMut = file.parse().unwrap();
        for text in &texts {
            let there = table.get(text).and_then(|v| v.as_str());
            assert!(there.is_some(), "{language}.toml has no \"{text}\"");
            assert_eq!(text.matches("{}").count(), there.unwrap().matches("{}").count(), "{language}: \"{text}\"");
        }
        for (key, _) in table.iter().filter(|(k, _)| *k != "decimal point") {
            assert!(texts.iter().any(|t| t == key), "{language}.toml: nothing uses \"{key}\"");
        }
    }
}

#[test]
fn a_theme_with_the_colors_of_its_wallpaper() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let written = theme::all(&r).unwrap().0.into_iter().find(|t| t.id == "picture").unwrap();
    settings::update(&r, &["theme"], "picture").unwrap();
    let (_, painted, _) = drg_core::apply::load(&r).unwrap();
    assert_ne!(painted.colors.accent, written.colors.accent);
    assert_eq!(painted.active_border()[0], painted.colors.accent);
}

#[test]
fn monitors_keep_their_place() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let screen = |p: &str| Screen { mode: "2560x1440@60.00".into(), scale: 1.0, position: Some(p.into()), transform: 0 };
    settings::set_screen(&r, "desc:Dell Inc. U2720Q 1", Some(&screen("left"))).unwrap();
    settings::set_screen(&r, "DP-3", Some(&screen("mirror:eDP-1"))).unwrap();
    let lua = generate::hyprland(&theme::all(&r).unwrap().0[0], &Prefs::load(&r).unwrap(), false);
    assert!(lua.contains(r#"output = "desc:Dell Inc. U2720Q 1", mode = "2560x1440@60.00", scale = 1, position = "auto-left", mirror = "", transform = 0"#), "{lua}");
    assert!(lua.contains(r#"mirror = "eDP-1""#), "{lua}");
    for bad in ["somewhere", "12", "1x2x3", "1x\", evil"] {
        assert!(settings::set_screen(&r, "DP-3", Some(&screen(bad))).is_err(), "{bad}");
    }
    settings::set_screen(&r, "DP-5", Some(&screen("1920x-300"))).unwrap();
    assert!(generate::hyprland(&theme::all(&r).unwrap().0[0], &Prefs::load(&r).unwrap(), false).contains(r#"position = "1920x-300""#));
    settings::set_screen(&r, "DP-5", None).unwrap();
    // Turned on its side, and back.
    let turned = |transform| Screen { transform, ..screen("right") };
    settings::set_screen(&r, "DP-4", Some(&turned(1))).unwrap();
    let prefs = Prefs::load(&r).unwrap();
    assert_eq!(prefs.screens["DP-4"], turned(1));
    assert!(generate::hyprland(&theme::all(&r).unwrap().0[0], &prefs, false).contains(r#"position = "auto-right", mirror = "", transform = 1 }"#));
    assert!(settings::set_screen(&r, "DP-4", Some(&turned(8))).is_err());
    settings::set_screen(&r, "DP-4", None).unwrap();
    // After the sections already there, it still belongs to none of them.
    settings::set_fixed(&r, &["desc:LG 1".into(), "DP-2".into()]).unwrap();
    let prefs = Prefs::load(&r).unwrap();
    assert_eq!((prefs.fixed_screens.len(), prefs.screens.len()), (2, 2));
    let lua = generate::hyprland(&theme::all(&r).unwrap().0[0], &prefs, false);
    assert!(lua.contains(r#"fixed_screens = { "desc:LG 1", "DP-2" }"#), "{lua}");
}

#[test]
fn swipes_do_what_was_chosen() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let lua = || generate::hyprland(&theme::all(&r).unwrap().0[0], &Prefs::load(&r).unwrap(), false);
    assert!(lua().contains(r#"gestures = { three_up = "apps", three_down = "workspaces", four_up = "maximize""#));
    settings::update(&r, &["gestures", "three_up"], "close").unwrap();
    assert!(lua().contains(r#"three_up = "close", three_down = "workspaces""#));
    // Neither of these exists, and what was there stays.
    assert!(settings::update(&r, &["gestures", "three_up"], "dance").is_err());
    assert!(settings::update(&r, &["gestures", "six_up"], "close").is_err());
    assert_eq!(Prefs::load(&r).unwrap().gestures()[0], ("three_up", "close"));
    // Hyprland has a job for each one, and the same ones if nothing was chosen.
    let hypr = fs::read_to_string(repo().join("hypr/gestures.lua")).unwrap();
    let usual = fs::read_to_string(repo().join("hypr/theme.lua")).unwrap();
    for job in settings::GESTURE_JOBS.iter().filter(|j| **j != "nothing") {
        assert!(hypr.contains(&format!("  {job} = ")), "{job}");
    }
    for (name, job) in settings::GESTURES {
        assert!(usual.contains(&format!("{name} = \"{job}\"")), "{name}");
    }
}

#[test]
fn the_mouse_scroll_turns_around() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let lua = || generate::hyprland(&theme::all(&r).unwrap().0[0], &Prefs::load(&r).unwrap(), false);
    assert!(lua().contains("invert_mouse_scroll = true"), "it comes inverted");
    settings::update(&r, &["invert_mouse_scroll"], false).unwrap();
    assert!(lua().contains("invert_mouse_scroll = false"));
}

#[test]
fn the_mouse_keeps_what_was_chosen() {
    use drg_core::mouse::Choice;
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let want = Choice { dpi: 800, rate: 2000 };
    settings::set_mouse(&r, "superlight-2", false, Some(want)).unwrap();
    assert_eq!(Prefs::load(&r).unwrap().mice.get("superlight-2"), Some(&want));
    assert!(settings::set_mouse(&r, "superlight-2", false, Some(Choice { rate: 300, ..want })).is_err());
    assert!(settings::set_mouse(&r, "superlight-2", false, Some(Choice { dpi: 1, ..want })).is_err());
    assert!(settings::set_mouse(&r, "superlight-2", false, None).unwrap().mice.is_empty());
}

#[test]
fn another_font_for_the_bar() {
    let good = fs::read_to_string(repo().join("themes/dragon-ball/theme.toml")).unwrap();
    let theme = Theme::parse(&good).unwrap();
    let name = theme.fonts.display.unwrap().name;
    assert!(repo().join(format!("fonts/{name}-Regular.ttf")).is_file());
    assert!(Theme::parse(&good.replace(&format!("\"{name}\""), "\"\"")).is_err());
    assert!(Theme::parse(&good.replace("size = 19", "size = 99")).is_err());
}

#[test]
fn the_bar_can_be_read() {
    let d = tempfile::tempdir().unwrap();
    for t in theme::all(&paths(d.path())).unwrap().0 {
        let c = &t.colors;
        assert!(c.text.contrast(c.bar) >= 4.5, "{}: the text", t.id);
        // When the alert is not seen there, the bar warns with the accent.
        assert!(c.alert.contrast(c.bar).max(c.accent.contrast(c.bar)) >= 3.0, "{}: the warnings", t.id);
        assert!(c.alert.contrast(c.panel) >= 4.5, "{}: the alert", t.id);
    }
}

#[test]
fn the_first_kame_house_gives_way_to_ours() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let find = || theme::all(&r).unwrap().0.into_iter().find(|t| t.id == "dragon-ball").unwrap();
    let own = r.wallpapers.join("dragon-ball");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join(".given"), "kame-house.jpg\n").unwrap();
    // The one drg gave is only in the history of the repo: see `DRG_RETIRED` above.
    let old = std::env::var_os("DRG_RETIRED").map(|f| std::path::PathBuf::from(f).join("kame-house.jpg"));
    if let Some(old) = old.filter(|f| f.is_file()) {
        fs::copy(old, own.join("kame-house.jpg")).unwrap();
    }
    assert_eq!(wallpapers::hand_out(&find()).unwrap(), 1);
    let files: Vec<_> = wallpapers::of(&find()).into_iter().map(|w| w.file).collect();
    assert_eq!(files, ["our-kame-house.jpg"]);
}

#[test]
fn web_pages_as_applications() {
    use drg_core::webapps::{self, Failed};
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    assert!(webapps::all(&r).is_empty());
    // Nobody answers there, so it is left without an icon of its own.
    let app = webapps::add(&r, "  My  Radio ", "http://127.0.0.1:9/a").unwrap();
    assert_eq!((app.id.as_str(), app.name.as_str(), app.class().as_str()), ("my-radio", "My Radio", "drg-app-my-radio"));
    assert_eq!(webapps::all(&r), std::slice::from_ref(&app));
    let entry = r.data.join("applications/drg-app-my-radio.desktop");
    let text = fs::read_to_string(&entry).unwrap();
    assert!(text.contains("\nExec=drg app open my-radio\nIcon=web-browser\n"), "{text}");
    assert!(matches!(webapps::add(&r, "my radio", "a.es"), Err(Failed::Taken)));
    assert!(matches!(webapps::add(&r, "!!", "a.es"), Err(Failed::BadName)));
    assert!(matches!(webapps::add(&r, "Other", "file:///etc"), Err(Failed::BadAddress)));
    // It does not touch what is not its own.
    fs::write(r.data.join("applications/drg-web-whatsapp.desktop"), "[Desktop Entry]\nName=WhatsApp\n").unwrap();
    let session = r.data.join("drg/web-apps/my-radio/profile");
    fs::create_dir_all(&session).unwrap();
    // What a Firefox that broke leaves behind.
    std::os::unix::fs::symlink("127.0.0.1:+999999999", session.join("lock")).unwrap();
    webapps::remove(&r, &app).unwrap();
    assert!(!entry.exists() && !session.exists() && webapps::all(&r).is_empty());
    assert!(r.data.join("applications/drg-web-whatsapp.desktop").exists());
}

#[test]
fn shortcuts_are_kept() {
    let d = tempfile::tempdir().unwrap();
    let r = paths(d.path());
    let lua = || generate::hyprland(&theme::all(&r).unwrap().0[0], &Prefs::load(&r).unwrap(), false);
    assert!(lua().contains("shortcuts = {  }"));
    settings::set_shortcuts(&r, &[("browser".into(), Some("Super + Shift + Enter".into())), ("mail".into(), Some(String::new()))]).unwrap();
    assert!(lua().contains(r#"shortcuts = { ["browser"] = "SUPER + SHIFT + Return", ["mail"] = "" }"#), "{}", lua());
    settings::set_shortcuts(&r, &[("browser".into(), None)]).unwrap();
    assert!(lua().contains(r#"shortcuts = { ["mail"] = "" }"#));
    assert!(settings::set_shortcuts(&r, &[("browser".into(), Some("M".into()))]).is_err());
    // One that an update dropped leaves the rest of the settings alone.
    settings::set_shortcuts(&r, &[("gone".into(), Some("Super + I".into()))]).unwrap();
    assert_eq!(Prefs::load(&r).unwrap().shortcuts.len(), 2);
}
