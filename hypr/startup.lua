hl.on("hyprland.start", function()
  hl.exec_cmd("dbus-update-activation-environment --systemd WAYLAND_DISPLAY XDG_CURRENT_DESKTOP HYPRLAND_INSTANCE_SIGNATURE DRG"
    -- The services of the desktop wait for this, the permission agent too.
    .. "; systemctl --user stop drg-session.target; systemctl --user start drg-session.target hyprpolkitagent.service")
  hl.exec_cmd("gnome-keyring-daemon --start --components=secrets")
  -- Random theme and wallpaper, if due. Everything that reads the theme waits for it.
  hl.exec_cmd("drg boot; drg-scene --wallpaper & systemctl --user restart hypridle.service & exec drg-shell")

  -- What was copied, passwords too, does not outlive the session. The whole file goes:
  -- "cliphist wipe" leaves the old text inside until something else is written over it.
  hl.exec_cmd([[rm -f "${XDG_CACHE_HOME:-$HOME/.cache}/cliphist/db"]]
    .. "; wl-paste --type text --watch cliphist store & exec wl-paste --type image --watch cliphist store")
  -- After starting from an old copy of the system, it offers to stay in it for good.
  hl.exec_cmd("command -v limine-snapper-restore && sleep 5 && exec limine-snapper-restore --notify")
  -- It waits in the tray, if it is installed.
  hl.exec_cmd("command -v nextcloud && sleep 3 && exec nextcloud --background")
  -- The one that makes the copies on their day. Outside GNOME nobody else starts it; the wait is
  -- the one it asks for itself, so that it does not compete with the start of the session.
  hl.exec_cmd("command -v pika-backup-monitor && sleep 90 && exec pika-backup-monitor")
  require("mail").start()
end)
