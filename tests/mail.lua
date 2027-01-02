-- Tries hypr/mail.lua without Hyprland: when Thunderbird may open again on its own.
-- Usage, from the repo: lua5.4 tests/mail.lua
package.path = "hypr/?.lua;" .. package.path

local windows, closed, ran
local function window(title, place, class)
  return { class = class or "org.mozilla.Thunderbird", title = title, workspace = { name = place } }
end
hl = {
  dsp = { window = { close = function(a) return function() closed[#closed + 1] = a.window.title end end } },
  dispatch = function(f) f() end,
  exec_cmd = function(command, where) ran = { command = command, where = where.workspace } end,
  get_windows = function() return windows end,
}
local mail = require("mail")
local function again(all)
  windows, closed, ran = all, {}, nil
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
