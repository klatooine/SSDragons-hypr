-- Tries hypr/mail.lua without Hyprland: when Thunderbird may open again on its own.
-- Usage, from the repo: lua5.4 tests/mail.lua
package.path = "hypr/?.lua;" .. package.path

local windows, closed, ran, timers
local noted -- what the file that waits says
package.loaded.paths = { state = "/nowhere", read = function() return noted end }
io.open = function() return { write = function(_, pid) noted = tostring(pid) end, close = function() end } end
local function window(title, place, class, pid)
  return { class = class or "org.mozilla.Thunderbird", title = title, workspace = { name = place }, pid = pid or 7 }
end
hl = {
  dsp = {
    window = {
      close = function(a) return function() closed[#closed + 1] = a and a.window.title or "active" end end,
      move = function(a) return function() a.window.workspace = type(a.workspace) == "table" and a.workspace or { name = a.workspace } end end,
    },
    focus = function() return function() end end,
    exec_cmd = function(command) return function() ran = { command = command } end end,
  },
  timer = function(f, how) timers[#timers + 1] = { f = f, after = how.timeout } end,
  get_active_window = function() return windows[1] end,
  get_active_workspace = function() return { name = "1" } end,
  dispatch = function(f) f() end,
  exec_cmd = function(command, where) ran = { command = command, where = where.workspace } end,
  get_windows = function() return windows end,
}
local mail
local function again(all)
  package.loaded.mail = nil
  mail = require("mail")
  windows, closed, ran, timers, noted = all, {}, nil, {}, nil
  mail.again()
  return #closed, ran
end
local function check(what, ok) assert(ok, what) print("ok  " .. what) end

local MAIN, AWAY = "Inbox - Mozilla Thunderbird", "special:mail"
local n, what = again({ window(MAIN, AWAY), window("~", "1", "kitty") })
check("out of sight, it quits and opens again out of sight", n == 1 and what.command:find("exec thunderbird") and what.where == AWAY .. " silent")
check("in view, it is left alone", again({ window(MAIN, "2") }) == 0 and not ran)
check("while writing, it is left alone", again({ window(MAIN, AWAY), window("Write: Hello - Thunderbird", "1") }) == 0 and not ran)
check("while writing out of sight too", again({ window(MAIN, AWAY), window("Write: Hello - Thunderbird", AWAY) }) == 0 and not ran)
check("closed, it stays closed", again({ window("~", "1", "kitty") }) == 0 and not ran)

again({ window(MAIN, "1") })
mail.close()
check("closing it is when it opens again, out of sight", windows[1].workspace.name == AWAY and #closed == 1 and ran.where == AWAY .. " silent")
ran = nil
mail.show()
check("asked for while it quits, it waits", not ran and windows[1].workspace.name == AWAY)
windows = { window(MAIN, AWAY, nil, 8) }
timers[#timers].f()
check("and comes as soon as it is back", windows[1].workspace.name == "1" and not ran)

again({ window(MAIN, AWAY) })
closed, windows[1].workspace.name = {}, "1"
mail.close()
check("with no new look waiting, closing it only hides it", windows[1].workspace.name == AWAY and #closed == 0)

again({ window(MAIN, "1") })
windows, closed = { window(MAIN, "1", nil, 9) }, {}
mail.close()
check("if it already started again by itself, too", #closed == 0)
