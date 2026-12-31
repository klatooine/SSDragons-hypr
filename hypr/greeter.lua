-- The Hyprland behind the login screen: no shortcuts and nothing but drg-greeter.
-- system/greeter.sh starts it.
local paths = require("paths")

local settings = paths.read("/etc/drg/settings.toml") or ""
local keyboard = settings:match('\n%s*keyboard%s*=%s*"([%w,_-]+)"') or settings:match('^%s*keyboard%s*=%s*"([%w,_-]+)"') or "us"
-- On a Mac the only keyboard here is almost always its own.
local swapped = settings:find("swap_mac_keys%s*=%s*true") and "drg:swap_mac_keys" or ""

hl.config({
  input = { kb_layout = keyboard, kb_options = swapped, touchpad = { tap_to_click = true } },
  animations = { enabled = false },
  misc = {
    background_color = "rgba(000000ff)",
    force_default_wallpaper = 0,
    disable_hyprland_logo = true,
    disable_splash_rendering = true,
    disable_watchdog_warning = true,
  },
  ecosystem = { no_update_news = true, no_donation_nag = true },
})

require("machine").monitors()

-- The monitors that are turned, turned here too. "drg" writes each one on a line of its own.
for key, about in settings:gmatch('\n%s*"?([^\n"=]-)"?%s*=%s*(%b{})') do
  local turn = tonumber(about:match("transform%s*=%s*([0-7])"))
  local mode, scale = about:match('mode%s*=%s*"([%dx@.]+)"'), tonumber(about:match("scale%s*=%s*([%d.]+)"))
  if turn and mode and scale then
    hl.monitor({ output = key, mode = mode, position = "auto", scale = scale, transform = turn })
  end
end

hl.on("hyprland.start", function()
  -- drg-greeter ends well only when someone has logged in.
  hl.exec_cmd([[drg-greeter "$DRG_SESSION" && touch "$DRG_LOGGED_IN"; hyprctl dispatch 'hl.dsp.exit()']])
end)
