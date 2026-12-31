-- Entry point. Each part lives in its own file; here they are only loaded.
-- Colors, font and borders: themes/<name>/theme.toml
-- What belongs to one computer: hosts/

local machine = require("machine")

require("environment")
require("look")
require("input")
require("rules")
require("permissions")
require("shortcuts")
require("gestures")
require("startup")

-- The computer goes last so that it can correct anything above.
machine.monitors()
if machine.settings then machine.settings() end

-- And after it, what was chosen in the settings.
for _, screen in ipairs(require("theme").screens) do
  hl.monitor({ output = screen.output, mode = screen.mode, position = screen.position or "auto", scale = screen.scale, mirror = screen.mirror or "", transform = screen.transform or 0 })
end
