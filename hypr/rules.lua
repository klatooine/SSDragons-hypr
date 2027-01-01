-- Applications do not maximize themselves when they open.
hl.window_rule({ name = "no-maximize", match = { class = ".*" }, suppress_event = "maximize" })

-- Drags of old X11 applications (official Hyprland rule).
hl.window_rule({
  name = "xwayland-drags",
  match = { class = "^$", title = "^$", xwayland = true, float = true, fullscreen = false, pin = false },
  no_focus = true,
})

-- No sleeping with something full screen.
hl.window_rule({ name = "stay-awake", match = { class = ".*" }, idle_inhibit = "fullscreen" })

local floating = {
  "^(org\\.pulseaudio\\.pavucontrol|pavucontrol)$",
  "^(nm-connection-editor)$",
  "^(\\.?blueman-manager.*)$",
  "^(system-config-printer.*)$",
  "^(xdg-desktop-portal-gtk)$",
  "^(hyprland-share-picker)$",
  "^(org\\.gnome\\.Calculator|swappy)$",
  "^(org\\.gnome\\.FileRoller)$",
  "^(drg-music|drg-music-web)$",
}
for i, class in ipairs(floating) do
  hl.window_rule({ name = "floating-" .. i, match = { class = class }, float = true, center = true })
end

-- What File Roller asks while it extracts ("Replace file?") has no title, and called from Thunar
-- no parent window either: pinned, nothing covers it and it follows to any workspace.
hl.window_rule({
  name = "archive-questions",
  match = { class = "^(org\\.gnome\\.FileRoller)$", title = "^$" },
  float = true,
  center = true,
  pin = true,
})

hl.window_rule({
  name = "picture-in-picture",
  match = { title = "^(Picture-in-Picture|Picture in picture|Imagen en imagen)$" },
  float = true,
  pin = true,
  size = "480 270",
  move = "monitor_w-window_w-24 monitor_h-window_h-24",
})

-- The music player has its own border and its own corners, and the blur would fill them.
hl.window_rule({ name = "music", match = { class = "^(drg-music)$" }, border_size = 0, rounding = 0, no_shadow = true, no_blur = true })

-- Drop-down terminal: it lives in its own hidden workspace and opens the first time.
hl.workspace_rule({
  workspace = "special:terminal",
  gaps_out = { top = 60, right = 160, bottom = 200, left = 160 },
})
hl.on("workspace.created", function(w)
  if w.name == "special:terminal" and w.is_empty then hl.exec_cmd("kitty --class dropdown-terminal") end
end)

-- The wallpaper does not animate on reload.
hl.layer_rule({ name = "still-wallpaper", match = { namespace = "^drg-wallpaper$" }, no_anim = true })

-- What shows behind the bar and the panels is blurred.
hl.layer_rule({ name = "panels", match = { namespace = "^drg-(bar|panel|toast)$" }, blur = true, ignore_alpha = 0.3 })

-- With game mode on, games skip the wait for the screen: less delay, some tearing.
if require("theme").game then
  hl.window_rule({ name = "games", match = { class = "^(steam_app_.*|gamescope|.*\\.exe)$" }, immediate = true })
end
