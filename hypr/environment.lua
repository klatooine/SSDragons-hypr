hl.env("XDG_CURRENT_DESKTOP", "Hyprland")
hl.env("XDG_SESSION_DESKTOP", "Hyprland")
hl.env("XDG_SESSION_TYPE", "wayland")

hl.env("GDK_BACKEND", "wayland,x11,*")
hl.env("QT_QPA_PLATFORM", "wayland;xcb")
hl.env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
hl.env("QT_QUICK_CONTROLS_STYLE", "Basic")
hl.env("MOZ_ENABLE_WAYLAND", "1")
hl.env("ELECTRON_OZONE_PLATFORM_HINT", "auto")

hl.env("XCURSOR_SIZE", "24")
hl.env("HYPRCURSOR_SIZE", "24")

-- Programs installed for this person only, such as ssct.
local home, path = os.getenv("HOME"), os.getenv("PATH")
if home and path and not (":" .. path .. ":"):find(":" .. home .. "/.local/bin:", 1, true) then
  hl.env("PATH", home .. "/.local/bin:" .. path)
end

-- The ssh agent (gcr-ssh-agent.socket, which install.sh enables), unless there is another.
local runtime, agent = os.getenv("XDG_RUNTIME_DIR"), os.getenv("SSH_AUTH_SOCK")
if runtime and (not agent or agent == "" or agent == runtime .. "/gcr/ssh") then
  hl.env("SSH_AUTH_SOCK", runtime .. "/gcr/ssh")
end

-- So that hypridle and the scripts can find this folder.
hl.env("DRG", require("paths").hypr)
