-- Shortcuts.
--
-- The description feeds the help (Super + H), written as
--   "Group|What it does|Keys as they are read|name"
-- The first two are translated in i18n/. The ones with a name can be changed in Settings,
-- Shortcuts, which writes that name in the settings: once published, it stays as it is.
-- Their keys are written as in rust/core/src/shortcuts.rs. The ones without a name are
-- always there, and the ones without a description are variants of another that has it.

local paths = require("paths")
local mail = require("mail")
local fixed = require("fixed")
local switcher = require("switcher")
local d = hl.dsp

-- The ones that were changed, by their name: "" is none at all.
local chosen = require("theme").shortcuts
local taken = {}
for _, keys in pairs(chosen) do taken[keys] = true end

local used = {}

-- Gives back the keys it ended up with, if any.
local function bind(keys, action, description, options)
  options = options or {}
  local own = chosen[description and description:match("^[^|]+|[^|]+|[^|]+|(.+)$") or 0]
  if own == "" then return end
  -- What was chosen wins over the usual keys of another, also of one that came in an update.
  if not own and taken[keys] then return end
  keys = own or keys
  options.description = description
  used[keys] = true
  hl.bind(keys, action, options)
  return keys
end

local function run(command) return d.exec_cmd(command) end
local function script(name, ...)
  return d.exec_cmd(table.concat({ paths.quote(paths.scripts .. "/" .. name), ... }, " "))
end
-- Opens or closes a panel.
local function panel(name) return d.exec_cmd("drg panel " .. name) end

local arrows = { left = "left", right = "right", up = "up", down = "down" }

-- ── Move around ────────────────────────────────────────────────────────────────
for key, side in pairs(arrows) do
  bind("SUPER + " .. key, d.focus({ direction = side }),
    key == "left" and "Move around|Another window|Super + arrows" or nil)
end
local switch = bind("ALT + Tab", switcher.next, "Move around|Switch windows|Alt + Tab|next-window")

for i = 1, 10 do
  local key = tostring(i % 10)
  local first = i == 1
  bind("SUPER + " .. key, d.focus({ workspace = i }),
    first and "Move around|Go to workspace 1 to 10|Super + 1…0" or nil)
  bind("SUPER + SHIFT + " .. key, d.window.move({ workspace = i }),
    first and "Move windows|To workspace 1 to 10|Super + Shift + 1…0" or nil)
  bind("SUPER + CTRL + " .. key, d.window.move({ workspace = i, follow = false }),
    first and "Move windows|The same, without following it|Super + Ctrl + 1…0" or nil)
end

bind("SUPER + Tab", fixed.go("m+1"), "Move around|Next workspace|Super + Tab|next-workspace")
bind("SUPER + SHIFT + Tab", fixed.go("m-1"), "Move around|Previous workspace|Super + Shift + Tab|previous-workspace")
bind("SUPER + comma", fixed.go("e-1"), "Move around|Previous or next workspace|Super + , or .")
bind("SUPER + period", fixed.go("e+1"))
bind("SUPER + mouse_up", fixed.go("e-1"), "Move around|The same with the mouse|Super + wheel")
bind("SUPER + mouse_down", fixed.go("e+1"))
bind("SUPER + W", panel("workspaces"), "Move around|See all the workspaces|Super + W|workspaces")
bind("SUPER + U", d.workspace.toggle_special("hidden"), "Move around|Hidden workspace|Super + U|hidden")

-- ── Move windows ────────────────────────────────────────────────────────
bind("SUPER + SHIFT + left", fixed.send("r-1"),
  "Move windows|To the workspace beside|Super + Shift + arrows")
bind("SUPER + SHIFT + up", fixed.send("r-1"))
bind("SUPER + SHIFT + right", fixed.send("r+1"))
bind("SUPER + SHIFT + down", fixed.send("r+1"))
for key, side in pairs(arrows) do
  bind("SUPER + CTRL + " .. key, d.window.move({ direction = side }),
    key == "left" and "Move windows|Move on the screen|Super + Ctrl + arrows" or nil)
  bind("SUPER + ALT + " .. key, d.window.swap({ direction = side }),
    key == "left" and "Move windows|Swap two windows|Super + Alt + arrows" or nil)
