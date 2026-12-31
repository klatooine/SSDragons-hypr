"""Tries hypr/fixed.lua in a nested Hyprland with made-up monitors. Usage: check.py <folder of the repo>"""
import json, os, subprocess, sys, tempfile, time

repo = os.path.abspath(sys.argv[1])
work = tempfile.mkdtemp(prefix="drg-fixed-")
state = f"{work}/state/drg"
os.makedirs(state)
runtime = os.environ["XDG_RUNTIME_DIR"]


def fixed(*names):
    with open(f"{state}/theme.lua", "w") as f:
        f.write('return { animated = false, fixed_screens = { %s } }' % ", ".join(f'"{n}"' for n in names))


config = f"{repo}/hypr/zz-check.lua"
with open(config, "w") as f:
    f.write('''require("look") require("rules") require("shortcuts")
hl.config({ misc = { disable_hyprland_logo = true, disable_splash_rendering = true }, ecosystem = { no_update_news = true, no_donation_nag = true }, xwayland = { enabled = false } })
hl.monitor({ output = "", mode = "1280x720@60", position = "auto", scale = 1 })
''')
fixed()
outer = os.environ["HYPRLAND_INSTANCE_SIGNATURE"]
before = set(os.listdir(f"{runtime}/hypr"))
# Out of sight in the real session.
command = f"env -u HYPRLAND_INSTANCE_SIGNATURE XDG_STATE_HOME={work}/state Hyprland --config {config} > {work}/log 2>&1"
subprocess.run(["hyprctl", "-i", outer, "dispatch", f'hl.dsp.exec_cmd([[{command}]], {{ workspace = "special:drgcheck silent" }})'], check=True, stdout=subprocess.DEVNULL)
inner = None
for _ in range(60):
    new = [d for d in set(os.listdir(f"{runtime}/hypr")) - before if os.path.exists(f"{runtime}/hypr/{d}/.socket.sock")]
    if new:
        inner = new[0]
        break
    time.sleep(0.25)
assert inner, open(f"{work}/log").read()[-2000:]
time.sleep(1.5)


def ctl(*a):
    return subprocess.run(["hyprctl", "-i", inner, *a], capture_output=True, text=True, timeout=10).stdout.strip()


def do(code, wait=0.35):
    r = ctl("dispatch", code)
    if r != "ok":
        print("   dispatch", code, "->", r)
    time.sleep(wait)


def look():
    ms = json.loads(ctl("-j", "monitors"))
    ws = json.loads(ctl("-j", "clients"))
    names = {m["id"]: m["name"] for m in ms}
    return {
        "shown": {m["name"]: m["activeWorkspace"]["name"] for m in ms},
        "focus": next((m["name"] for m in ms if m["focused"]), None),
        "windows": {w["class"]: (w["workspace"]["name"], names.get(w["monitor"])) for w in ws},
    }


bad = 0


def check(what, test):
    global bad
    s = look()
    try:
        ok = test(s)
    except Exception as e:
        ok = False
        print("  ", repr(e))
    bad += not ok
    print("ok  " if ok else "FAIL", what, "" if ok else json.dumps(s))


def window(name):
    do(f'hl.dsp.exec_cmd("kitty --class {name} sleep 900")', 0)
    for _ in range(40):
        if name in look()["windows"]:
            break
        time.sleep(0.15)
    time.sleep(0.2)


focus = lambda m: do(f'hl.dsp.focus({{ monitor = "{m}" }})')
go = lambda n: do(f'hl.dsp.focus({{ workspace = {n} }})')
lua = lambda c: do(f'require("fixed").{c}')
F = "fixed-SIDE"

