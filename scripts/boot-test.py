#!/usr/bin/env python3
"""Starts the ISO in a virtual machine, uses the desktop and takes pictures.

boot-test.py <iso> bios|uefi|direct <folder>

"direct" skips the start menu, writes the log to serial.log and runs the test
drive. It fails if the bar never shows up or the screen ignores clicks.
"""
import json, os, re, shutil, socket, subprocess, sys, time
from PIL import Image, ImageChops

iso, mode, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
out = os.path.abspath(out)
WIDTH, HEIGHT = 1366, 768
qmp_path = f"/tmp/lwk-{mode}.sock"
serial = f"{out}/serial.log"

cmd = ["qemu-system-x86_64", "-machine", "q35", "-m", "3072", "-smp", "3", "-display", "none",
       "-device", f"virtio-vga,xres={WIDTH},yres={HEIGHT}", "-device", "qemu-xhci", "-device", "usb-tablet",
       "-serial", f"file:{serial}", "-qmp", f"unix:{qmp_path},server,nowait", "-nic", "user"]
kvm = os.access("/dev/kvm", os.W_OK)
cmd += ["-enable-kvm", "-cpu", "host"] if kvm else ["-cpu", "max"]
if mode == "uefi":
    shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", "/tmp/vars.fd")
    cmd += ["-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
            "-drive", "if=pflash,format=raw,file=/tmp/vars.fd"]
if mode == "direct":
    listing = subprocess.check_output(["xorriso", "-indev", iso, "-find", "/live", "-type", "f"], text=True, stderr=subprocess.DEVNULL)
    names = [n.strip("'") for n in listing.split()]
    pick = lambda start: min(n for n in names if n.startswith(start))
    subprocess.check_call(["xorriso", "-osirrox", "on", "-indev", iso, "-extract", pick("/live/vmlinuz"), "/tmp/vmlinuz",
                           "-extract", pick("/live/initrd"), "/tmp/initrd"], stderr=subprocess.DEVNULL)
    cmd += ["-kernel", "/tmp/vmlinuz", "-initrd", "/tmp/initrd", "-append",
            "boot=live components username=lwk hostname=lwkos console=ttyS0 systemd.journald.forward_to_console=1 lwk.drive"]
cmd += ["-cdrom", iso]
print("kvm" if kvm else "no kvm, this will be slow", flush=True)
vm = subprocess.Popen(cmd)

sock = socket.socket(socket.AF_UNIX)
for _ in range(50):
    try:
        sock.connect(qmp_path)
        break
    except OSError:
        time.sleep(0.2)
lines = sock.makefile("r")
lines.readline()

def qmp(name, **args):
    sock.sendall(json.dumps({"execute": name, "arguments": args}).encode() + b"\n")
    while True:
        reply = json.loads(lines.readline())
        if "error" in reply:
            raise RuntimeError(reply["error"])
        if "return" in reply:
            return reply["return"]

def shot(name):
    path = f"/tmp/{mode}-shot.png"
    qmp("screendump", filename=path, format="png")
    image = Image.open(path).convert("RGB")
    # Small enough to fetch over a slow line. The checks use the exact picture.
    image.save(f"{out}/{name}.jpg", quality=88)
    return image

def move(x, y):
    to = lambda v, full: int(v * 32767 / full)
    qmp("input-send-event", events=[{"type": "abs", "data": {"axis": "x", "value": to(x, WIDTH)}},
                                     {"type": "abs", "data": {"axis": "y", "value": to(y, HEIGHT)}}])

def click(x, y, button="left"):
    move(x, y)
    time.sleep(0.6)
    for down in (True, False):
        qmp("input-send-event", events=[{"type": "btn", "data": {"button": button, "down": down}}])
        time.sleep(0.1)

def keys(*names):
    for name in names:
        qmp("send-key", keys=[{"type": "qcode", "data": name}])
        time.sleep(0.15)

def gold(image, box):
    return sum(1 for r, g, b in image.crop(box).getdata() if r > 190 and 110 < g < 225 and b < 160 and r - b > 70)

def differs(a, b, box):
    return sum(1 for p in ImageChops.difference(a.crop(box), b.crop(box)).convert("L").getdata() if p > 12)

def find_moon(image):
    """The middle of the moon in the dock: the densest spot of its colour below the upper rim."""
    px = image.load()
    amber = [sum(all(abs(a - b) < 10 for a, b in zip(px[x, y], (244, 200, 119))) for y in range(HEIGHT - 62, HEIGHT - 20))
             for x in range(WIDTH)]
    spots = [sum(amber[x:x + 22]) for x in range(WIDTH - 22)]
    return (spots.index(max(spots)) + 11, max(spots))

def follows(image):
    """Does the glass lie under the icons? Compares its lower rim with the moon."""
    px = image.load()
    rim = [x for x in range(WIDTH) if any(px[x, y][0] > 110 and px[x, y][0] - px[x, y][2] > 35 for y in (HEIGHT - 12, HEIGHT - 11))]
    moon, sure = find_moon(image)
    if len(rim) < 80 or sure < 60:
        print(f"      no glass or no moon: {len(rim)} {sure}")
        return False
    print(f"      glass from {rim[0]} to {rim[-1]}, moon at {moon}")
    # 18 at rest, a little more while the icons swell.
    return 16 <= moon - rim[0] <= 45 and rim[-1] - moon > 90

