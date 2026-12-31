-- Thunderbird stays running, out of sight, so that mail and calendars keep arriving. It
-- has no way of its own to hide on Linux: its window waits in a workspace nobody sees.

local d = hl.dsp
local HIDDEN = "special:mail"
local mail = {}

-- Its main windows. The ones for writing and for events do not end like this.
local function main(w) return w.class == "org.mozilla.Thunderbird" and w.title:find("Mozilla Thunderbird$") ~= nil end
local function windows()
  local all = {}
  for _, w in ipairs(hl.get_windows()) do
    if main(w) then all[#all + 1] = w end
  end
  return all
end

-- With the session, only if it already has an account.
function mail.start()
  hl.exec_cmd("sleep 3; command -v thunderbird && cat ~/.thunderbird/*/prefs.js ~/.config/thunderbird/*/prefs.js 2>/dev/null"
    .. " | grep -qF 'user_pref(\"mail.account.' && exec thunderbird", { workspace = HIDDEN .. " silent" })
end

-- The icon in the bar, a notice or the shortcut: it comes to where you are.
function mail.show()
  local w = windows()[1]
  if not w then
    hl.dispatch(d.exec_cmd("thunderbird"))
    return
  end
  local here = hl.get_active_workspace()
  if here and w.workspace and w.workspace.name == HIDDEN then
    hl.dispatch(d.window.move({ window = w, workspace = here }))
  end
  hl.dispatch(d.focus({ window = w }))
end

-- Closes the active window. The last one of Thunderbird only hides; its menu, in the bar,
-- is where it quits.
function mail.close()
  local w = hl.get_active_window()
  if w and main(w) and #windows() == 1 then
    hl.dispatch(d.window.move({ window = w, workspace = HIDDEN, follow = false }))
  else
    hl.dispatch(d.window.close())
  end
end

return mail