try:
    ctl("output", "create", "headless", "MAIN")
    ctl("output", "create", "headless", "SIDE")
    time.sleep(0.5)
    ctl("output", "remove", "WAYLAND-1")
    time.sleep(0.8)
    print("config errors:", ctl("configerrors") or "none")
    print("start", json.dumps(look()))
    focus("SIDE"); window("s1")
    focus("MAIN"); window("m1")
    fixed("SIDE"); ctl("reload"); time.sleep(0.8)
    check("switched on: SIDE keeps its window", lambda s: s["shown"]["SIDE"] == F and s["windows"]["s1"] == (F, "SIDE") and s["windows"]["m1"][1] == "MAIN")
    for n in (1, 2, 3, 4, 5):
        go(n)
        check(f"Super+{n} from MAIN", lambda s: s["shown"] == {"MAIN": str(n), "SIDE": F} and s["focus"] == "MAIN")
    for n in (7, 2, 10):
        focus("SIDE"); go(n)
        check(f"Super+{n} from SIDE", lambda s: s["shown"] == {"MAIN": str(n), "SIDE": F} and s["focus"] == "MAIN")
    for step in ("m+1", "m-1", "e+1", "e-1"):
        focus("SIDE"); lua(f'go("{step}")')
        check(f"{step} from SIDE", lambda s: s["shown"]["SIDE"] == F and s["shown"]["MAIN"].isdigit() and s["focus"] == "MAIN")
        lua(f'go("{step}")')
        check(f"{step} from MAIN", lambda s: s["shown"]["SIDE"] == F and s["shown"]["MAIN"].isdigit() and s["focus"] == "MAIN")
    go(6); window("m6")
    do("hl.dsp.window.move({ workspace = 8 })")
    check("Super+Shift+8 from MAIN", lambda s: s["windows"]["m6"] == ("8", "MAIN") and s["shown"] == {"MAIN": "8", "SIDE": F})
    focus("SIDE"); window("s2")
    check("a window opened on SIDE stays there", lambda s: s["windows"]["s2"] == (F, "SIDE"))
    do("hl.dsp.window.move({ workspace = 9 })")
    check("Super+Shift+9 from SIDE", lambda s: s["windows"]["s2"] == ("9", "MAIN") and s["shown"] == {"MAIN": "9", "SIDE": F})
    focus("SIDE"); window("s3"); lua('send("r+1")')
    check("Super+Shift+right from SIDE", lambda s: s["windows"]["s3"] == ("9", "MAIN") and s["shown"]["SIDE"] == F)
    focus("SIDE"); window("s4"); do("hl.dsp.window.move({ workspace = 4, follow = false })")
    check("Super+Ctrl+4 from SIDE", lambda s: s["windows"]["s4"] == ("4", "MAIN") and s["shown"]["SIDE"] == F)
    focus("SIDE"); do("hl.dsp.focus({ workspace = 15 })", 0.6)
    check("a number out of the list does not stay on SIDE", lambda s: s["shown"]["SIDE"] == F)
    go(1); ctl("reload"); time.sleep(0.8)
    check("a reload changes nothing", lambda s: s["shown"] == {"MAIN": "1", "SIDE": F} and s["windows"]["s1"] == (F, "SIDE"))
    ctl("output", "remove", "SIDE"); time.sleep(0.8)
    check("SIDE unplugged: its window waits", lambda s: s["windows"]["s1"] == (F, "MAIN") and s["shown"] == {"MAIN": "1"})
    do(f'hl.dsp.focus({{ workspace = "name:{F}" }})')
    check("and can be seen from the bar", lambda s: s["shown"] == {"MAIN": F})
    go(3)
    ctl("output", "create", "headless", "SIDE"); time.sleep(1)
    check("SIDE back: with its window", lambda s: s["shown"] == {"MAIN": "3", "SIDE": F} and s["windows"]["s1"] == (F, "SIDE"))
    ctl("output", "remove", "MAIN"); time.sleep(0.8)
    go(9)
    check("MAIN unplugged: SIDE works like any other", lambda s: s["shown"] == {"SIDE": "9"})
    ctl("output", "create", "headless", "MAIN"); time.sleep(1)
    check("MAIN back: each to its own", lambda s: s["shown"]["SIDE"] == F and s["shown"]["MAIN"].isdigit() and s["windows"]["s2"][1] == "MAIN" and s["windows"]["m1"][1] == "MAIN" and s["windows"]["s1"] == (F, "SIDE"))
    for n in (2, 5):
        go(n)
        check(f"Super+{n} after that", lambda s: s["shown"] == {"MAIN": str(n), "SIDE": F})
    ctl("output", "create", "headless", "THIRD"); time.sleep(0.8)
    focus("THIRD"); focus("SIDE"); go(12 - 6)
    check("three monitors: a new one opens on the last in use, not on SIDE", lambda s: s["shown"]["SIDE"] == F and s["shown"]["THIRD"] == "6")
    ctl("output", "remove", "THIRD"); time.sleep(0.8)
    fixed("MAIN"); ctl("reload"); time.sleep(0.8)
    go(2); go(3)
    check("the other one fixed instead", lambda s: s["shown"] == {"MAIN": "fixed-MAIN", "SIDE": "3"} and s["windows"]["s1"][0].isdigit())
    fixed(); ctl("reload"); time.sleep(0.8)
    check("switched off: all with numbers", lambda s: all(v.isdigit() for v in s["shown"].values()) and all(w[0].isdigit() for w in s["windows"].values()) and len(s["windows"]) >= 5)
    print("config errors:", ctl("configerrors") or "none")
finally:
    ctl("dispatch", "hl.dsp.exit()")
    time.sleep(1)
    os.remove(config)
    print("failures:", bad, "| log:", f"{work}/log")