BAR = (400, HEIGHT - 75, 960, HEIGHT)
problems = []
def check(ok, what):
    print(("ok    " if ok else "FAIL  ") + what, flush=True)
    if not ok:
        problems.append(what)

qmp("qmp_capabilities")
begun = time.time()
limit = 150 if kvm else 700
up = None
while time.time() - begun < limit and vm.poll() is None:
    time.sleep(3)
    image = shot("boot")
    if image.size == (WIDTH, HEIGHT) and gold(image, BAR) > 150:
        up = time.time() - begun
        break
    # The start menu waits for a key.
    if mode != "direct" and 6 < time.time() - begun < 20:
        qmp("send-key", keys=[{"type": "qcode", "data": "ret"}])
check(up is not None, f"the bar shows up ({up:.0f} s)" if up else "the bar shows up")

if up:
    if mode == "direct":
        moving = []
        for i in range(3):
            time.sleep(3)
            moving.append(follows(shot(f"drive-{i}")))
        check(all(moving), "the glass follows the bar")
        for _ in range(20):
            if "test drive:" in open(serial, errors="replace").read():
                break
            time.sleep(1)
        log = open(serial, errors="replace").read()
        told = [l.split("test drive:")[1].strip() for l in log.splitlines() if "test drive:" in l]
        check(bool(told), f"test drive: {told[-1] if told else 'no result'}")
        check("glass from the window manager: yes" in log, "KWin offers LwkGlass")
    time.sleep(2)
    move(683, 300)
    time.sleep(1)
    still = shot("1-desktop")
    y = HEIGHT - 39
    # The icons are 52 apart.
    moon = find_moon(still)[0]
    terminal = moon + 52
    MIDDLE, SCREEN = (380, 210, 990, 670), (350, 100, 1016, 600)
    move(moon + 20, y)
    time.sleep(1)
    hover = shot("2-hover")
    check(differs(still, hover, (450, HEIGHT - 110, 920, HEIGHT)) > 300, "icons swell under the cursor")
    check(follows(still) and follows(hover), "the glass lies under the icons")

    click(moon, y)
    time.sleep(1.5)
    launcher = shot("3-launcher")
    check(differs(still, launcher, MIDDLE) > 30000, "the moon opens the launcher")
    keys("t", "e", "r", "m")
    time.sleep(1)
    check(differs(launcher, shot("4-search"), MIDDLE) > 3000, "typing searches")
    keys("ret")
    time.sleep(5)
    move(683, 60)
    time.sleep(1)
    opened = shot("5-terminal")
    check(differs(still, opened, SCREEN) > 30000, "Enter opens what was found")
    check(differs(still, opened, (terminal - 10, HEIGHT - 18, terminal + 11, HEIGHT - 12)) > 15, "the dock marks the open app")
    check(differs(still, opened, (40, 2, 540, 28)) > 60, "the menu bar names the app in front")

    click(terminal, y)
    time.sleep(1.5)
    move(683, 60)
    time.sleep(1)
    check(differs(still, shot("6-hidden"), SCREEN) < 3000, "a click on its icon puts the window away")
    click(terminal, y)
    time.sleep(1.5)
    move(683, 60)
    time.sleep(1)
    check(differs(still, shot("7-back"), SCREEN) > 30000, "another click brings it back")
    click(terminal, y, "right")
    time.sleep(1.5)
    shot("8-app-menu")
    # "Close" is the last row, and the menu ends above the dock.
    click(terminal, HEIGHT - 78 - 16 - 9 - 17)
    time.sleep(2)
    move(683, 60)
    time.sleep(1)
    check(differs(still, shot("9-closed"), SCREEN) < 3000, "the menu of the icon closes the window")

    click(22, 15)
    time.sleep(1.5)
    check(differs(still, shot("10-moon-menu"), (10, 32, 220, 240)) > 1500, "the moon in the menu bar opens a menu")
    click(683, 300)
    click(WIDTH - 40, 15)
    time.sleep(1.5)
    check(differs(still, shot("11-center"), (1050, 32, 1360, 180)) > 1500, "the clock opens the control centre")
    click(683, 300)
    click(683, 300, "right")
    time.sleep(1.5)
    check(differs(still, shot("12-switches"), (520, 150, 850, 670)) > 3000, "a right click opens the switches")
    click(683, 100)
    time.sleep(1)
    keys("meta_l")
    time.sleep(2.5)
    check(differs(still, shot("13-meta"), MIDDLE) > 30000, "the Windows key opens the launcher")
    keys("esc")
    time.sleep(1)
    check(differs(still, shot("14-end"), MIDDLE) < 3000, "Escape closes it")
    if mode == "direct":
        log = open(serial, errors="replace").read()
        check(re.search(r"Welcome to (\x1b\[[0-9;]*m)*LwkOS", log), "the system calls itself LwkOS")
        check("open windows from the window manager: yes" in log, "KWin shares its window list")
        check(log.count("lwkshell ended") == 0, "the shell never stopped")
qmp("quit")
vm.wait(20)
sys.exit(1 if problems else 0)