end
bind("SUPER + SHIFT + U", d.window.move({ workspace = "special:hidden" }),
  "Move windows|To the hidden workspace|Super + Shift + U|to-hidden")
bind("SUPER + mouse:272", d.window.drag(),
  "Move windows|Move with the mouse|Super + left button", { mouse = true })
bind("SUPER + mouse:273", d.window.resize(),
  "Move windows|Resize|Super + right button", { mouse = true })

-- ── This window ─────────────────────────────────────────────────────────
bind("SUPER + Q", mail.close, "This window|Close|Super + Q|close")
bind("SUPER + SHIFT + Q", d.window.kill(), "This window|Force it to close|Super + Shift + Q|kill")
bind("SUPER + T", d.window.float({ action = "toggle" }), "This window|Float|Super + T|float")
bind("SUPER + J", d.layout("togglesplit"), "This window|Turn the split|Super + J|split")
bind("SUPER + CTRL + F", d.window.fullscreen({ mode = "maximized" }), "This window|Maximize|Super + Ctrl + F|maximize")
bind("SUPER + SHIFT + F", d.window.fullscreen({ mode = "fullscreen" }),
  "This window|Full screen|Super + Shift + F|fullscreen")

-- ── Open ──────────────────────────────────────────────────────────────────
bind("SUPER + SPACE", panel("launcher"), "Open|Launcher and calculator|Super + Space|launcher")
bind("SUPER + A", panel("menu"), "Open|All the applications|Super + A|apps")
bind("SUPER + Return", run("kitty"), "Open|Terminal|Super + Enter|terminal")
bind("SUPER + SHIFT + Return", d.workspace.toggle_special("terminal"),
  "Open|Drop-down terminal|Super + Shift + Enter|drop-down")
bind("SUPER + B", run("xdg-open 'https://'"), "Open|Browser|Super + B|browser")
bind("SUPER + F", run("thunar"), "Open|Files|Super + F|files")
bind("SUPER + E", mail.show, "Open|Thunderbird|Super + E|mail")
bind("SUPER + D", run("discord"), "Open|Discord|Super + D|discord")
bind("SUPER + C", run("claude-desktop"), "Open|Claude|Super + C|claude")
bind("SUPER + G", run("drg-web whatsapp"), "Open|WhatsApp|Super + G|whatsapp")
bind("SUPER + SHIFT + M", panel("system"), "Open|What the computer is doing|Super + Shift + M|system")

-- ── System ────────────────────────────────────────────────────────────────
bind("SUPER + Escape", panel("power"), "System|Power menu|Super + Esc|power")
bind("CTRL + ALT + L", run("drg lock"), "System|Lock|Ctrl + Alt + L|lock")
bind("SUPER + SHIFT + N", panel("notices"), "System|Notifications|Super + Shift + N|notices")
bind("SUPER + CTRL + N", run("drg panel quiet"), "System|Do not disturb|Super + Ctrl + N|quiet")
bind("SUPER + ALT + V", panel("clipboard"), "System|Clipboard|Super + Alt + V|clipboard")
bind("SUPER + N", run("drg night-light toggle"), "System|Night light|Super + N|night-light")
bind("SUPER + SHIFT + SPACE", panel("themes"), "System|Change the wallpaper|Super + Shift + Space|wallpapers")
bind("SUPER + CTRL + T", run("drg theme next"), "System|Change the theme|Super + Ctrl + T|next-theme")
bind("SUPER + V", panel("sound"), "System|Sound|Super + V|sound")
bind("SUPER + CTRL + G", run("drg game toggle"), "System|Game mode|Super + Ctrl + G|game")
bind("SUPER + SHIFT + O", panel("settings"), "System|Quick settings|Super + Shift + O|settings")
bind("SUPER + H", panel("help"), "System|This help|Super + H|help")
bind("CTRL + ALT + Delete", run("drg logout"), "System|Log out|Ctrl + Alt + Del|logout")

