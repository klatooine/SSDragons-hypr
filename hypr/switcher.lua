-- Alt + Tab: the windows of every workspace, the last ones used first. Each Tab goes to the
-- next one, and letting go of Alt jumps there.
--
-- Everything is decided here, where the keys arrive in order. The shell only draws it: it is
-- told through the events of Hyprland, "custom>>drg-switch <which> <window>,<window>...",
-- and "custom>>drg-switch end".

local d = hl.dsp
local SUBMAP = "drg-switch"
-- A quick Alt + Tab draws nothing.
local WAIT = 120
-- An event holds 1024 letters.
local MOST = 90

local switcher = {}
local now -- { windows, ids, at, shown }, while there is one

local function tell(what) hl.dispatch(d.event("drg-switch " .. what)) end
local function draw() tell(now.at .. " " .. table.concat(now.ids, ",")) end

-- The ones in hidden workspaces stay hidden, unless theirs is in view.
local function windows()
  local all = {}
  local shown = hl.get_active_special_workspace()
  for _, w in ipairs(hl.get_windows()) do
    local place = w.workspace
    if w.mapped and not w.hidden and place and (not place.special or shown and shown.name == place.name) then
      -- One never used has -1.
      local age = w.focus_history_id
      all[#all + 1] = { window = w, age = age < 0 and math.huge or age, n = #all }
    end
  end
  table.sort(all, function(a, b)
    if a.age ~= b.age then return a.age < b.age end
    return a.n < b.n
  end)
  for i = #all, 1, -1 do all[i] = i <= MOST and all[i].window or nil end
  return all
end

local function go_to(w)
  -- It may have closed meanwhile.
  if not w or not w.mapped or not w.workspace then return end
  -- A hidden workspace in view would stay on top.
  local shown = hl.get_active_special_workspace()
  if shown and shown.name ~= w.workspace.name then
    hl.dispatch(d.workspace.toggle_special((shown.name:gsub("^special:", ""))))
  end
  hl.dispatch(d.focus({ window = w }))
  hl.dispatch(d.window.alter_zorder({ mode = "top", window = w }))
end

local function finish(w)
  now = nil
  -- Also if the configuration was read again halfway, and there is nothing to finish.
  if hl.get_current_submap() == SUBMAP then hl.dispatch(d.submap("reset")) end
  go_to(w)
  tell("end")
end

local function step(by)
  now.at = (now.at - 1 + by) % #now.windows + 1
  if now.shown then draw() end
end

local function start(by)
  local all = windows()
  if #all == 0 then return end
  local this = { windows = all, ids = {}, at = 1, shown = false }
  for i, w in ipairs(all) do this.ids[i] = w.stable_id end
  now = this
  -- From the one in use to the one before. With none in use, the first is already another.
  if all[1].active then step(by) elseif by < 0 then this.at = #all end
  hl.dispatch(d.submap(SUBMAP))
  hl.timer(function()
    if now == this then
      this.shown = true
      draw()
    end
  end, { timeout = WAIT, type = "oneshot" })
end

function switcher.next() if now then step(1) else start(1) end end
function switcher.previous() if now then step(-1) else start(-1) end end

-- Alt is up.
function switcher.done()
  if now or hl.get_current_submap() == SUBMAP then finish(now and now.windows[now.at]) end
end

function switcher.cancel() finish() end

-- The one that was clicked, for the shell.
function switcher.pick(id)
  return function()
    for i, own in ipairs(now and now.ids or {}) do
      if own == id then return finish(now.windows[i]) end
    end
    finish()
  end
end

-- The same keys with Shift, to go back; without it, if they have it.
function switcher.back(keys)
  local without, n = keys:gsub("SHIFT %+ ", "")
  return n > 0 and without or keys:gsub("([^+ ]+)$", "SHIFT + %1")
end

function switcher.bind(keys, back, is_free)
  if is_free then hl.bind(back, switcher.previous, {}) end

  -- By their place on the keyboard, both Alt and both Super: by name, it would not count
  -- while Tab is still down. They belong to the submap in which they were pressed, which is
  -- not this one. The application gets them as well. And "transparent", or any shortcut
  -- pressed meanwhile would take away the letting go.
  for _, code in ipairs({ 64, 108, 133, 134 }) do
    hl.bind("code:" .. code, switcher.done,
      { release = true, ignore_mods = true, non_consuming = true, submap_universal = true, locked = true, transparent = true })
  end

  hl.define_submap(SUBMAP, function()
    hl.bind(keys, switcher.next, {})
    hl.bind(back, switcher.previous, {})
    local own = keys:match("[^+ ]+$")
    for key, action in pairs({
      right = switcher.next, down = switcher.next, left = switcher.previous, up = switcher.previous,
      Return = switcher.done, KP_Enter = switcher.done, Escape = switcher.cancel,
    }) do
      -- Enter or Esc may be the one that was chosen for this.
      if key ~= own then hl.bind(key, action, { ignore_mods = true }) end
    end
  end)
end

return switcher
