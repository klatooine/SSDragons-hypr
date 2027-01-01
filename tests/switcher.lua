-- Tries Alt + Tab, hypr/switcher.lua, without Hyprland: a made-up one keeps what it is told.
-- Usage, from the repo: lua5.4 tests/switcher.lua
package.path = "hypr/?.lua;" .. package.path

local windows, focused, submap, special, told, timer, binds
local function window(id, place, hidden)
  return { stable_id = id, mapped = true, hidden = hidden, workspace = { name = place, special = place:find("^special:") ~= nil } }
end

hl = {
  dsp = {
    event = function(text) return function() told[#told + 1] = text end end,
    submap = function(name) return function() submap = name == "reset" and "" or name end end,
    focus = function(a) return function() focused = a.window end end,
    window = { alter_zorder = function() return function() end end },
    workspace = { toggle_special = function(name) return function() special = special ~= name and name or nil end end },
  },
  dispatch = function(f) f() end,
  timer = function(f) timer = f end,
  get_windows = function() return windows end,
  get_current_submap = function() return submap end,
  get_active_special_workspace = function() return special and { name = "special:" .. special } end,
  define_submap = function(_, fill) local out = binds; binds = {}; fill(); out.inside, binds = binds, out end,
  bind = function(keys, action) assert(not binds[keys], "twice: " .. keys); binds[keys] = action end,
}

-- The most recent first; the first is in use unless told otherwise.
local function open(all, none_in_use)
  package.loaded.switcher = nil
  windows, focused, submap, special, told, timer, binds = {}, nil, "", nil, {}, nil, {}
  for i, w in ipairs(all) do
    w.focus_history_id, w.active = i - 1, i == 1 and not none_in_use
    table.insert(windows, 1, w) -- Hyprland gives them in another order
  end
  return require("switcher")
end
local function check(what, ok) assert(ok, what) print("ok  " .. what) end
local function on() return focused and focused.stable_id end
local function three() return { window("a", "1"), window("b", "2"), window("c", "1") } end

local s = open(three())
s.next() s.done()
check("a quick one goes to the one before, and draws nothing", on() == "b" and table.concat(told, "/") == "drg-switch end" and submap == "")
timer()
check("nor later", #told == 1)

s = open(three())
s.next() timer() s.next()
check("it is drawn, and follows the Tab", told[1] == "drg-switch 2 a,b,c" and told[2] == "drg-switch 3 a,b,c" and submap == "drg-switch")
s.next() s.previous() s.done()
check("around and back", on() == "c" and told[#told] == "drg-switch end")

s = open(three())
s.previous() s.done()
check("backwards", on() == "c")

s = open(three())
s.next() s.cancel()
check("Esc stays", not on() and submap == "")
s.done()
check("letting go of Alt afterwards does nothing", not on() and #told == 1)

s = open(three(), true)
s.next() s.done()
check("with none in use, the last one", on() == "a")

s = open({ window("a", "1") })
s.next() s.done()
check("only one", on() == "a")
s = open({})
s.next()
check("none at all", submap == "" and not timer)

local all = { window("a", "1"), window("m", "special:mail"), window("g", "1", true), window("b", "1") }
s = open(all)
s.next() s.done()
check("the hidden ones stay out", on() == "b")
s = open(all)
special = "mail"
s.next() timer() s.next() s.done()
check("those in view are in, and go away", told[1] == "drg-switch 2 a,m,b" and on() == "b" and not special)

s = open(three())
s.next()
windows[2].mapped, windows[2].workspace = nil, nil
s.done()
check("it closed meanwhile", not on() and submap == "")

s = open(three())
s.next() s.pick("c")()
check("a click", on() == "c" and submap == "")
s.pick("c")()
check("too late", submap == "")

check("the keys to go back", s.back("ALT + Tab") == "ALT + SHIFT + Tab" and s.back("SUPER + SHIFT + I") == "SUPER + I")
s = open(three())
s.bind("SUPER + Return", "SUPER + SHIFT + Return", false)
check("keys of its own", not binds["SUPER + SHIFT + Return"] and binds["code:64"] and binds.inside["SUPER + Return"] and not binds.inside.Return and binds.inside.Escape)

local many = {}
for i = 1, 200 do many[i] = window("180000ff", "1") end
s = open(many)
s.next() timer()
check("they fit in an event", #told[1] < 1024)
