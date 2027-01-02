-- Tries hypr/shortcuts.lua without Hyprland: which keys are bound once some were changed.
-- Usage, from the repo: lua5.4 tests/shortcuts.lua
package.path = "hypr/?.lua;" .. package.path

-- Whatever is asked of Hyprland, it says yes.
local anything
anything = setmetatable({}, { __index = function() return anything end, __call = function() return anything end })

local function load_with(chosen)
  for _, name in ipairs({ "shortcuts", "mail", "fixed", "switcher" }) do package.loaded[name] = nil end
  require("theme").shortcuts = chosen
  local bound, submap = {}, nil
  hl = setmetatable({
    bind = function(keys, _, options)
      local all = submap and bound[submap] or bound
      assert(not all[keys], "twice: " .. keys)
      all[keys] = options.description or "-"
    end,
    define_submap = function(name, fill)
      bound[name], submap = {}, name
      fill()
      submap = nil
    end,
  }, { __index = anything })
  require("shortcuts")
  return bound
end

local function check(what, ok) assert(ok, what) print("ok  " .. what) end
local function is(bound, keys, name) return (bound[keys] or ""):match("|" .. name .. "$") ~= nil end

local usual = load_with({})
check("the usual ones", is(usual, "SUPER + B", "browser") and is(usual, "SUPER + F", "files"))
check("Esc leaves the submaps", usual["drg-keys"]["Escape"] and usual["drg-capture"]["Escape"])
check("Space while capturing", usual["drg-capture"]["SPACE"])

local b = load_with({ browser = "SUPER + I" })
check("a new one, and the old one free", is(b, "SUPER + I", "browser") and not b["SUPER + B"])

b = load_with({ browser = "SUPER + F" })
check("what was chosen wins over the usual one", is(b, "SUPER + F", "browser") and not b["SUPER + B"])

b = load_with({ browser = "SUPER + F", files = "SUPER + B" })
check("swapped", is(b, "SUPER + F", "browser") and is(b, "SUPER + B", "files"))

b = load_with({ browser = "", gone = "SUPER + I" })
check("none, and one that no longer exists", not b["SUPER + B"] and not b["SUPER + I"] and is(b, "SUPER + F", "files"))

b = load_with({ ["app:org.gimp.GIMP.desktop"] = "SUPER + F", ["app:x.desktop"] = "SUPER + M" })
check("applications, also with the usual keys of another", b["SUPER + M"] == "-" and b["SUPER + F"] == "-")

b = load_with({ browser = "", gone = "SUPER + I" })
local function count(t) local n = 0 for _ in pairs(t) do n = n + 1 end return n end
check("the rest stay", count(b) == count(usual) - 1)
