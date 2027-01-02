-- Thunderbird stays running, out of sight, so that mail and calendars keep arriving. It
-- has no way of its own to hide on Linux: its window waits in a workspace nobody sees.

local d = hl.dsp
local HIDDEN = "special:mail"
-- It is written here when a new look waits for it to start again: its process.
local WAITING = require("paths").state .. "/mail-again"
local mail = {}
local leaving -- the process that quits to open again with its new look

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
    .. " | grep -qF 'user_pref(\"mail.account.' && { drg mail-ready; exec thunderbird; }", { workspace = HIDDEN .. " silent" })
end

-- The icon in the bar, a notice or the shortcut: it comes to where you are.
function mail.show()
  local w = windows()[1]
  if leaving and (not w or w.pid == leaving) then -- it is about to be back
    hl.timer(mail.show, { timeout = 250, type = "oneshot" })
    return
  end
  if not w then
    hl.dispatch(d.exec_cmd("drg mail-ready; exec thunderbird"))
    return
  end
  local here = hl.get_active_workspace()
  if here and w.workspace and w.workspace.name == HIDDEN then
    hl.dispatch(d.window.move({ window = w, workspace = here }))
  end
  hl.dispatch(d.focus({ window = w }))
end

-- Closes the active window. The last one of Thunderbird only hides; its menu, in the bar,
-- is where it quits. If a new look was waiting, this is when it opens again with it.
function mail.close()
  local w = hl.get_active_window()
  if w and main(w) and #windows() == 1 then
    hl.dispatch(d.window.move({ window = w, workspace = HIDDEN, follow = false }))
    if tonumber(require("paths").read(WAITING) or "") == w.pid then mail.again() end
  else
    hl.dispatch(d.window.close())
  end
end

-- With a new look, which it only reads when it starts. Only if nobody is using it: all its
-- windows are the main ones and out of sight. If not, it waits until it is closed.
function mail.again()
  local w = windows()
  if #w == 0 then return end
  for _, o in ipairs(hl.get_windows()) do
    local ours = o.class == "org.mozilla.Thunderbird"
    if ours and not (main(o) and o.workspace and o.workspace.name == HIDDEN) then
      local f = io.open(WAITING, "w")
      if f then f:write(w[1].pid) f:close() end
      return
    end
  end
  leaving = w[1].pid
  hl.timer(function() leaving = nil end, { timeout = 40000, type = "oneshot" })
  for _, o in ipairs(w) do hl.dispatch(d.window.close({ window = o })) end
  -- If it does not want to quit, it stays as it is.
  hl.exec_cmd("for _ in $(seq 60); do pgrep -u $(id -u) -x 'thunderbird(-bin)?' >/dev/null || { drg mail-ready; exec thunderbird; }; sleep 0.5; done", { workspace = HIDDEN .. " silent" })
end

return mail