-- ── Screenshots ───────────────────────────────────────────────────────────────
bind("SUPER + SHIFT + S", run("drg capture copy"), "Screenshots|Copy an area, or a window with Space|Super + Shift + S|capture-copy")
bind("SUPER + SHIFT + A", run("drg capture annotate"), "Screenshots|Capture and annotate|Super + Shift + A|capture-annotate")
bind("SUPER + F6", run("drg capture screen"), "Screenshots|Whole screen|Super + F6|capture-screen")
bind("SUPER + SHIFT + F6", run("drg capture area"), "Screenshots|An area|Super + Shift + F6|capture-area")
bind("ALT + F6", run("drg capture window"), "Screenshots|Active window|Alt + F6|capture-window")
bind("SUPER + SHIFT + T", run("drg capture text"), "Screenshots|Copy the text of an area|Super + Shift + T|capture-text")
bind("SUPER + SHIFT + R", run("drg capture record"), "Screenshots|Record the screen, and stop|Super + Shift + R|record")
bind("SUPER + Print", run("drg capture screen"))
bind("SUPER + SHIFT + Print", run("drg capture area"))
bind("ALT + Print", run("drg capture window"))

-- ── Media keys (with the screen locked too) ──────────────────
local once = { locked = true }
local repeats = { locked = true, repeating = true }
local function with(base) return { locked = base.locked, repeating = base.repeating } end

bind("XF86AudioRaiseVolume", run("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 5%+"), nil, with(repeats))
bind("XF86AudioLowerVolume", run("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-"), nil, with(repeats))
bind("ALT + XF86AudioRaiseVolume", run("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 1%+"), nil, with(repeats))
bind("ALT + XF86AudioLowerVolume", run("wpctl set-volume @DEFAULT_AUDIO_SINK@ 1%-"), nil, with(repeats))
bind("XF86AudioMute", run("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"), nil, with(once))
bind("XF86AudioMicMute", run("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"), nil, with(once))
bind("XF86AudioPlay", run("playerctl play-pause"), nil, with(once))
bind("XF86AudioPause", run("playerctl play-pause"), nil, with(once))
bind("XF86AudioNext", run("playerctl next"), nil, with(once))
bind("XF86AudioPrev", run("playerctl previous"), nil, with(once))

bind("XF86MonBrightnessUp", script("brightness.sh", "5%+"), nil, with(repeats))
bind("XF86MonBrightnessDown", script("brightness.sh", "5%-"), nil, with(repeats))
bind("XF86KbdBrightnessUp", run("brightnessctl -d '*kbd_backlight' set 10%+"), nil, with(repeats))
bind("XF86KbdBrightnessDown", run("brightnessctl -d '*kbd_backlight' set 10%-"), nil, with(repeats))

-- ── Applications, added in Settings ───────────────────────────────────────────
for name, keys in pairs(chosen) do
  local file = name:match("^app:(.+)$")
  if file and keys ~= "" then hl.bind(keys, run("drg launch " .. paths.quote(file)), {}) end
end

-- The rest of the keys of Alt + Tab, once it is known which ones are free.
if switch then
  local back = switcher.back(switch)
  switcher.bind(switch, back, not used[back] and not taken[back])
end

-- While something is chosen for a capture (rust/core/src/capture.rs), the space bar changes
-- between an area and a window. If nothing is being chosen any more, it leaves, as Esc does.
hl.define_submap("drg-capture", function()
  hl.bind("SPACE", run([[if ! pkill -USR1 -x slurp; then hyprctl dispatch "hl.dsp.submap('reset')"; fi]]), { ignore_mods = true })
  hl.bind("Escape", d.submap("reset"), { ignore_mods = true, non_consuming = true })
end)

-- While Settings waits for the keys of a shortcut, none of the above runs and it gets them
-- all. Esc, or the panel going away for whatever reason, brings them back.
hl.define_submap("drg-keys", function()
  hl.bind("Escape", d.submap("reset"), { non_consuming = true })
end)
hl.on("layer.closed", function(layer)
  if layer.namespace == "drg-panel" and hl.get_current_submap() == "drg-keys" then
    hl.dispatch(d.submap("reset"))
  end
end)
