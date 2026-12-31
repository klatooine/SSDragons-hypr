-- Hyprland asks before a program looks at the screen on its own. Sharing it from a video call
-- goes through the portal, which has its own question: which screen or window.
--
-- Hyprland only takes these lines when it starts. If an update brings them to a session that is
-- already open, the questions wait for the next one, or it would ask about our own captures too.

local paths = require("paths")

for _, binary in ipairs({
  "/usr/bin/grim", -- captures and the pictures of the workspaces
  "/usr/bin/wf-recorder",
  "/usr/bin/hyprlock",
  "/usr/lib/xdg-desktop-portal-hyprland",
}) do
  hl.permission({ binary = binary, type = "screencopy", mode = "allow" })
  hl.permission({ binary = binary, type = "cursorpos", mode = "allow" })
end

-- One for each Hyprland, in the folder that is emptied on logging out.
local runtime, instance = os.getenv("XDG_RUNTIME_DIR"), os.getenv("HYPRLAND_INSTANCE_SIGNATURE")
local mark = runtime and instance and (runtime .. "/drg-asks-" .. instance)

local function ask()
  hl.config({ ecosystem = { enforce_permissions = true } })
end

if mark and paths.exists(mark) then ask() end
hl.on("hyprland.start", function()
  local f = mark and io.open(mark, "w")
  if f then f:close() end
  ask()
end)
