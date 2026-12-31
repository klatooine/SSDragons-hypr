-- Desktop: ASUS MG279 at 144 Hz and NVIDIA. Values from the previous configuration.
local M = {}

function M.monitors()
  hl.monitor({ output = "DP-1", mode = "2560x1440@143.86", position = "0x0", scale = 1 })
  hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })
end

function M.settings()
  hl.env("MOZ_DRM_DEVICE", "/dev/dri/renderD129")
  hl.config({ cursor = { no_hardware_cursors = 1 } })

  hl.window_rule({
    name = "unreal-popups",
    match = { class = "^([Uu]nreal[Ee]ditor.*)$", title = "^$" },
    float = true,
    no_initial_focus = true,
  })
  hl.window_rule({
    name = "unreal-stay-awake",
    match = { class = "^([Uu]nreal[Ee]ditor.*)$" },
    idle_inhibit = "fullscreen",
  })

  -- Audimax (hearing test in the background)
  local audimax = (os.getenv("HOME") or "") .. "/.cargo/bin/audimax-auditest"
  if require("paths").exists(audimax) then
    hl.bind("SUPER + CTRL + ALT + left", hl.dsp.exec_cmd(audimax .. " respond left"))
    hl.bind("SUPER + CTRL + ALT + right", hl.dsp.exec_cmd(audimax .. " respond right"))
    hl.bind("SUPER + CTRL + ALT + P", hl.dsp.exec_cmd(audimax .. " toggle-pause"))
    hl.window_rule({
      name = "audimax-status",
      match = { title = "^(Audimax status)$" },
      float = true, pin = true, size = "300 80", move = "80% 6%", no_initial_focus = true,
    })
  end
end

return M
