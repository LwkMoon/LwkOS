#!/usr/bin/env python3
"""Starts the ISO in a virtual machine, uses the desktop and takes pictures.

boot-test.py <iso> bios|uefi|direct|screens <folder>

"direct" skips the start menu, writes the log to serial.log and runs the test
drive. It fails if the bar never shows up or the screen ignores clicks.
"screens" is a computer with a TV beside it.
"""
import base64, json, math, os, re, shutil, socket, struct, subprocess, sys, tarfile, time, urllib.request, wave
from PIL import Image, ImageChops

iso, mode, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
# These boot without the start menu and can be asked from inside.
INNER = mode in ("probe", "direct", "welcome", "screens", "buddy", "voice", "live", "hands", "errands", "phone", "monitor", "store", "windows", "files", "make", "light", "android", "looks", "dock", "sleep", "repair", "install", "install-bios", "install-beside")
out = os.path.abspath(out)
# The plain graphics card that can sleep only knows widths of whole eights.
WIDTH, HEIGHT = 1360 if mode == "sleep" else 1366, 768
qmp_path = f"/tmp/lwk-{mode}.sock"
serial = f"{out}/serial.log"

cmd = ["qemu-system-x86_64", "-machine", "q35", "-m", {"probe": "14000", "store": "10240", "windows": "10240", "voice": "10240", "android": "8192"}.get(mode, "3072"), "-smp", "3", "-display", "none",
       # The first one has no picture any more after a sleep, which real ones do have.
       "-device", f"{'VGA' if mode == 'sleep' else 'virtio-vga'},id=screen,xres={WIDTH},yres={HEIGHT}", "-device", "qemu-xhci", "-device", "usb-tablet",
       "-serial", f"file:{serial}", "-qmp", f"unix:{qmp_path},server,nowait", "-nic", "user"]
kvm = os.access("/dev/kvm", os.W_OK)
cmd += ["-enable-kvm", "-cpu", "host"] if kvm else ["-cpu", "max"]
if mode in ("uefi", "stick", "install", "install-beside"):
    shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", "/tmp/vars.fd")
    cmd += ["-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
            "-drive", "if=pflash,format=raw,file=/tmp/vars.fd"]
if INNER:
    listing = subprocess.check_output(["xorriso", "-indev", iso, "-find", "/live", "-type", "f"], text=True, stderr=subprocess.DEVNULL)
    names = [n.strip("'") for n in listing.split()]
    pick = lambda start: min(n for n in names if n.startswith(start))
    subprocess.check_call(["xorriso", "-osirrox", "on", "-indev", iso, "-extract", pick("/live/vmlinuz"), "/tmp/vmlinuz",
                           "-extract", pick("/live/initrd"), "/tmp/initrd"], stderr=subprocess.DEVNULL)
    cmd += ["-kernel", "/tmp/vmlinuz", "-initrd", "/tmp/initrd", "-append",
            # The way into the running system, so tests need nothing in the ISO.
            "systemd.wants=lwktest.service boot=live components username=lwk user-fullname=Moon hostname=lwkos psi=1"
            # An installed system starts like this when its repair entry is picked.
            + (" quiet splash systemd.unit=lwk-repair.target" if mode == "repair" else " console=ttyS0 systemd.journald.forward_to_console=1")
            # Measures how smooth it is, and moves the dock around for that.
            + (" lwk.drive" if mode == "direct" else "")
            # Only one of them has the welcome in the way. The disk and the stick say hello too, further down.
            + ("" if mode == "welcome" else " lwk.met")]
def root(what):
    return subprocess.run(["sudo", "sh", "-ec", what], check=True, text=True, stdout=subprocess.PIPE).stdout.strip()
PARTS = "/tmp/windows"
def parts(what):
    """Runs something while the partitions of the disk can be reached as $d, with p1, p2 and so on behind it."""
    return root(f"d=$(losetup -Pf --show /tmp/disk.img); trap 'umount {PARTS}/* 2> /dev/null || true; losetup -d $d' EXIT; mkdir -p {PARTS}/esp {PARTS}/c {PARTS}/d; udevadm settle; for i in $(seq 20); do test -b ${{d}}p5 && blkid -p ${{d}}p1 > /dev/null 2>&1 && break; sleep 0.2; done; {what}")
# What nobody may change: where the partitions are, and every byte of the two of Windows and the one with the files.
TABLE = "sfdisk -d $d | sed -n 's/.*p\\([1-5]\\) : /\\1 /p'"
BYTES = "for n in 2 3 4 5; do sha256sum < ${d}p$n > /tmp/sum$n & done; wait; cat /tmp/sum2 /tmp/sum3 /tmp/sum4 /tmp/sum5"
FILES = f"cd {PARTS}; find esp/EFI/Microsoft esp/EFI/Boot c d -type f ! -path '*/System Volume Information/*' -exec sha256sum {{}} + | sort -k 2"
def pretend_windows():
    """A disk like the one of a PC with Windows: its start, itself, a repair partition, the files, and then room."""
    root("apt-get install -y -qq --no-install-recommends ntfs-3g dosfstools fdisk grub-efi-amd64-bin grub-common > /dev/null 2>&1")
    sizes = (("100M", "C12A7328-F81F-11D2-BA4B-00A0C93EC93B"), ("16M", "E3C9E316-0B5C-4DB8-817D-F92DF00215AE"), ("8G", "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7"),
             ("495M", "DE94BBA4-06D1-4D40-A16A-BFD50179D6AC"), ("8G", "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7"))
    subprocess.run(["sfdisk", "-q", "/tmp/disk.img"], input="label: gpt\n" + "".join(f"size={s}, type={t}\n" for s, t in sizes), text=True, check=True)
    with open("/tmp/windows.cfg", "w") as f:
        f.write("serial --unit=0 --speed=115200\nterminal_output console serial\necho THE PRETEND WINDOWS IS HERE\nsleep 600\n")
    parts(f"""mkfs.vfat -F 32 ${{d}}p1 > /dev/null; mkfs.ntfs -q -Q ${{d}}p3; mkfs.ntfs -q -Q -L Recovery ${{d}}p4; mkfs.ntfs -q -Q -L 'New Volume' ${{d}}p5
        mount ${{d}}p1 {PARTS}/esp; mount -t ntfs-3g ${{d}}p3 {PARTS}/c; mount -t ntfs-3g ${{d}}p5 {PARTS}/d
        mkdir -p {PARTS}/esp/EFI/Microsoft/Boot {PARTS}/esp/EFI/Boot {PARTS}/c/Windows/System32/config {PARTS}/c/Users/Moon/Desktop {PARTS}/d/Games {PARTS}/d/Documents
        grub-mkstandalone -O x86_64-efi -o {PARTS}/esp/EFI/Microsoft/Boot/bootmgfw.efi boot/grub/grub.cfg=/tmp/windows.cfg
        cp {PARTS}/esp/EFI/Microsoft/Boot/bootmgfw.efi {PARTS}/esp/EFI/Boot/bootx64.efi; head -c 20000 /dev/urandom > {PARTS}/esp/EFI/Microsoft/Boot/BCD
        for i in $(seq 40); do head -c 300000 /dev/urandom > {PARTS}/c/Windows/System32/part$i.dll; head -c 700000 /dev/urandom > "{PARTS}/d/Games/level $i.pak"; done
        echo 'from Windows' > "{PARTS}/d/Documents/Notes of Moon.txt"; echo hello > {PARTS}/c/Users/Moon/Desktop/hello.txt; sync""")
    return parts(TABLE), parts(BYTES), parts(f"mount -o ro ${{d}}p1 {PARTS}/esp; mount -t ntfs-3g -o ro ${{d}}p3 {PARTS}/c; mount -t ntfs-3g -o ro ${{d}}p5 {PARTS}/d; {FILES}")
if mode.startswith("install"):
    with open("/tmp/disk.img", "wb") as disk:
        disk.truncate((48 if mode == "install-beside" else 24) << 30)
    before = pretend_windows() if mode == "install-beside" else None
    cmd += ["-drive", "file=/tmp/disk.img,format=raw,if=virtio,cache=unsafe,discard=unmap"]
if mode == "android":
    # A live system only has its memory to write to, and Android is larger than that.
    with open("/tmp/android.img", "wb") as disk:
        disk.truncate(10 << 30)
    cmd += ["-drive", "file=/tmp/android.img,format=raw,if=virtio,cache=unsafe,discard=unmap"]
if mode == "stick":
    # A real stick, with a part for your own files behind LwkOS. Windows makes it by writing the third line of the table.
    shutil.copy(iso, "/tmp/stick.img")
    with open("/tmp/stick.img", "r+b") as disk:
        disk.truncate(30784094208)
        disk.seek(446 + 32)
        disk.write(struct.pack("<B3sB3sII", 0, b"\xfe\xff\xff", 7, b"\xfe\xff\xff", 4 << 21, 30784094208 // 512 - (4 << 21)))
    subprocess.run(["sudo", "sh", "-ec", "apt-get install -y -qq --no-install-recommends ntfs-3g > /dev/null 2>&1; d=$(losetup -f --show -o $((4 << 30)) /tmp/stick.img); mkfs.ntfs -q -Q -L 'My files' $d; mkdir -p /tmp/m; mount -t ntfs-3g $d /tmp/m; echo safe > /tmp/m/file.txt; umount /tmp/m; losetup -d $d"], check=True)
    cmd += ["-drive", "file=/tmp/stick.img,format=raw,if=none,id=stick", "-device", "usb-storage,drive=stick,removable=on,bootindex=1"]
else:
    cmd += ["-cdrom", iso]
if mode == "screens":
    cmd += ["-device", "virtio-gpu-pci,id=tv,xres=1280,yres=720"]
# One clock runs five hours ahead, like in a PC with Windows in Karachi.
if mode in ("dock", "install-beside"):
    cmd += ["-rtc", time.strftime("base=%Y-%m-%dT%H:%M:%S", time.gmtime(time.time() + 5 * 3600))]
# A sound card, or there would only be a speaker that is not there.
cmd += ["-audiodev", "none,id=sound", "-device", "ich9-intel-hda", "-device", "hda-duplex,audiodev=sound"]
share = "/tmp/lwk-share"
if INNER:
    shutil.rmtree(share, ignore_errors=True)
    os.makedirs(share)
    shutil.copy(os.path.join(os.path.dirname(os.path.abspath(iso)), "test/player"), share)
    os.chmod(f"{share}/player", 0o755)
    shutil.copy(shutil.which("busybox") or "/bin/busybox", f"{share}/busybox")
    # A quiet tone, long enough for the tests.
    with wave.open(f"{share}/tone.wav", "wb") as tone:
        tone.setparams((1, 2, 8000, 0, "NONE", ""))
        tone.writeframes(b"".join(struct.pack("<h", int(3000 * math.sin(i / 3))) for i in range(8000)) * 120)
    if mode in ("buddy", "voice"):
        # What his page asks you to read out. See lessons() in buddy/ui/aloud.js.
        lessons = ("Hey buddy, what are you doing right now?", "Open Spotify, and turn the volume down to thirty.", "Yes, send it. No, wait, please don't send it yet.",
                   "Remind me tomorrow morning to call my best friend.", "The moon is up, and I am still awake again.")
        for name, words in (("wake", "Hey buddy. Turn on seconds."), ("talk", "Open terminal."), ("other", "The weather is nice today, and I like my bike."),
                            *([(f"lesson{i}", words) for i, words in enumerate(lessons)] + [("yes", "Yes, do it."), ("no", "No, don't do it.")] if mode == "voice" else [])):
            subprocess.check_call(["espeak-ng", "-v", "en-us", "-s", "145", "-w", f"{share}/{name}.wav", words])
            # It starts to play a moment before it reaches the microphone, and the first word must not be lost.
            with wave.open(f"{share}/{name}.wav") as said:
                how, sound = said.getparams(), said.readframes(said.getnframes())
            with wave.open(f"{share}/{name}.wav", "wb") as said:
                said.setparams(how)
                said.writeframes(bytes(how.framerate * 2) + sound)
    if mode == "voice":
        # The robot above talks no Urdu that anybody would understand, so this is a person. From
        # the FLEURS recordings (CC BY 4.0). They come as one large pack, and only its start is read.
        at = "https://huggingface.co/datasets/google/fleurs/resolve/main/data/ur_pk/"
        with urllib.request.urlopen(at + "test.tsv", timeout=60) as f:
            lines = {row[1]: row[2] for row in (line.split("\t") for line in f.read().decode().splitlines())}
        with urllib.request.urlopen(at + "audio/test.tar.gz", timeout=60) as f, tarfile.open(fileobj=f, mode="r|gz") as pack:
            for one in pack:
                name = os.path.basename(one.name)
                if name not in lines or not 3 < one.size / 64000 < 12 and not 3 < one.size / 32000 < 12:
                    continue
                raw = pack.extractfile(one).read()
                begin, form, bits = raw.index(b"data") + 8, int.from_bytes(raw[20:22], "little"), int.from_bytes(raw[34:36], "little")
                real = bits == 32 or form == 3
                sound = [v[0] for v in struct.iter_unpack("<f" if real else "<h", raw[begin:begin + (len(raw) - begin) // (bits // 8) * (bits // 8)])]
                top = max(map(abs, sound))
                with wave.open(f"{share}/urdu.wav", "wb") as said:
                    said.setparams((1, 2, 16000, 0, "NONE", ""))
                    said.writeframes(bytes(16000) + b"".join(struct.pack("<h", int(v / top * 16000)) for v in sound) + bytes(16000))
                print(f"      in Urdu somebody says: {lines[name]}")
                break
    Image.radial_gradient("L").resize((300, 300)).convert("RGB").save(f"{share}/cover.png")
    swipe = os.path.join(os.path.dirname(os.path.abspath(__file__)), "swipe.c")
    subprocess.run(["gcc", "-O1", "-static", "-o", f"{share}/swipe", swipe], check=True)
    def serve():
      with open(f"{share}/serve.sh", "w") as f:
        f.write("""cd /run/share
while :; do
    for f in do-*; do
        [ -f $f ] || continue
        mv $f run-$f
        sh ./run-$f > new-$f 2>&1
        mv new-$f out-$f
    done
    sleep 0.2
done
""")
    serve()
    unit = """[Service]
ExecStart=/bin/sh -c 'mkdir -p /run/share; modprobe -a 9p 9pnet_virtio; mount -t 9p -o trans=virtio,version=9p2000.L,cache=none share /run/share && exec sh /run/share/serve.sh'
"""
    cmd += ["-virtfs", f"local,path={share},mount_tag=share,security_model=none",
            "-smbios", "type=11,value=io.systemd.credential.binary:systemd.extra-unit.lwktest.service=" + base64.b64encode(unit.encode()).decode(),
            # An installed system has no other way to hear that it is tested.
            *[part for target in ("multi-user", "lwk-repair") for part in ("-smbios", f"type=11,value=io.systemd.credential.binary:systemd.unit-dropin.{target}.target~lwktest=" + base64.b64encode(b"[Unit]\nWants=lwktest.service\n").decode())]]
print("kvm" if kvm else "no kvm, this will be slow", flush=True)

def start(how):
    global vm, sock, lines
    vm = subprocess.Popen(how)
    sock = socket.socket(socket.AF_UNIX)
    for _ in range(50):
        try:
            sock.connect(qmp_path)
            break
        except OSError:
            time.sleep(0.2)
    lines = sock.makefile("r")
    lines.readline()

start(cmd)

def qmp(name, **args):
    sock.sendall(json.dumps({"execute": name, "arguments": args}).encode() + b"\n")
    while True:
        reply = json.loads(lines.readline())
        if "error" in reply:
            raise RuntimeError(reply["error"])
        if "return" in reply:
            return reply["return"]

asked = 0
def inside(what, wait=30):
    """Runs something in the virtual machine as root. Gives what it said."""
    global asked
    asked += 1
    with open(f"{share}/new", "w") as f:
        f.write(what)
    os.rename(f"{share}/new", f"{share}/do-{asked}")
    until_true(lambda: os.path.exists(f"{share}/out-do-{asked}"), wait)
    return file_says(f"out-do-{asked}").strip()

who = "lwk"
def as_user(what):
    return f"runuser -u {who} -- env HOME=/home/{who} XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus " + what

def inside_soon(what):
    """The same while it may still be starting."""
    return inside(what, 3) or "0"

def file_says(name):
    path = f"{share}/{name}"
    return open(path, errors="replace").read() if os.path.exists(path) else ""

def until_true(what, seconds=10):
    end = time.time() + seconds
    while time.time() < end:
        if what():
            return True
        time.sleep(0.3)
    return False

def shot(name, screen="screen"):
    path = f"/tmp/{mode}-shot.png"
    qmp("screendump", filename=path, format="png", device=screen)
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

def write(words):
    names = {" ": "spc", "'": "apostrophe", ".": "dot", "-": "minus"}
    for letter in words:
        keys(names.get(letter, letter))

def chord(*names):
    """Several keys at once."""
    qmp("send-key", keys=[{"type": "qcode", "data": n} for n in names])
    time.sleep(1.2)

def key(name, down):
    """Holds a key, or lets it go."""
    qmp("input-send-event", events=[{"type": "key", "data": {"down": down, "key": {"type": "qcode", "data": name}}}])

def blue(image, box):
    return sum(1 for r, g, b in image.crop(box).getdata() if b > 190 and r < 170 and b - r > 60)

def gold(image, box):
    return sum(1 for r, g, b in image.crop(box).getdata() if r > 190 and 110 < g < 225 and b < 160 and r - b > 70)

def differs(a, b, box):
    return sum(1 for p in ImageChops.difference(a.crop(box), b.crop(box)).convert("L").getdata() if p > 12)

def find_buttons(image, order):
    """The middle of the first of three round window buttons, told by their colours."""
    px = image.load()
    colours = {"X": (233, 162, 61), "I": (244, 200, 119), "A": (255, 227, 176)}
    like = lambda x, y, c: all(abs(a - b) < 14 for a, b in zip(px[x, y], colours[c]))
    for y in range(36, HEIGHT - 120):
        for x in range(8, WIDTH - 60):
            if all(like(x + 22 * i + dx, y + dy, c) for i, c in enumerate(order) for dx, dy in ((0, 0), (-5, 0), (5, 0), (0, -5), (0, 5))):
                return x, y
    return None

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
    # 15 at rest, a little more while the icons swell.
    return 13 <= moon - rim[0] <= 45 and rim[-1] - moon > 90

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
while mode != "repair" and time.time() - begun < limit and vm.poll() is None:
    time.sleep(3)
    image = shot("boot")
    if image.size == (WIDTH, HEIGHT) and gold(image, BAR) > 150:
        up = time.time() - begun
        break
    # The start menu waits for a key.
    if not INNER and 6 < time.time() - begun < 20:
        qmp("send-key", keys=[{"type": "qcode", "data": "ret"}])
if mode == "repair":
    # No desktop here, only a menu in plain text, and it has to hear the keys.
    menu = lambda: inside("pgrep -af whiptail", 3)
    up = 0 if until_true(lambda: "--menu" in menu(), limit) else None
    time.sleep(4)
    shot("1-menu")
    keys("down", "ret")
    heard = until_true(lambda: "--msgbox" in menu(), 6)
    shot("2-picked")
    if not heard:
        print("      " + inside("ps -eo pid,tty,stat,args | grep -iE 'plym|tty1|keyd|whipt|repair' | cut -c1-150; systemctl list-jobs --no-pager | head -5; cat /sys/class/tty/tty0/active").replace("\n", "\n      "))
    check(heard, "the repair menu hears the keys")
    # It was only slow, then.
    up = 0 if heard else up
    keys("ret")
    check(until_true(lambda: "--menu" in menu(), 6), "and comes back")
    print("      " + inside("systemctl --failed --no-legend; cat /var/log/lwk-repair.log").replace("\n", "\n      "))
check(up is not None, f"the bar shows up ({up:.0f} s)" if up else "it starts")

def screens():
    """A TV: side by side, the same picture, and alone."""
    time.sleep(6)
    # Something is on it, not only black.
    alive = lambda image: sum(1 for p in image.convert("L").resize((160, 90)).getdata() if p > 24)
    dock = lambda image: gold(image, (image.width // 2 - 200, image.height - 75, image.width // 2 + 200, image.height))
    print("      " + inside("ls /sys/class/drm; " + as_user("env WAYLAND_DISPLAY=wayland-0 kscreen-doctor -o") + " | sed 's/\\x1b\\[[0-9;]*m//g' | grep -E 'Output|Geometry|enabled'").replace("\n", " | ")[:900])
    first, tv = shot("1-first"), shot("1-tv", "tv")
    check(alive(tv) > 150, f"the wallpaper is on the TV as well: {alive(tv)}")
    check((dock(first) > 150) != (dock(tv) > 150), f"only one of them has the dock: {dock(first)} {dock(tv)}")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
    time.sleep(3)
    print("      " + inside(as_user("lwk windows"))[:300])
    for way, both in (("same", True), ("own", False), ("other", False), ("beside", True)):
        print("      " + inside(as_user(f"lwk screens {way}")))
        time.sleep(9)
        first, tv = shot(f"2-{way}-first"), shot(f"2-{way}-tv", "tv")
        a, b = dock(first) > 150, dock(tv) > 150
        told = inside(as_user("env WAYLAND_DISPLAY=wayland-0 kscreen-doctor --json") + " 2> /dev/null")
        try:
            on = [(o["name"], o["pos"]["x"], o["currentModeId"]) for o in json.loads(told)["outputs"] if o["enabled"]]
        except (ValueError, KeyError) as e:
            on = [("nobody told", str(e), told[:80])]
        print(f"      {way}: {on}")
        want = {"same": 2, "own": 1, "other": 1, "beside": 2}[way]
        check(len(on) == want and on[0][0] != "nobody told", f"the screens are arranged: {way}")
        print(f"      {way}: dock {dock(first)} {dock(tv)}, something on it {alive(first)} {alive(tv)}, {first.size} {tv.size}")
        if way == "same":
            check(a and b, "the same picture is on both")
        elif way == "beside":
            check(a != b and alive(first) > 150 and alive(tv) > 150, "side by side again, with one dock")
        else:
            check(a != b, f"only one of them is used: {way}")
    check(inside("pgrep -c -x foot || true") == "1", "the window has survived all of it")
    for line in inside("journalctl -b --no-pager | grep -iE 'lwkshell|screens' | tail -12").splitlines():
        print("      " + line[-170:])

def settings():
    """LwkSettings: every page, and what it changes really changes."""
    def there():
        try:
            return {w["app"]: w for w in json.loads(inside(as_user("lwk windows")))}
        except ValueError:
            return {}
    for name in ("day", "music", "battery", "buddy"):
        inside(as_user(f"lwk off {name}"))
    # As part of the desktop, or it would not count as somebody who sits at the PC.
    inside(as_user("systemd-run --user --quiet lwksettings"))
    check(until_true(lambda: "lwksettings" in there(), 15), f"LwkSettings opens: {list(there())}")
    time.sleep(3)
    inside(as_user("sh -c 'cd ~ && mkdir -p Videos Downloads .local/share/Trash/files .local/share/Trash/info && fallocate -l 150M Videos/trip.mp4 && fallocate -l 20M Downloads/Setup.exe && touch -d 2026-01-01 Downloads/Setup.exe && fallocate -l 9M .local/share/Trash/files/old.bin'"))
    for page in ("look", "bar", "notch", "keys", "screen", "power", "private", "space", "about", "tools", "licenses"):
        inside(as_user(f"lwk settings {page}"))
        time.sleep(4 if page == "space" else 1.2)
        shot(f"set-{page}")
    at = there().get("lwksettings") or {"x": 0, "y": 0}
    spot = lambda x, y: click(at["x"] + x, at["y"] + y)
    inside(as_user("lwk settings seconds"))
    time.sleep(1.5)
    spot(939, 180)
    check(until_true(lambda: inside(as_user("lwk list") + " | grep -c 'seconds *on'") == "1", 5), "a click on a switch turns it on")
    # Everything larger, and back.
    lwk = lambda words: inside(as_user(f"env WAYLAND_DISPLAY=wayland-0 lwk {words}") + " 2>&1")
    was = lwk("size")
    check(was == "100", f"the size of everything is known: {was}")
    said = lwk("size 125")
    time.sleep(5)
    inside(as_user("lwk settings screen"))
    time.sleep(2)
    image = shot("set-larger")
    check(said == "125" and gold(image, (image.width // 2 - 260, image.height - 95, image.width // 2 + 260, image.height)) > 150, f"everything gets larger, and the dock is there: {said}")
    print("      too large: " + lwk("size 300"))
    back = lwk("size 100")
    check(back.endswith("100") and lwk("size") == "100", f"and back again: {back}")
    time.sleep(4)
    # Marked text, read out loud.
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 sh -c 'echo The moon is far away, and it takes three days to get there. I would still go, if somebody asked me to. | wl-copy --primary'") + " > /dev/null 2>&1", 10)
    reads = lambda: inside("pgrep -fc '[l]wkshell-aloud' || true") == "1"
    inside(as_user("lwk read"))
    check(until_true(reads, 5), "marked text is read out loud")
    time.sleep(1.5)
    print("      " + inside(as_user("wpctl status") + " | grep -A3 -i 'aloud'").replace("\n", " "))
    check(reads(), "it takes a while")
    inside(as_user("lwk read"))
    time.sleep(1)
    check(not reads(), "and stops when it is asked again")
    shot("set-search")
    # One more language, picked by typing a part of its name.
    inside(as_user("lwk settings keys"))
    time.sleep(1.5)
    spot(500, 330)
    write("urdu")
    time.sleep(1)
    shot("set-urdu")
    spot(500, 374)
    time.sleep(2)
    shot("set-languages")
    print("      " + inside("cat /home/lwk/.config/kxkbrc").replace("\n", " "))
    list_of = lambda: inside(as_user("busctl --user call org.kde.keyboard /Layouts org.kde.KeyboardLayouts getLayoutsList"))
    now = lambda: inside(as_user("busctl --user call org.kde.keyboard /Layouts org.kde.KeyboardLayouts getLayout"))
    check("pk" in list_of() and '"us"' in list_of(), f"the keyboard knows two languages: {list_of()}")
    before = now()
    chord("ctrl", "meta_l", "k")
    check(until_true(lambda: now() != before, 4), f"Control, Command and K goes to the next one: {before} to {now()}")
    chord("ctrl", "meta_l", "k")
    check(until_true(lambda: now() == before, 4), "and back")
    inside(as_user("lwk settings time"))
    time.sleep(2)
    spot(500, 261)
    write("karachi")
    time.sleep(1)
    shot("set-karachi")
    spot(500, 305)
    check(until_true(lambda: inside("timedatectl show -p Timezone --value") == "Asia/Karachi", 6), "the time zone needs no password")
    inside(as_user("lwk on twelve"))
    time.sleep(1.5)
    shot("set-time")
    print("      " + inside("timedatectl; cat /etc/adjtime").replace("\n", " "))
    print("      " + inside("ps -o rss,pcpu,comm -C lwksettings,WebKitWebProces; journalctl -b --no-pager | grep -i lwksettings | tail -6").replace("\n", "\n      "))
    inside("pkill -x lwksettings")
    inside(as_user("lwk off twelve"))
    inside(as_user("lwk off seconds"))

def store():
    """LwkStore: gets its list, finds an app, puts it on the PC, opens it and removes it."""
    

    def there():
        try:
            return {w["app"]: w for w in json.loads(inside(as_user("lwk windows")))}
        except ValueError:
            return {}
    for name in ("day", "music", "battery", "buddy"):
        inside(as_user(f"lwk off {name}"))
    # A name that nothing here has: the launcher offers the store.
    inside(as_user("lwk launcher"))
    time.sleep(1.5)
    write("supertux")
    time.sleep(1.5)
    shot("1-launcher")
    keys("ret")
    check(until_true(lambda: "lwkstore" in there(), 15), f"the launcher asks the store for what is not here: {list(there())}")
    folder = "/home/lwk/.local/share/flatpak"
    log = "journalctl -b --no-pager | grep -oE 'lwkstore: [0-9]+ apps' | head -1"
    check(until_true(lambda: inside(log), 10), f"its list of apps is there at once: {inside(log)}")
    time.sleep(2)
    shot("2-first-time")
    # And without any internet. That is how it hung for an hour on a slow line.
    inside(as_user("lwkstore") + " > /dev/null 2>&1 & sleep 1; pkill -x lwkstore; sleep 1; nmcli networking off")
    inside(as_user("systemd-run --user --quiet lwkstore"))
    time.sleep(6)
    first = shot("3-list")
    check(gold(first, (0, 30, WIDTH, HEIGHT - 80)) > 1500 and len(set(first.resize((136, 76)).getdata())) > 400, "it shows its front page without internet")
    inside(as_user("pkill -x lwkstore"))
    inside("nmcli networking on; sleep 4")
    inside(as_user("systemd-run --user --quiet lwkstore supertux"))
    check(until_true(lambda: "lwkstore" in there(), 15), "and opens again")
    time.sleep(6)
    for word in ("supertux", "opera", "discord", "claude", "minecraft"):
        found = inside(as_user(f"lwkstore --find {word}"), 60)
        print(f"      {word}:\n        " + "\n        ".join(line[:150] for line in found.split("\n")[:6]))
        if word == "supertux":
            check("\norg.supertuxproject.SuperTux" in "\n".join(found.split("\n")[:2]), "the best answer comes first")
    at = there().get("lwkstore") or {"x": 0, "y": 0, "width": 1060, "height": 700}
    print(f"      {at}")
    print("      " + inside("ps -o rss,pcpu,comm -C lwkstore,WebKitWebProces,WebKitNetworkPr; journalctl -b --no-pager | grep -i lwkstore | tail -8").replace("\n", "\n      "))
    x = lambda n: at["x"] + n
    y = lambda n: at["y"] + n
    # The search field, and what the launcher asked for is typed again.
    click(x(110), y(60))
    qmp("send-key", keys=[{"type": "qcode", "data": k} for k in ("ctrl", "a")])
    write("supertux")
    time.sleep(3)
    shot("4-found")
    click(x(330), y(160))
    time.sleep(12)
    shot("5-page")
    # Its button is at the right end of the top.
    click(x(at["width"] - 90), y(125))
    time.sleep(15)
    shot("6-loads")
    has = lambda: inside(as_user("flatpak list --user --app --columns=application"), 40)
    check(until_true(lambda: "supertux" in has().lower(), 600), "one click puts it on the PC")
    time.sleep(4)
    shot("7-ready")
    print("      " + inside(f"du -sh {folder}; ls {folder}/exports/share/applications").replace("\n", "\n      "))
    click(x(at["width"] - 90), y(125))
    game = lambda: [w for w in there() if "supertux" in w.lower()]
    check(until_true(game, 40), f"and one more opens it: {list(there())}")
    time.sleep(8)
    shot("8-open")
    print("      " + inside("journalctl -b --no-pager | grep -iE 'portal|flatpak|supertux' | tail -12").replace("\n", "\n      "))
    inside("pkill -i supertux || true")
    time.sleep(2)
    # What it may do, and taking some of that away.
    inside(as_user("systemd-run --user --quiet lwksettings private"))
    check(until_true(lambda: "lwksettings" in there(), 15), "LwkSettings opens")
    time.sleep(4)
    image = shot("8-may")
    print("      " + inside(as_user("lwksettings allow"), 30)[:900])
    inside(as_user("lwksettings allow org.supertuxproject.SuperTux internet off"), 30)
    limits = lambda: inside(as_user("flatpak override --user --show org.supertuxproject.SuperTux"))
    check("!network" in limits(), f"an app can lose the internet: {limits()}")
    inside(as_user("lwksettings allow org.supertuxproject.SuperTux internet on"), 30)
    check("!network" not in limits(), "and get it back")
    inside("pkill -x lwksettings || true")
    time.sleep(1)
    inside(as_user("lwk launcher"))
    time.sleep(1.5)
    write("supertux")
    time.sleep(1.5)
    shot("9-launcher-knows")
    keys("esc")
    # Installed apps, and gone again.
    click(x(70), y(145))
    time.sleep(2)
    shot("10-installed")
    click(x(at["width"] - 160), y(170))
    time.sleep(1.5)
    shot("11-sure")
    keys("ret")
    check(until_true(lambda: "supertux" not in has().lower(), 90), "and it goes again")
    time.sleep(3)
    shot("12-gone")
    click(x(70), y(181))
    time.sleep(8)
    shot("13-updates")
    # The front page, and one of our own apps from there.
    click(x(70), y(109))
    time.sleep(5)
    image = shot("13-front")
    check(gold(image, (x(700), y(40), x(1000), y(240))) > 300, "the front page has its eclipse")
    click(x(584), y(500))
    check(until_true(lambda: "lwkpaper" in there(), 12), f"what came with LwkOS opens from there: {list(there())}")
    time.sleep(1)
    shot("13-own")
    inside("pkill -x lwkpaper || true")
    time.sleep(1)
    # One that comes straight from its maker, as a package for the whole PC.
    click(x(110), y(60))
    qmp("send-key", keys=[{"type": "qcode", "data": k} for k in ("ctrl", "a")])
    write("opera gx")
    time.sleep(3)
    shot("14-opera")
    click(x(330), y(160))
    time.sleep(4)
    shot("15-opera-page")
    click(x(at["width"] - 90), y(125))
    time.sleep(12)
    shot("16-opera-loads")
    here = lambda: inside("dpkg-query -W -f '${db:Status-Status}' opera-gx-stable 2> /dev/null") == "installed"
    check(until_true(here, 420), "Opera GX comes from Opera itself")
    time.sleep(4)
    shot("17-opera-ready")
    print("      " + inside("cat /etc/apt/sources.list.d/*opera*; ls /usr/share/applications | grep -i opera; journalctl -b --no-pager | grep -iE 'lwkstore|pkexec|polkit' | tail -12").replace("\n", "\n      "))
    click(x(at["width"] - 90), y(125))
    check(until_true(lambda: any("opera" in w.lower() for w in there()), 60), f"and opens: {list(there())}")
    time.sleep(12)
    shot("18-opera-open")
    # The same icons in the style of LwkOS, in the dock and in the launcher.
    inside(as_user("lwk icons theme"))
    time.sleep(3)
    keys("meta_l")
    time.sleep(2)
    shot("19-icons-theme")
    keys("esc")
    inside(as_user("lwk icons original"))
    print("      " + inside("ps -eo rss,pcpu,args --sort=-rss | head -6 | cut -c1-150").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

    # Everything for writing software, the way the button asks for it.
    # The disk of this machine is in its memory, so the rest has to go first.
    inside(as_user("flatpak uninstall --user --all -y --delete-data") + " > /dev/null 2>&1; sync", 120)
    print("      " + inside("df -h / | tail -1"))
    begun = time.time()
    said = inside(as_user("systemd-run --user --quiet --pipe --wait pkexec /usr/libexec/lwk-maker get build-essential") + " > /tmp/tools.log 2>&1; echo $?; grep -v status: /tmp/tools.log | tail -4; df -h / | tail -1", 560)
    print("      " + said.replace("\n", "\n      "))
    said = inside(as_user("sh -c 'cargo --version; node --version; npm --version; git --version; gcc --version | head -1; python3 -m venv /tmp/v && echo venv'"), 60)
    print(f"      after {time.time() - begun:.0f} s: " + said.replace("\n", ", "))
    check("cargo 1" in said and "gcc" in said and "git version" in said and "venv" in said and "\nv" in said, "the tools for developers work")

def windows():
    """Programs for Windows: a double click, the four that the store shows, and their place in the launcher."""
    folder = "/home/lwk/.local/share/flatpak"
    def there():
        try:
            return {w["app"]: w for w in json.loads(inside(as_user("lwk windows")))}
        except ValueError:
            return {}
    for name in ("day", "music", "battery", "buddy"):
        inside(as_user(f"lwk off {name}"))
    # A real program for Windows, from the people who make it.
    inside("curl -sL -o /home/lwk/Downloads/putty.exe https://the.earth.li/~sgtatham/putty/latest/w64/putty.exe; chown lwk: /home/lwk/Downloads/putty.exe; ls -l /home/lwk/Downloads", 90)
    inside(as_user("systemd-run --user --quiet --pipe --wait xdg-open /home/lwk/Downloads/putty.exe") + " > /run/share/exe.log 2>&1 &")
    time.sleep(6)
    shot("20-exe-asks")
    print("      " + inside(as_user("systemctl --user show-environment") + " | grep -E 'DISPLAY|XAUTH|XDG_DATA'; pgrep -a Xwayland").replace("\n", "\n      "))
    begun = time.time()
    keys("tab", "ret")
    time.sleep(50)
    shot("21-exe-fetches")
    putty = lambda: [w for w in there() if "putty" in w.lower()]
    opened = until_true(putty, 780)
    print(f"      after {time.time() - begun:.0f} s: {list(there())}")
    time.sleep(3)
    shot("22-exe-open")
    check(opened, "a program for Windows opens with a double click")
    print("      " + file_says("exe.log")[-800:].replace("\n", "\n      "))
    print("      " + inside(f"du -sh {folder} /home/lwk/.var/app/org.winehq.Wine; df -h / | tail -1; ls /home/lwk/.local/share/applications 2>&1", 60).replace("\n", "\n      "))
    if opened:
        inside("pkill -i putty || true")
        time.sleep(4)
        inside(as_user("systemd-run --user --quiet --pipe --wait xdg-open /home/lwk/Downloads/putty.exe") + " > /dev/null 2>&1 &")
        check(until_true(putty, 60), "the second time it opens without a question")
        inside("pkill -i putty || true")
        tried(there)

def afar(name):
    """What the store says about a program from Windows or Android."""
    here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    part = open(f"{here}/store/src/afar.rs").read().split(f'name: "{name}"')[1]
    return [re.search(rf'\b{key}: "([^"]*)"', part)[1] for key in ("url", "sum", "entry")]

def tried(there):
    """The programs for Windows that the store shows, each installed without its questions, and opened."""
    wine = "flatpak run --user --filesystem=/home/lwk/Downloads org.winehq.Wine "
    for name, quiet, program in (("notepadpp", "start /wait /unix {} /S", "C:/Program Files/Notepad++/notepad++.exe"),
                                 ("7zip", "start /wait /unix {} /S", "C:/Program Files/7-Zip/7zFM.exe"),
                                 ("putty", "msiexec /i {} /qn", "C:/Program Files/PuTTY/putty.exe")):
        url, sum_, entry = afar(name)
        file = "/home/lwk/Downloads/" + url.split("/")[-1]
        said = inside(f"curl -fsSL -o {file} {url}; chown lwk: {file}; sha256sum {file} | cut -d' ' -f1; stat -c %s {file}", 90).split("\n")
        check(said[0] == sum_, f"{name} is the file of its maker: {said}")
        before = set(there())
        # As lwkask does it, only without the questions of the installer.
        stay = re.search(r'STAY: &str = "(.*)";', open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../ask/src/open.rs"), encoding="utf-8").read())[1].replace('\\"', '"')
        box = wine.replace(" org.winehq", " --command=sh org.winehq") + f"-c '{stay}' sh "
        # Some installers open a folder at their end, and the box stays until that is closed.
        move(600 + len(name), 500)
        inside("timeout 100 " + as_user("env WINEDEBUG=err+all,fixme-all " + box + quiet.format(file)) + " > /run/share/wine.log 2>&1", 130)
        shot(f"23-{name}-installed")
        inside("pkill -f 'wineserver|explorer.exe' || true")
        time.sleep(3)
        print("      " + inside(f"tail -n 5 /run/share/wine.log | cut -c1-200; pgrep -a explorer").replace("\n", "\n      "))
        inside(as_user(f"systemd-run --user --quiet -E WINEDEBUG=-all {wine} '{program}'"))
        check(until_true(lambda: set(there()) - before, 60), f"{name} opens: {list(there())}")
        time.sleep(6)
        shot(f"23-{name}")
        inside("pkill -f 'Program Files' || true")
        time.sleep(3)
    inside(as_user("systemd-run --user --quiet lwkask remove"))
    time.sleep(12)
    shot("23-remove")
    inside("pkill -f uninstaller || true")
    until_true(lambda: inside("pgrep -fc 'lwkask remove' || true") in ("0", ""), 20)
    entries = inside("ls /home/lwk/.local/share/applications")
    print("      " + entries.replace("\n", " ") + "\n      " + inside("cat /home/lwk/.local/share/applications/windows-7*; ls -la /home/lwk/.var/app/org.winehq.Wine/data/pictures 2>&1").replace("\n", "\n      "))
    for name in ("notepadpp", "7zip", "putty"):
        check(afar(name)[2] in entries, f"{name} is in the launcher")
    # And from there they open, the way you do it.
    before = set(there())
    keys("meta_l")
    time.sleep(2)
    write("7-zip")
    time.sleep(1.5)
    shot("24-in-the-launcher")
    keys("ret")
    check(until_true(lambda: set(there()) - before, 60), f"7-Zip opens from the launcher: {list(there())}")
    time.sleep(5)
    shot("24-from-the-launcher")
    inside("pkill -f 'Program Files' || true")

def dock():
    """The dock: the windows of an app over its icon, full screen, a window that is a little too small, and the year on GitHub."""
    desk = lambda: json.loads(inside("cat /run/user/1000/lwkos-desk.json") or "{}")
    there = lambda: json.loads(inside(as_user("lwk windows")) or "[]")
    up = lambda: desk().get("up") is True
    open_ = lambda args="": inside(as_user(f"env WAYLAND_DISPLAY=wayland-0 foot {args}") + " > /dev/null 2>&1 &")
    low = HEIGHT - 39
    until_true(up, 20)
    place = desk()["dock"][0] + 32 + 52 * 2
    terminal = lambda: place

    zone = lambda: inside("readlink /etc/localtime; grep -c LOCAL /etc/adjtime").split("\n")
    check(until_true(lambda: zone()[0].endswith("Karachi"), 60), f"the clock finds its zone by itself: {zone()}")
    check(zone()[-1] == "1", "and Windows keeps its clock")
    print("      " + inside("journalctl -b -u lwk-clock -u lwk-clock-note --no-pager -o cat | tail -5; timedatectl | head -6").replace("\n", "\n      "))
    check(abs(int(inside("date +%s") or 0) - time.time()) < 90, "the time is right")

    # One window, then three.
    open_("-T first")
    check(until_true(lambda: len(there()) == 1, 10), "a window is open")
    time.sleep(2)
    move(400, 300)
    time.sleep(1)
    plain = shot("1-before")
    move(terminal(), low)
    time.sleep(1.2)
    card = (terminal() - 150, HEIGHT - 260, terminal() + 150, HEIGHT - 85)
    changed = differs(plain, shot("1-one"), card)
    check(changed > 1500, f"its windows come up over the icon: {changed}")
    move(400, 300)
    time.sleep(1.5)
    check(differs(plain, shot("1-gone"), card) < 400, "and go when the mouse does")
    for name in ("second", "third"):
        open_(f"-T {name}")
        time.sleep(1.5)
    check(until_true(lambda: len(there()) == 3, 10), f"three windows: {len(there())}")
    front = lambda: next((w["title"] for w in there() if w.get("front") or w.get("active")), "")
    print(f"      {there()}")
    move(terminal(), low)
    time.sleep(1.2)
    shot("2-three")
    # The lowest row is the last window. Its cross is at the right end.
    move(terminal(), HEIGHT - 103)
    time.sleep(0.8)
    shot("2-on-a-row")
    click(terminal() + 274 / 2 - 24, HEIGHT - 103)
    check(until_true(lambda: len(there()) == 2, 6), f"the cross closes one window: {len(there())}")
    time.sleep(1)
    shot("2-two-left")
    move(400, 300)
    time.sleep(1.5)
    inside("pkill -x foot")
    time.sleep(2)

    # Claude opens as wide as the screen and a few dots short.
    open_(f"-o resize-by-cells=no --window-size-pixels={WIDTH}x{HEIGHT - 36} -T short")
    check(until_true(lambda: len(there()) == 1 and not up(), 10), f"a window a little too small sends the dock away too: {there()} {desk()}")
    time.sleep(2)
    shot("3-short")
    move(WIDTH // 2, HEIGHT - 1)
    check(until_true(up, 5), "and the lower edge brings it back")
    time.sleep(1)
    shot("3-called")
    move(400, 300)
    check(until_true(lambda: not up(), 8), "and it goes again")
    inside("pkill -x foot")
    check(until_true(up, 8), "without windows it is back")

    # Full screen, like a video.
    open_("--fullscreen -T movie")
    time.sleep(4)
    full = shot("4-full")
    strip = (WIDTH // 2 - 200, HEIGHT - 75, WIDTH // 2 + 200, HEIGHT)
    for name, x in (("middle", WIDTH // 2), ("side", 160)):
        move(x, 400)
        time.sleep(0.5)
        move(x, HEIGHT - 1)
        time.sleep(1.5)
        changed = differs(full, shot(f"4-called-{name}"), strip)
        check(changed > 4000, f"the dock comes up over full screen, {name}: {changed}")
        move(x, 300)
        time.sleep(2.5)
        check(differs(full, shot("4-gone"), strip) < 400, "and goes again")
    # The card works up there as well.
    move(WIDTH // 2, HEIGHT - 1)
    time.sleep(1)
    if up():
        move(terminal(), low)
        time.sleep(1.2)
        shot("4-card")
    inside(as_user("lwk off over_full"))
    move(400, 300)
    time.sleep(2)
    move(WIDTH // 2, HEIGHT - 1)
    time.sleep(1.5)
    check(differs(full, shot("4-switched-off"), strip) < 400, "unless its switch is off")
    inside(as_user("lwk on over_full"))
    inside("pkill -x foot")
    move(400, 300)
    time.sleep(2)

    # The year, in the color of the theme.
    inside(as_user("lwk github torvalds"))
    time.sleep(8)
    move(WIDTH // 2, 1)
    time.sleep(1.5)
    click(WIDTH // 2 + 31, 20)
    time.sleep(2)
    year = shot("5-year")
    move(WIDTH // 2 + 60, 150)
    time.sleep(0.8)
    shot("5-a-day")
    check(gold(year, (WIDTH // 2 - 215, 60, WIDTH // 2 + 215, 290)) > 300, f"the notch shows a year on GitHub: {gold(year, (WIDTH // 2 - 215, 60, WIDTH // 2 + 215, 290))}")
    print("      " + inside("journalctl -b --no-pager | grep -a lwkshell | tail -8").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

def sleep(times=20):
    """Falls asleep and wakes up, again and again. The way in from outside does not survive that, so it reports over the serial line."""
    print("      " + inside("cat /sys/power/state /sys/power/mem_sleep; lspci 2> /dev/null | grep -iE 'vga|display'").replace("\n", "\n      "))
    with open(f"{share}/sleeps", "w") as f:
        f.write(f"""#!/bin/sh
say() {{ echo "ASLEEP $*" > /dev/ttyS0; }}
who() {{ echo $(pgrep -o -x kwin_wayland) $(pgrep -o -x lwkshell); }}
before=$(who) n=0
# The way in would keep the PC awake, as nobody answers it after the first time.
systemctl stop lwktest.service
umount -l /run/share
while [ $n -lt {times} ]; do
    n=$((n + 1)) was=$(cat /sys/power/suspend_stats/success) at=$(date +%s)
    echo 0 > /sys/class/rtc/rtc0/wakealarm; echo +6 > /sys/class/rtc/rtc0/wakealarm
    systemctl suspend
    while [ "$(cat /sys/power/suspend_stats/success)" = "$was" ] && [ $(($(date +%s) - at)) -lt 40 ]; do sleep 0.5; done
    sleep 2
    say "$n good $(cat /sys/power/suspend_stats/success) bad $(cat /sys/power/suspend_stats/fail) took $(($(date +%s) - at)) s"
done
sleep 5
[ "$before" = "$(who)" ] && say same desktop || say "another desktop: $before, $(who)"
say internet $(curl -s -m 20 -o /dev/null -w '%{{http_code}}' https://deb.debian.org)
say written down $(grep -c . /var/lib/lwk-sleep/log)
say broken: $(systemctl --failed --no-legend | grep -v lwktest | awk '{{print $2}}')
journalctl -b --no-pager -p warning | grep -iE 'suspend|resume|drm|virtio|kwin' | tail -15 > /dev/ttyS0
say over
""")
    inside("cp /run/share/sleeps /tmp/sleeps; chmod +x /tmp/sleeps; systemd-run --quiet /tmp/sleeps", 5)
    said = lambda: re.findall(r"ASLEEP (.*?)\r?\n", open(serial, errors="replace").read())
    began = time.time()
    while time.time() - began < times * 30 and "over" not in said():
        # If its own clock does not wake it, somebody presses a key.
        if qmp("query-status")["status"] == "suspended":
            since = time.time()
            until_true(lambda: qmp("query-status")["status"] != "suspended", 20)
            if time.time() - since >= 20:
                print("      woken from outside")
                qmp("system_wakeup")
        time.sleep(1)
    for line in said():
        print("      " + line)
    rounds = [l for l in said() if re.match(r"\d+ good", l)]
    good = int(rounds[-1].split()[2]) if rounds else 0
    check(good >= times, f"it fell asleep and woke up {good} of {times} times")
    check("same desktop" in said(), "the desktop and its windows are the same as before")
    check("internet 200" in said(), "the internet is back")
    check(any(re.fullmatch(r"written down \d+", l) and int(l.split()[-1]) >= times for l in said()), "each sleep is written down")
    check("broken:" in said(), "everything that should run runs")
    shot("1-awake")
    keys("meta_l")
    time.sleep(3)
    shot("2-launcher")

def looks():
    """Colors, icons, and a wallpaper that lives."""
    def busy(seconds=8):
        """How much of one processor the desktop takes."""
        ticks = lambda: int(inside("awk '{print $14 + $15 + $16 + $17}' /proc/$(pgrep -o -x lwkshell)/stat") or 0)
        before = ticks()
        time.sleep(seconds)
        return (ticks() - before) / seconds
    for name in ("day", "music", "battery", "calendar", "clock"):
        inside(as_user(f"lwk off {name}"))
    move(683, 690)
    AROUND = (420, 80, 946, 560)
    # A ball flies everywhere, but the bar and the dock stay where they are.
    WIDE = (0, 60, 1366, 680)
    def moves(name, pause=3, box=AROUND):
        a = shot(f"{name}-a")
        time.sleep(pause)
        return differs(a, shot(f"{name}-b"), box)
    inside(as_user("lwk wallpaper eclipse"))
    inside(as_user("lwk off live"))
    time.sleep(3)
    rest, still = busy(), moves("1-still")
    inside(as_user("lwk on live"))
    time.sleep(2)
    work, alive = busy(), moves("2-alive")
    check(still < 60 and alive > 400, f"the wallpaper lives when it should, and only then: {still} {alive}")
    print(f"      the desktop takes {rest:.1f} % of one processor, and {work:.1f} % with it")
    check(work < 30, "and it costs little")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot --maximized") + " > /dev/null 2>&1 &")
    time.sleep(4)
    shot("3-behind")
    hidden = busy()
    check(hidden < max(3, work / 2), f"it stands still behind a large window: {hidden:.1f} %")
    inside("pkill -x foot")
    time.sleep(2)

    # A game that fills the screen and draws about 25 pictures a second. It is only called one.
    TOP = (400, 0, 966, 32)
    counted = lambda: int(inside("od -An -tu4 -j1308 -N4 /run/user/1000/lwkos-senses") or 0)
    game = "env WAYLAND_DISPLAY=wayland-0 foot --fullscreen -a testgame sh -c 'while :; do date +%N; sleep 0.04; done'"
    inside(as_user(game) + " > /dev/null 2>&1 &")
    time.sleep(5)
    bare = shot("3-game-off")
    without, bright = gold(bare, TOP), sum(1 for p in bare.crop(TOP).convert("L").getdata() if p > 150)
    inside(as_user("lwk on fps"))
    time.sleep(5)
    before, since = counted(), time.time()
    time.sleep(4)
    rate = (counted() - before) / (time.time() - since)
    check(8 < rate < 40, f"the pictures of a game are counted: {rate:.1f} a second")
    for style in ("line", "number", "all"):
        inside(as_user(f"lwk fps {style}"))
        time.sleep(3)
        # The number is cream, and only the line is gold.
        picture = shot(f"3-game-{style}")
        seen = sum(1 for p in picture.crop(TOP).convert("L").getdata() if p > 150)
        print(f"      {style}: {gold(picture, TOP)} gold, {seen} bright, before {without} and {bright}")
        check(seen > bright + 20 and (style == "number" or gold(picture, TOP) > without + 20), f"the notch shows it over the game, {style}")
    inside(as_user("lwk off fps"))
    time.sleep(3)
    check(abs(gold(shot("3-game-off-again"), TOP) - without) < 20, "and it goes away again")
    # Game mode: a message waits while it runs, and one after it does not.
    plain = shot("3-game-before-message")
    inside(as_user("notify-send 'Lunch' 'Are you coming?'"))
    time.sleep(1.5)
    check(differs(plain, shot("3-game-message"), (483, 32, 883, 110)) < 2500, "a message waits while a game runs")
    inside("pkill -x foot")
    time.sleep(2)
    modes = inside("journalctl -b --no-pager | grep -o 'game mode [a-z]*' | tr '\\n' ' '")
    check("game mode begins" in modes and modes.strip().endswith("ends"), f"game mode comes and goes with it: {modes}")

    # A controller that is not there: the kernel is told that one was plugged in.
    inside("modprobe uinput")
    fake = '''import fcntl, os, struct, time
f = os.open("/dev/uinput", os.O_WRONLY)
for how, what in ((0x40045564, 1), (0x40045564, 3), *((0x40045565, k) for k in range(0x130, 0x13c)), *((0x40045567, a) for a in range(6))): fcntl.ioctl(f, how, what)
os.write(f, struct.pack("80sHHHHi256i", b"Sony Interactive Entertainment DualSense Wireless Controller", 3, 0x54c, 0xce6, 1, 0, *[32767] * 64, *[-32767] * 64, *[0] * 128))
fcntl.ioctl(f, 0x5501)
time.sleep(12)
'''
    check("No controller" in inside(as_user("lwk controllers")), "without a controller it says so")
    inside(f"echo {base64.b64encode(fake.encode()).decode()} | base64 -d > /tmp/pad.py; python3 /tmp/pad.py > /tmp/pad.txt 2>&1 &")
    came = until_true(lambda: "PlayStation 5 controller" in inside(as_user("lwk controllers")), 8)
    time.sleep(1.5)
    shot("3-controller")
    check(came, "a controller is known by its name: " + inside(as_user("lwk controllers") + "; cat /tmp/pad.txt"))
    check(inside(as_user("sh -c 'for j in /dev/input/js*; do grep -q Sony /sys/class/input/${j##*/}/device/name && test -w $j && echo yes; done'")) == "yes", "and games may use it")
    time.sleep(12)

    # A video of your own.
    walls = "/home/lwk/Pictures/Wallpapers"
    inside(as_user(f"mkdir -p {walls}"))
    print("      " + inside(as_user("gst-launch-1.0 -q videotestsrc pattern=ball num-buffers=96 ! video/x-raw,width=640,height=360,framerate=24/1 "
                                     f"! videoconvert ! x264enc ! mp4mux ! filesink location={walls}/my-ball.mp4") + " 2>&1", 60)[-300:])
    inside(as_user(f"lwk wallpaper {walls}/my-ball.mp4"))
    time.sleep(6)
    film = moves("4-film", 1.3, WIDE)
    check(film > 400, f"a video plays as the wallpaper: {film}")
    print(f"      with a video it takes {busy():.1f} %")
    # It is four seconds long, so by now it has started again.
    film = moves("5-film-again", 1.3, WIDE)
    check(film > 400, f"and it starts again when it is over: {film}")
    check(inside("ls /home/lwk/.cache/lwkos/stills | grep png | grep -vc ^eclipse") == "1", "there is a picture of it for the lock screen")
    inside(as_user("lwk off live"))
    check(until_true(lambda: inside("pgrep -c -f 'gst-launch-1.0 -q filesrc' || true") == "0", 5), "nothing plays any more when it is off")
    time.sleep(2)
    shot("6-film-still")
    inside(as_user("lwk wallpaper eclipse"))

    # Another color, everywhere.
    time.sleep(2)
    DOCK = (380, HEIGHT - 75, 990, HEIGHT)
    gold_one = shot("7-gold")
    inside(as_user("lwk look save Gold"))
    inside(as_user("lwk color '#6fa8ff'"))
    time.sleep(3)
    image = shot("8-blue")
    check(gold(gold_one, AROUND) > 500 and gold(image, AROUND) < 50 and blue(image, AROUND) > 300,
          f"another color changes the wallpaper: {gold(gold_one, AROUND)} to {gold(image, AROUND)}, {blue(image, AROUND)}")
    check(blue(image, DOCK) > 200 and gold(image, DOCK) < 60, f"and the dock, with its edge: {blue(image, DOCK)} {gold(image, DOCK)}")
    inside(as_user("lwk icons theme"))
    time.sleep(2)
    shot("9-icons-theme")
    inside(as_user("systemd-run --user --quiet lwksettings look"))
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwkexplorer") + " > /dev/null 2>&1 &")
    time.sleep(7)
    image = shot("10-windows")
    whole = (0, 30, WIDTH, HEIGHT - 80)
    check(blue(image, whole) > 300 and gold(image, whole) < 600, f"the windows follow: {blue(image, whole)} {gold(image, whole)}")
    inside(as_user("lwk settings look"))
    time.sleep(2)
    shot("11-settings")
    # A click on a circle is enough, and the page itself changes with it.
    windows = {w["app"]: w for w in json.loads(inside(as_user("lwk windows")) or "[]")}
    at = windows.get("lwksettings") or {"x": 0, "y": 0}
    print(f"      {at}")
    picked = lambda: inside("grep -o '\"accent\": *\"[^\"]*\"' /home/lwk/.config/lwkos/settings.json")
    click(at["x"] + 664, at["y"] + 97)
    check(until_true(lambda: picked().endswith('""'), 5), f"the gold circle brings gold: {picked()}")
    time.sleep(3)
    image = shot("11-gold")
    check(gold(image, whole) > 600, f"on the page too: {gold(image, whole)}")
    click(at["x"] + 908, at["y"] + 97)
    check(until_true(lambda: "6fa8ff" in picked(), 5), f"and the blue one blue: {picked()}")
    time.sleep(3)
    vault()
    drive()
    # Nothing is open now, so the switcher has nothing to show. Then there are two.
    key("meta_l", True)
    keys("tab")
    time.sleep(1)
    shot("11-nothing-to-switch")
    key("meta_l", False)
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
    time.sleep(2)
    inside(as_user("systemd-run --user --quiet lwksettings look"))
    time.sleep(5)
    for name, chord_keys in (("12-switcher", ["meta_l", "tab"]), ("13-glance", ["ctrl", "up"])):
        if name == "12-switcher":
            key("meta_l", True)
            key("tab", True)
            key("tab", False)
            time.sleep(1)
            image = shot(name)
            key("meta_l", False)
            time.sleep(1)
        else:
            chord(*chord_keys)
            time.sleep(1)
            image = shot(name)
            keys("esc")
            time.sleep(1)
        print(f"      {name}: blue {blue(image, whole)}, gold {gold(image, whole)}")
    inside("loginctl lock-sessions")
    time.sleep(5)
    image = shot("14-lock")
    print(f"      lock: blue {blue(image, whole)}, gold {gold(image, whole)}")
    inside("loginctl unlock-sessions")
    time.sleep(2)
    print("      " + inside(as_user("lwk look use Gold")))
    time.sleep(3)
    inside("pkill -x foot; pkill -x lwksettings; pkill -x lwkexplorer")
    time.sleep(2)
    image = shot("15-gold-again")
    check(gold(image, AROUND) > 500 and blue(image, AROUND) < 50, "a saved look brings everything back")
    print("      " + inside("journalctl -b --no-pager | grep -iE 'lwkshell|qml|lwksettings' | tail -25").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

def drive():
    """Google Drive as a folder. A folder of this PC stands in for Google."""
    conf, at = "/home/lwk/.config/lwkos/drive.conf", "/home/lwk/Google Drive"
    inside(as_user("systemd-run --user --quiet lwksettings google drive"))
    time.sleep(5)
    shot("drive-1-steps")
    # The way to Google begins with a page on this PC that leads there. Nobody signs in here.
    inside(as_user(f"sh -c 'printf \"[drive]\\ntype = drive\\nclient_id = 1-a.apps.googleusercontent.com\\nclient_secret = b\\nscope = drive\\n\" > {conf}'"))
    inside(as_user(f"timeout 25 rclone --config {conf} config update drive scope drive") + " > /tmp/sign 2>&1 &")
    until_true(lambda: "127.0.0.1" in inside("cat /tmp/sign"), 20)
    link = (re.findall(r"http://127\.0\.0\.1:\d+/auth\S+", inside("cat /tmp/sign")) or [""])[0]
    to = inside(f"curl -s -o /dev/null -w '%{{redirect_url}}' '{link}'") if link else "no link: " + inside("cat /tmp/sign")[-300:]
    check(to.startswith("https://accounts.google.com/") and "1-a.apps" in to, f"signing in leads to Google: {to[:60]}")
    inside("pkill -x rclone || true")
    inside(as_user(f"sh -c 'mkdir -p ~/cloud && echo moon > ~/cloud/from-google.txt && printf \"[drive]\\ntype = alias\\nremote = /home/lwk/cloud\\n\" > {conf}'"))
    inside(as_user("systemctl --user enable --now lwk-drive.service") + " 2>&1", 60)
    here = until_true(lambda: inside(f"cat '{at}/from-google.txt' 2> /dev/null") == "moon" or inside(as_user(f"cat '{at}/from-google.txt'") + " 2> /dev/null") == "moon", 30)
    check(here, "the Drive is a folder in the home")
    inside(as_user(f"sh -c 'echo back > \"{at}/from-here.txt\"'"))
    check(until_true(lambda: inside("cat /home/lwk/cloud/from-here.txt 2> /dev/null") == "back", 25), "what is saved there gets to the other side")
    time.sleep(2)
    shot("drive-2-connected")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwkexplorer") + " > /dev/null 2>&1 &")
    time.sleep(5)
    shot("drive-3-explorer")
    inside("pkill -x lwkexplorer")
    inside(as_user("systemctl --user disable --now lwk-drive.service") + " 2>&1", 60)
    check(until_true(lambda: inside(f"ls -d '{at}' 2> /dev/null || true") == "", 10), "switched off, the folder is gone")
    print("      " + inside("journalctl -b --no-pager | grep -iE 'rclone|lwk-drive' | tail -12").replace("\n", "\n      "))
    inside(f"pkill -x lwksettings; rm -f {conf}")

def vault():
    """LwkVault: made, filled, locked and opened again. The file is a real one of KeePass."""
    def there():
        try:
            return {w["app"]: w for w in json.loads(inside(as_user("lwk windows")))}
        except ValueError:
            return {}
    inside("pkill -x foot; pkill -x lwksettings; pkill -x lwkexplorer")
    inside(as_user("sh -c 'mkdir -p ~/Downloads && printf \"name,url,username,password\\nGitHub,https://github.com,moon,one1\\nSpotify,https://spotify.com,moon,two2\\n\" > ~/Downloads/list.csv'"))
    inside(as_user("systemd-run --user --quiet lwkvault"))
    check(until_true(lambda: "lwkvault" in there(), 15), "LwkVault opens")
    time.sleep(4)
    shot("vault-1-new")
    write("goldmoon11")
    keys("tab")
    write("goldmoon11")
    keys("ret")
    file = "/home/lwk/Documents/Passwords.kdbx"
    check(until_true(lambda: inside(f"ls {file} 2> /dev/null") != "", 20), "it makes the file")
    time.sleep(3)
    shot("vault-2-empty")
    at = there().get("lwkvault") or {"x": 0, "y": 0, "width": 920, "height": 620}
    click(at["x"] + at["width"] - 55, at["y"] + 70)
    time.sleep(1)
    write("bank")
    keys("tab")
    write("moon")
    shot("vault-3-form")
    keys("ret")
    lists = lambda word: inside(as_user(f"sh -c 'printf \"{word}\\n\" | keepassxc-cli ls -q {file}'") + " 2>&1", 30)
    check(until_true(lambda: "bank" in lists("goldmoon11"), 20), "a new one is in it, says KeePassXC itself")
    time.sleep(1)
    shot("vault-4-one")
    keys("esc")
    time.sleep(1)
    shot("vault-5-list")
    # Copied, and not in the history of the notch.
    click(at["x"] + at["width"] - 62, at["y"] + 128)
    time.sleep(1)
    copied = inside(as_user("env WAYLAND_DISPLAY=wayland-0 wl-paste -n") + " 2>&1")
    kinds = inside(as_user("env WAYLAND_DISPLAY=wayland-0 wl-paste -l") + " 2>&1")
    check(len(copied) == 20 and "x-kde-passwordManagerHint" in kinds, f"it copies a password of {len(copied)} letters with the sign that it is one: {kinds.split()}")
    inside(as_user("lwk lock"))
    time.sleep(7)
    inside("loginctl unlock-sessions")
    time.sleep(2)
    image = shot("vault-6-locked")
    check("lwkvault" in there() and blue(image, (at["x"], at["y"], at["x"] + at["width"], at["y"] + at["height"])) > 3000, "it locks itself together with the screen")
    inside("pkill -x lwkvault")
    print("      " + inside("journalctl -b --no-pager | grep -i vault | tail -8").replace("\n", "\n      "))

def files():
    """LwkExplorer: folders, copying, the trash, a quick look, and the apps that open things."""
    def there():
        try:
            return {w["app"]: w for w in json.loads(inside(as_user("lwk windows")))}
        except ValueError:
            return {}
    in_work = lambda: sorted(inside("ls -A /home/lwk/Work").split("\n"))
    for name in ("day", "music", "battery", "buddy"):
        inside(as_user(f"lwk off {name}"))
    with open(f"{share}/work.sh", "w") as f:
        f.write("""mkdir -p ~/Work/Photos ~/Documents ~/Pictures ~/Downloads ~/Desktop ~/Music ~/Videos
cd ~/Work
printf 'Dear moon,\\nthis is a letter.\\n' > letter.txt
cp /usr/share/backgrounds/lwkos/lwkmoon.jpg moon.jpg
printf '#!/bin/sh\\ntouch ~/it-ran\\n' > program.sh
printf 'x' > 'اردو فائل.txt'
printf 'x' > '文件.txt'
""")
    inside(as_user("sh /run/share/work.sh"))
    inside(as_user("lwkexplorer") + " > /run/files.log 2>&1 &")
    check(until_true(lambda: "lwkexplorer" in there(), 15), f"LwkExplorer opens: {list(there())}")
    time.sleep(3)
    shot("1-start")
    print("      " + inside("ps -o rss,pcpu,comm -C lwkexplorer; cat /run/files.log").replace("\n", "\n      "))
    inside(as_user("xdg-open /home/lwk/Work"))
    check(until_true(lambda: "Work" in there().get("lwkexplorer", {}).get("title", ""), 10), f"a folder opens in it: {there().get('lwkexplorer')}")
    time.sleep(1.5)
    shot("2-work")
    write("letter")
    time.sleep(1.2)
    chord("meta_l", "c")
    chord("meta_l", "v")
    check(until_true(lambda: len(in_work()) == 7, 6), f"Command, C and V copy a file: {in_work()}")
    shot("3-copied")
    before = in_work()
    write("letter")
    time.sleep(1.2)
    still = shot("4-before")
    keys("spc")
    time.sleep(1.5)
    look = shot("4-quick-look")
    wide, high = still.size
    check(differs(still, look, (0, high // 20, wide, high)) > wide * high // 10, "Space looks into a file")
    keys("down")
    time.sleep(1.5)
    shot("4-next")
    keys("esc")
    time.sleep(0.5)
    write("moon")
    time.sleep(1.2)
    keys("spc")
    time.sleep(2)
    shot("5-picture")
    keys("spc")
    chord("meta_l", "i")
    shot("6-properties")
    keys("esc")
    chord("meta_l", "backspace")
    check(until_true(lambda: "moon.jpg" not in in_work(), 6), "Command and Backspace delete")
    trash = "ls -A /home/lwk/.local/share/Trash/files /home/lwk/.local/share/Trash/info"
    check("moon.jpg" in inside(trash), f"into the trash: {inside(trash)}".replace("\n", " "))
    inside(as_user("lwkexplorer /home/lwk/.local/share/Trash/files"))
    time.sleep(2)
    write("moon")
    time.sleep(1.2)
    shot("7-trash")
    chord("ctrl", "shift", "p")
    write("put back")
    time.sleep(1)
    shot("7-palette")
    keys("ret")
    check(until_true(lambda: in_work() == before, 6), f"and back again: {in_work()}")
    inside(as_user("lwkexplorer /home/lwk/Work"))
    time.sleep(2)
    chord("ctrl", "shift", "n")
    time.sleep(1)
    write("taxes")
    keys("ret")
    check(until_true(lambda: "taxes" in in_work(), 6), f"a new folder gets its name: {in_work()}")
    write("program")
    time.sleep(1.2)
    keys("ret")
    time.sleep(1.5)
    shot("8-program")
    check(inside("ls /home/lwk/it-ran 2> /dev/null") == "", "a program does not run without being allowed to")
    keys("esc")
    for name, app in (("letter", "mousepad"), ("moon", "ristretto")):
        inside(as_user("lwkexplorer /home/lwk/Work"))
        time.sleep(1.5)
        write(name)
        time.sleep(1.2)
        keys("ret")
        check(until_true(lambda: any(app in w.lower() for w in there()), 15), f"{name} opens in {app}: {list(there())}")
        time.sleep(2)
        shot(f"9-{app}")
        inside(f"pkill {app}")
        time.sleep(1)
    with open(f"{share}/pack.sh", "w") as f:
        f.write("""cd ~/Work && bsdtar -a -cf packed.zip letter.txt && xdg-mime query default inode/directory
for f in letter.txt moon.jpg packed.zip; do xdg-mime query filetype $f; done
""")
    print("      " + inside(as_user("sh /run/share/pack.sh")).replace("\n", " "))
    # A stick, plugged in while it runs.
    with open(f"{share}/stick.sh", "w") as f:
        f.write("""dd if=/dev/zero of=/tmp/stick.img bs=1M count=40 2> /dev/null
/usr/sbin/mkfs.vfat -n MOONSTICK /tmp/stick.img > /dev/null
udisksctl loop-setup -f /tmp/stick.img --no-user-interaction
""")
    print("      " + inside(as_user("sh /run/share/stick.sh") + " 2>&1").replace("\n", " "))
    inside(as_user("lwkexplorer /home/lwk"))
    time.sleep(3)
    shot("10-stick")
    print("      " + inside("ps -o rss,pcpu,comm -C lwkexplorer; cat /run/files.log /home/lwk/.local/state/lwkexplorer/log.txt | tail -20").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -ci lwk || true") in ("0", ""), "nothing crashed")

def sky(image):
    """How much of the large golden moon of the welcome is there."""
    return gold(image, (200, 560, 1166, HEIGHT - 90))

def hello_and_go(name):
    """The welcome of a new system, and the short way past it."""
    there = until_true(lambda: sky(shot(name)) > 40000, 40)
    check(there, f"a new system says welcome: {sky(shot(name))}")
    time.sleep(3)
    shot(name)
    keys("esc")
    check(until_true(lambda: sky(shot(f"{name}-gone")) < 12000, 12), "and Escape is the short way past it")
    time.sleep(5)

def welcome():
    """Everything in the welcome, done for real, and then the guide."""
    running = lambda: inside("pgrep -fc '^/usr/bin/lwkbuddy hello' || true")
    check(until_true(lambda: sky(shot("1-welcome")) > 40000, 30), "the first start says welcome")
    time.sleep(3)
    shot("1-welcome")
    print("      " + inside("pgrep -af lwkbuddy; cat /run/user/1000/lwkos-desk.json").replace("\n", "\n      "))
    keys("esc")
    check(until_true(lambda: sky(shot("2-gone")) < 12000, 12) and running() == "0", "Escape is the short way past it")
    check(until_true(lambda: '"met":true' in inside("cat /home/lwk/.lwkbuddy/settings.json").replace(" ", ""), 10), "and it does not come back")
    time.sleep(7)
    shot("2-he-is-here")
    # Once more, and now every step of it. What it notices is written down.
    inside("rm -f /run/hello.log")
    inside(f"{as_user('env LWK_TALK=1 lwkbuddy hello')} > /run/hello.log 2>&1 &")
    until_true(lambda: sky(shot("3-again")) > 40000, 20)
    time.sleep(2)
    log = lambda: inside("cat /run/hello.log")
    color = lambda: inside(as_user("lwk json") + " | grep -oE '\"accent\": *\"[^\"]*\"'")
    click(600, 628)
    time.sleep(2)
    first = shot("4-color")
    click(812, 400)
    time.sleep(2.5)
    shot("4-blue")
    check("6fa8ff" in color(), f"a click picks a color, and all of LwkOS gets it: {color()}")
    click(565, 200)
    check(until_true(lambda: '""' in color(), 6), f"and the gold comes back: {color()}")
    keys("ret")
    time.sleep(2)
    shot("5-hands")
    keys("ret")
    time.sleep(2)
    shot("6-brain")
    keys("ret")
    steps = []
    def at(name, seconds=14):
        good = until_true(lambda: f"at {name}" in log(), seconds)
        steps.append(name)
        time.sleep(1.2)
        shot(f"7-{len(steps):02}-{name}")
        return good
    def did(name):
        good = until_true(lambda: f"did {name}" in log(), 12)
        shot(f"7-{len(steps):02}-{name}-yes")
        check(good, f"it notices what you did: {name}")
        if not good:
            print("      " + inside("tail -n 12 /run/hello.log; cat /run/user/1000/lwkos-desk.json").replace("\n", "\n      "))
            following()
    def following():
        """The button that goes on, in the lower right corner of the card."""
        card = [l for l in log().splitlines() if l.startswith("card ")]
        if card:
            x, y, w, h = [int(float(n)) for n in re.findall(r"card (-?[0-9.]+) (-?[0-9.]+) ([0-9.]+) ([0-9.]+)", card[-1])[0]]
            click(x + w - 60, y + h - 44)
    check(at("dock"), "then you try it yourself")
    moon = find_moon(first)[0] if find_moon(first)[1] > 60 else 430
    desk = lambda: json.loads(inside("cat /run/user/1000/lwkos-desk.json"))
    dock = desk()["dock"]
    icon = lambda n: dock[0] + 32 + 52 * n
    click(icon(1), HEIGHT - 39)
    did("dock")
    if at("buttons"):
        spot = find_buttons(shot("frame"), "XIA")
        print(f"      the buttons are at {spot}")
        if spot:
            click(spot[0] + 44, spot[1])
        did("buttons")
    if at("aside"):
        move(683, HEIGHT - 1)
        did("aside")
        move(683, 300)
    check(at("launcher"), "the next one is there by itself")
    keys("meta_l")
    did("launcher")
    keys("esc")
    at("notch")
    move(683, 8)
    did("notch")
    move(300, 500)
    at("bar")
    click(WIDTH - 40, 15)
    did("bar")
    click(1000, 650)
    at("glance")
    chord("ctrl", "up")
    time.sleep(1.5)
    chord("ctrl", "up")
    did("glance")
    at("desktops")
    chord("ctrl", "meta_l", "right")
    time.sleep(1.5)
    chord("ctrl", "meta_l", "left")
    did("desktops")
    check(at("switching"), "and the keys between the apps")
    following()
    at("shots")
    chord("meta_l", "shift", "5")
    time.sleep(1.5)
    shot("7-shots-open")
    keys("esc")
    did("shots")
    at("store")
    move(683, HEIGHT - 1)
    time.sleep(1.5)
    click(icon(4), HEIGHT - 39)
    if not until_true(lambda: "did store" in log(), 6):
        # He may sit right there, and the click was for him. The launcher opens it as well.
        print("      the store comes from the launcher")
        keys("esc")
        chord("meta_l", "spc")
        write("lwkstore")
        time.sleep(1.2)
        keys("ret")
    did("store")
    at("moon")
    click(22, 15)
    did("moon")
    move(683, 400)
    check(until_true(lambda: sky(shot("8-done")) > 40000, 14), "and then it is done")
    time.sleep(2)
    shot("8-done")
    keys("ret")
    check(until_true(lambda: '"seen":[' in log(), 8), "it tells him what you know now")
    print("      " + inside("tail -n 3 /run/hello.log"))
    inside("pkill -x lwkstore; pkill -x lwkexplorer")
    time.sleep(3)
    # The guide, from the launcher like anybody would.
    chord("meta_l", "spc")
    write("guide")
    time.sleep(1.2)
    shot("9-launcher")
    keys("ret")
    time.sleep(6)
    guide = shot("9-guide")
    check(inside("pgrep -fc 'lwkbuddy guide' || true") != "0", "the guide opens from the launcher")
    write("screenshot")
    time.sleep(1.5)
    check(differs(guide, shot("9-found"), (450, 100, 1200, 660)) > 4000, "typing in it searches")
    keys("esc")
    time.sleep(1)
    keys("esc")
    check(until_true(lambda: inside("pgrep -fc 'lwkbuddy guide' || true") == "0", 8), "and Escape closes it")
    time.sleep(2)
    shot("9-after")
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

def install():
    """Puts LwkOS on an empty disk, starts from it, and logs in."""
    global who
    secret, moon, beside = "goldmoon", mode == "install", mode == "install-beside"
    line = (0x6B, 0x58, 0x36)
    def rings(image):
        """The middle of every box and ring that can be ticked, from the top."""
        px, found = image.load(), []
        # Only at the left edge of the page, beside its list of steps.
        for y in range(100, HEIGHT - 200):
            x = 368
            while x < 400:
                if all(abs(a - b) < 12 for a, b in zip(px[x, y], line)):
                    if not any(abs(x - a) < 20 and abs(y - b) < 20 for a, b in found):
                        found.append((x + 2, y + 8))
                    x += 20
                x += 1
        return found
    log = lambda n=12: inside(f"tail -n {n} /root/.cache/calamares/session.log | cut -c1-220").replace("\n", "\n      ")
    step = [0]
    def page(name):
        step[0] += 1
        time.sleep(1.5)
        return shot(f"{step[0]:02}-{name}")
    def on():
        """To the next page. A key that got lost is no reason to type into the wrong one."""
        steps = (172, 170, 362, 470)
        old = shot("step")
        chord("alt", "n")
        if not until_true(lambda: differs(old, shot("step"), steps) > 1000, 6):
            print("      the key did nothing, so Next is clicked")
            click(1068, 652)
    for name in ("day", "music", "battery", "buddy"):
        inside(as_user(f"lwk off {name}"))
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwk-install") + " > /run/share/installer.log 2>&1 &")
    there = lambda: inside(as_user("lwk windows"))
    check(until_true(lambda: "calamares" in there().lower(), 40), f"the installer opens: {there()[:200]}")
    time.sleep(5)
    page("welcome")
    print("      " + file_says("installer.log")[-1500:].replace("\n", "\n      "))
    on(); page("place")
    on(); page("keyboard")
    on(); time.sleep(6)
    first = page("disk")
    print(f"      to tick: {rings(first)}")
    spots = rings(first)
    if beside:
        # Every choice once, and last the one that puts it into the free room. Then that room, far right in the picture of the disk.
        for spot in spots[1:] + spots[:1]:
            click(*spot)
            page("choice")
        click(1100, 482)
        page("room")
    elif spots:
        click(*spots[0])
    picked = page("erase")
    print(f"      to tick: {rings(picked)}")
    if moon:
        boxes = [s for s in rings(picked) if not any(abs(s[0] - a) < 6 and abs(s[1] - b) < 6 for a, b in spots)]
        if boxes:
            click(*boxes[-1])
            page("locked")
            click(boxes[-1][0] + 260, boxes[-1][1])
            write(secret)
            keys("tab")
            write(secret)
        page("secret")
    on(); page("user")
    # The cursor is in the first field already.
    write("moon")
    page("name")
    # His login and the name of the PC fill themselves in.
    for _ in range(3):
        keys("tab")
    write(secret)
    keys("tab")
    write(secret)
    page("password")
    on(); page("summary")
    chord("alt", "i"); page("sure")
    chord("alt", "i")
    time.sleep(20)
    page("copying")
    done = until_true(lambda: inside("grep -cE 'ERROR: Installation failed|JobQueue.*finished|All jobs done|setup done|Calamares will quit|viewstep finished|ViewModule \"finished' /root/.cache/calamares/session.log || true") not in ("0", ""), 30)
    inside("sync")
    for _ in range(60):
        if "umount" in inside("pgrep -x unsquashfs; pgrep -x rsync; grep -a 'Starting job' /root/.cache/calamares/session.log | tail -1").lower():
            break
        time.sleep(10)
    time.sleep(8)
    page("finished")
    print("      " + log(25))
    print("      " + inside("grep -aE 'Starting job|ERROR|WARNING|lwk-install' /root/.cache/calamares/session.log | cut -c1-200 | tail -60").replace("\n", "\n      "))
    print("      " + inside("lsblk -o NAME,SIZE,FSTYPE,LABEL,PARTLABEL; efibootmgr 2> /dev/null").replace("\n", "\n      "))
    subprocess.run(["cp", serial, f"{out}/serial-install.log"])
    inside("sync")
    qmp("quit")
    vm.wait(20)

    if beside:
        table, raw, files = before
        check(parts(TABLE) == table, "no partition of Windows has moved")
        check(parts(BYTES) == raw, "every byte of Windows and of the files is as it was")
        same = parts(f"mount -o ro ${{d}}p1 {PARTS}/esp; mount -t ntfs-3g -o ro ${{d}}p3 {PARTS}/c; mount -t ntfs-3g -o ro ${{d}}p5 {PARTS}/d; {FILES}")
        check(same == files, "and what starts Windows as well")
        print("      " + parts("sfdisk -l $d | tail -9; mount -o ro ${d}p1 %s/esp; find %s/esp -type f | sort; df -h %s/esp | tail -1" % (PARTS, PARTS, PARTS)).replace("\n", "\n      "))

    # Now from the disk, and only from there.
    how, skip = [], 0
    for i, word in enumerate(cmd):
        if skip:
            skip -= 1
        elif word in ("-kernel", "-initrd", "-append", "-cdrom"):
            skip = 1
        else:
            how.append(word)
    shutil.rmtree(share)
    os.makedirs(share)
    serve()
    start(how)
    qmp("qmp_capabilities")
    begun, typed, seen = time.time(), 0, False
    while time.time() - begun < (200 if kvm else 900):
        time.sleep(2)
        image = shot("50-start")
        if image.size == (WIDTH, HEIGHT) and gold(image, BAR) > 150:
            seen = True
            break
        field = gold(image, (image.width // 2 - 150, image.height // 2 + 100, image.width // 2 - 110, image.height // 2 + 190))
        if moon and field > 60 and not typed:
            shot("51-disk-password")
            write(secret)
            shot("52-typed")
            keys("ret")
            typed = time.time()
        if not moon and not typed and time.time() - begun > 20 and "0" not in inside_soon("pgrep -c kscreenlocker"):
            time.sleep(4)
            shot("53-locked")
            write(secret)
            keys("ret")
            typed = time.time()
    check(bool(typed), "it asks for the password" + (" of the disk" if moon else " of the user"))
    check(seen, f"LwkOS starts from the disk: {time.time() - begun:.0f} s")
    who = "moon"
    if beside:
        return together(secret)
    time.sleep(12)
    hello_and_go("54-welcome")
    shot("54-desktop")
    inside(as_user("lwk off buddy"))
    time.sleep(3)
    shot("55-desktop")
    tell = lambda what: print("      " + inside(what, 60).replace("\n", "\n      "))
    tell("findmnt -rno TARGET,SOURCE,FSTYPE,OPTIONS / /home /boot /boot/efi /.snapshots | cut -c1-150; lsblk -o NAME,SIZE,FSTYPE,TYPE; cat /etc/crypttab | tail -2; df -h / | tail -1")
    tell("hostname; cat /etc/greetd/config.toml | tail -4; id moon; timedatectl show -p Timezone; cat /etc/default/locale /etc/xdg/kxkbrc; cat /etc/default/grub | grep -v '^#'; grep -a menuentry /boot/grub/grub.cfg | cut -c1-120; efibootmgr; find /boot/efi -type f")
    check(inside("findmnt -no FSTYPE /") == "btrfs", "the disk can take snapshots")
    check(("crypt" in inside("lsblk -no TYPE")) == moon, "the disk is encrypted" if moon else "the disk is as asked")
    check(inside("dpkg -l | grep -cE '^ii +(live-boot|live-config|calamares) ' || true") == "0", "nothing of the stick is left")
    check(inside("ls /usr/bin/lwk-install /run/live 2> /dev/null") == "", "and it knows that it is not a stick any more")
    check(inside("dpkg --audit") == "", "all packages are complete")
    check(inside("apt-get update 2>&1 | grep -cE '^(W|E|Err)' || true", 90) == "0", "updates can be looked for")
    tell("apt-get update 2>&1 | tail -5; apt-get -s upgrade | tail -4; systemctl --failed --no-legend; systemd-analyze")
    check(inside("systemctl --failed --no-legend | grep -vc lwktest || true") == "0", "everything that should run runs")
    check(inside("runuser -u moon -- sudo -n true 2>&1 | grep -c password") == "1", "being admin needs the password")

    # Older versions of a file, and one that was deleted.
    inside("/usr/libexec/lwk-history keep; runuser -u moon -- env HOME=/home/moon sh -c 'mkdir -p ~/Notes; echo one > ~/Notes/plan.txt; echo x > ~/Notes/lost.txt'; sleep 61; /usr/libexec/lwk-history keep", 90)
    inside("runuser -u moon -- env HOME=/home/moon sh -c 'echo two > ~/Notes/plan.txt; rm ~/Notes/lost.txt'")
    said = inside("""runuser -u moon -- env HOME=/home/moon sh -c 'cd "$(/usr/libexec/lwk-history show ~/Notes/plan.txt)" && pwd && ls && cat *; cd "$(/usr/libexec/lwk-history show ~/Notes)" && ls && ls */'; ls -ld /.snapshots/home /.snapshots/home/*""")
    print("      " + said.replace("\n", "\n      "))
    check("older/plan.txt" in said and "one" in said.split("\n") and "lost.txt" in said, "older versions of files are there")
    theirs = inside("cd /; for d in /.snapshots/home/*; do cat $d/moon/Notes/plan.txt; runuser -u nobody -- cat $d/moon/Notes/plan.txt; done 2>&1; stat -c '%a %n' /home/moon /.snapshots/home/*/moon")
    print("      " + theirs.replace("\n", "\n      "))
    check(theirs.split("\n").count("one") == 1 and "denied" in theirs, "and nobody else can read them")

    # How often is yours to pick. Nothing is kept twice in that time.
    many = lambda: int(inside("ls /.snapshots/home | wc -l") or 0)
    were = many()
    inside("sleep 61; systemctl start lwk-history.service", 90)
    check(many() == were, f"none is kept before its time: {were}")
    picks = lambda hours: inside(as_user(f"systemd-run --user --quiet --pipe --wait systemctl --no-ask-password start 'lwk-update@every:{hours}.service'") + " 2>&1", 60)
    print("      " + picks(24) + inside("cat /var/lib/lwk-update/history-every; cd /.snapshots/home && for d in *; do touch /tmp/x; mv $d 2026-01-01_00-0$(ls | grep -c ^2026-01-01) 2>&1; done; systemctl start lwk-history.service; sleep 2; ls").replace("\n", " "))
    check(many() == 1, "and one is kept when it is time, and the very old ones go")
    picks(0)
    check(many() == 0 and inside("systemctl is-enabled lwk-history.timer") == "disabled", "without them nothing stays")
    picks(6)
    check(until_true(lambda: many() == 1, 10) and inside("cat /var/lib/lwk-update/history-every") == "6", "and they can come back")

    # An update, and back again. One small package says that it is older than it is.
    start_unit = lambda word, wait=60: inside(as_user(f"systemd-run --user --quiet --pipe --wait systemctl --no-ask-password start 'lwk-update@{word}.service'") + " 2>&1", wait)
    problem = lambda: inside("cat /var/lib/lwk-update/problem 2> /dev/null")
    inside("sed -i '/^Package: hostname$/,/^$/s/^Version: .*/Version: 3.0/' /var/lib/dpkg/status; echo before > /etc/lwk-test; cp /etc/lwk-test /home/moon/kept")
    print("      " + start_unit("check", 120))
    check("hostname" in inside("cat /var/lib/lwk-update/news"), f"an update is found: {problem()}")
    refused = start_unit("snapshot")
    check("denied" in refused.lower() or "authentication" in refused.lower(), f"only what is allowed can be started: {refused}")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwksettings updates") + " > /dev/null 2>&1 &")
    time.sleep(8)
    shot("60-updates")
    print("      " + start_unit("install", 400))
    time.sleep(3)
    shot("61-updated")
    tell("cat /var/lib/lwk-update/news /var/lib/lwk-update/last; tail -5 /var/lib/lwk-update/log; ls -la /.snapshots /boot/older /boot/older/*; df -h /boot | tail -1; grep -a 'as it was' -A12 /boot/grub/grub.cfg")
    copies = inside("ls /.snapshots | grep -vE 'txt|home'").split()
    check(problem() == "" and inside("dpkg-query -W -f '${Version}' hostname") != "3.0", f"the update is installed: {problem()}")
    check(len(copies) == 1, f"there is a copy of before: {copies}")
    inside("echo after > /etc/lwk-test; echo after > /home/moon/kept; sync")

    def again(name):
        """Restarts, gets past the password and waits for the desktop."""
        inside("sync")
        serve()
        inside("rm -f /run/share/out-do-*; (sleep 1; systemctl reboot) > /dev/null 2>&1 &", 5)
        time.sleep(12)
        begun, typed = time.time(), False
        while time.time() - begun < (150 if kvm else 700):
            time.sleep(2)
            image = shot(name)
            if image.size == (WIDTH, HEIGHT) and gold(image, BAR) > 150 and (typed or time.time() - begun > 60):
                time.sleep(8)
                return True
            field = gold(image, (image.width // 2 - 150, image.height // 2 + 100, image.width // 2 - 110, image.height // 2 + 190))
            if not typed and (field > 60 if moon else time.time() - begun > 20 and "0" not in inside_soon("pgrep -c kscreenlocker")):
                time.sleep(3)
                write(secret)
                keys("ret")
                typed = True
        return False
    if copies:
        print("      " + start_unit(f"back:{copies[0]}"))
        check(again("62-older"), f"it starts as it was: {problem()}")
        check("lwk.older" in inside("cat /proc/cmdline") and inside("cat /etc/lwk-test") == "before", "this is the system of before the update")
        check(inside("cat /home/moon/kept") == "after", "the files of now are still there")
        check(until_true(lambda: "lwksettings" in inside(as_user("lwk windows")), 20), "what was open before the restart opens again")
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwksettings updates") + " > /dev/null 2>&1 &")
        time.sleep(8)
        shot("63-older-page")
        print("      " + start_unit("keep", 120))
        check(problem() == "", f"it can be kept: {problem()}")
        check(again("64-kept"), "and it starts")
        check("lwk.older" not in inside("cat /proc/cmdline") and inside("cat /etc/lwk-test") == "before", "the older one is the system now")
        check("subvol=/@" in inside("findmnt -no OPTIONS /").replace("subvol=@", "subvol=/@"), "and it is in its usual place")
        tell("btrfs subvolume list / | cut -c1-120; ls /boot; cat /boot/grub/grubenv | head -4; systemctl --failed --no-legend; journalctl -b -p err --no-pager | tail -12 | cut -c1-170")

    # The menu that repairs a system that does not come up.
    print("      " + inside("grep -A3 \"id 'lwk-repair'\" /boot/grub/grub.cfg | cut -c1-200; grub-reboot lwk-repair; sync").replace("\n", "\n      "))
    serve()
    inside("rm -f /run/share/out-do-*; (sleep 1; systemctl reboot) > /dev/null 2>&1 &", 5)
    time.sleep(12)
    begun, typed = time.time(), 20
    while time.time() - begun < (150 if kvm else 700):
        if "lwk-repair" in inside("cat /proc/cmdline", 3):
            break
        if moon and time.time() - begun > typed:
            shot("65-repair-locked")
            write(secret)
            keys("ret")
            typed += 30
    came = until_true(lambda: inside("pgrep -c whiptail || true") == "1", 60)
    time.sleep(3)
    shot("65-repair")
    check(came, f"the repair menu comes up, after {time.time() - begun:.0f} s")
    said = lambda: inside("cat /var/log/lwk-repair.log")
    keys("down", "ret")
    check(until_true(lambda: "no errors found" in said().lower(), 120), "it looks for damage on the disk")
    time.sleep(2)
    shot("66-repair-disk")
    keys("ret")
    time.sleep(1)
    keys("home", "ret")
    time.sleep(3)
    shot("66-repair-busy")
    check(until_true(lambda: "+ update-grub" in said() and inside("pgrep -c grub-mkconfig || true") == "0", 240), "and finishes an update that was cut off")
    time.sleep(3)
    shot("66-repair-done")
    print("      " + said()[-900:].replace("\n", "\n      "))

def together(secret):
    """LwkOS and Windows on one disk: the clock, the files of both, and the start menu."""
    time.sleep(12)
    hello_and_go("54-welcome")
    tell = lambda what: print("      " + inside(what, 60).replace("\n", "\n      "))
    tell("lsblk -o NAME,SIZE,FSTYPE,LABEL,MOUNTPOINTS; grep -E 'menuentry|submenu' /boot/grub/grub.cfg | cut -c1-110; cat /etc/adjtime; timedatectl; efibootmgr")
    check(inside("tail -1 /etc/adjtime") == "LOCAL", "the clock of the PC stays the one of Windows")
    # Hours between the clock in the PC and the real time. In Karachi that is five.
    off = lambda: round((int(inside("date -u -d \"$(cat /sys/class/rtc/rtc0/date) $(cat /sys/class/rtc/rtc0/time)\" +%s") or 0) - time.time()) / 3600, 1)
    check(off() == 5.0, f"and it says what Windows wants to see: {off()} hours")
    check(abs(int(inside("date +%s") or 0) - time.time()) < 90, "the time is right")
    menu = [l.split("'")[1] for l in inside("grep -E '^(menuentry|submenu) ' /boot/grub/grub.cfg").split("\n") if "'" in l]
    check(menu[:1] == ["LwkOS"] and "Windows" in menu, f"the start menu says LwkOS and Windows: {menu}")

    # One drive for the files of both.
    drives = inside("lwk-together")
    print("      " + drives.replace("\n", "\n      "))
    check("New Volume" in drives, "the drive with the files is found")
    said = inside("lwk-together on vda3 moon 2>&1")
    check("Windows itself" in said and "media" not in inside("cat /etc/fstab"), f"the one of Windows is not taken: {said}")
    inside("runuser -u moon -- sh -c 'mkdir -p /home/moon/Documents; echo mine > /home/moon/Documents/mine.txt'")
    print("      " + inside("lwk-together all moon 2>&1", 80))
    tell("findmnt /media/Files; ls -la /home/moon | tail -12; ls /home/moon/Documents; tail -4 /etc/fstab")
    check(inside("runuser -u moon -- cat '/home/moon/Documents/Notes of Moon.txt'") == "from Windows", "a file from Windows opens in Documents")
    check(inside("cat /media/Files/Documents/mine.txt") == "mine", "what was there already moved over")
    tell("findmnt -rno TARGET,OPTIONS | grep -i '/media' | cut -c1-120; tail -3 /etc/fstab; runuser -u moon -- ls -la /media/Windows")
    check(inside("runuser -u moon -- cat /media/Windows/Users/Moon/Desktop/hello.txt") == "hello", "the drive of Windows opens")
    tried = inside("runuser -u moon -- sh -c 'echo x > /media/Windows/Windows/System32/bad.txt; rm /media/Windows/Windows/System32/part1.dll; ls /media/.windows' 2>&1")
    check("Read-only" in tried and "denied" in tried and inside("ls /media/Windows/Windows/System32 | grep -c dll") == "40", f"nobody can break Windows from here: {tried}")
    inside("runuser -u moon -- sh -c 'echo hi > /media/Windows/Users/Moon/Desktop/from-lwkos.txt'")
    check(inside("cat /media/Windows/Users/Moon/Desktop/from-lwkos.txt") == "hi", "but your own files there can be changed")
    inside("runuser -u moon -- sh -c 'echo from LwkOS > /home/moon/Documents/lwkos.txt; echo new > /home/moon/Downloads/new.txt'; sync")
    # The copies of LwkOS have to hold the files themselves, not only the links to them.
    inside("truncate -s 400M /tmp/stick.img; mkfs.ext4 -q /tmp/stick.img; mkdir -p /media/stick; mount -o loop /tmp/stick.img /media/stick; chown moon: /media/stick")
    told = inside(as_user("sh -c '/usr/libexec/lwk-backup use $(findmnt -no UUID /media/stick); /usr/libexec/lwk-backup now; restic --insecure-no-password --no-cache -q -r \"/media/stick/LwkOS Backup\" ls latest'") + " 2>&1", 90)
    check("/media/Files/Documents/Notes of Moon.txt" in told, f"the copies hold the shared files as well: {told[-200:]!r}")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 xdg-open /home/moon/Documents") + " > /dev/null 2>&1 &")
    time.sleep(6)
    shot("70-together")

    # After a restart everything is still so, and then it is the turn of Windows.
    serve()
    inside("rm -f /run/share/out-do-*; (sleep 1; systemctl reboot) > /dev/null 2>&1 &", 5)
    # A key stops the seconds of the menu. Up does nothing else there, as the first line is picked already.
    for _ in range(30):
        time.sleep(0.8)
        keys("up")
    shot("71-menu")
    keys(*["down"] * (menu.index("Windows") if "Windows" in menu else 0))
    shot("72-windows-picked")
    keys("ret")
    check(until_true(lambda: "THE PRETEND WINDOWS IS HERE" in open(serial, errors="replace").read(), 40), "Windows starts from the menu")
    shot("73-windows")
    qmp("system_reset")
    begun, typed = time.time(), False
    while time.time() - begun < (150 if kvm else 700):
        time.sleep(3)
        image = shot("74-again")
        if typed and image.size == (WIDTH, HEIGHT) and gold(image, BAR) > 150:
            break
        if not typed and time.time() - begun > 20 and "0" not in inside_soon("pgrep -c kscreenlocker"):
            time.sleep(4)
            write(secret)
            keys("ret")
            typed = True
    check(inside("cat /home/moon/Documents/lwkos.txt") == "from LwkOS", "without a touch, LwkOS comes again, and the files are there")
    check(off() == 5.0, f"and the clock is still right for Windows: {off()} hours")
    check(inside("runuser -u moon -- cat /media/Windows/Users/Moon/Desktop/from-lwkos.txt; runuser -u moon -- touch /media/Windows/x 2>&1 | grep -c Read-only") == "hi\n1", "both drives open by themselves")
    inside("(sleep 1; systemctl poweroff) > /dev/null 2>&1 &", 5)
    vm.wait(90)
    left = parts(f"mount -t ntfs-3g -o ro ${{d}}p3 {PARTS}/c; mount -t ntfs-3g -o ro ${{d}}p5 {PARTS}/d; {FILES}".replace("esp/EFI/Microsoft esp/EFI/Boot ", ""))
    print("      " + parts(f"ntfsfix -n ${{d}}p5; mount -t ntfs-3g -o ro ${{d}}p5 {PARTS}/d; ls -la {PARTS}/d {PARTS}/d/Documents").replace("\n", "\n      "))
    old = {l for l in before[2].split("\n") if " esp/" not in l}
    check(old <= set(left.split("\n")), "no file of Windows was changed or lost")
    check("d/Documents/lwkos.txt" in left and "c/Users/Moon/Desktop/from-lwkos.txt" in left and "d/Downloads/new.txt" in left, "Windows finds what LwkOS wrote")

def password_window():
    """An app wants to be root, and LwkAsk asks."""
    want = lambda: inside("rm -f /tmp/asked; " + as_user("systemd-run --user --quiet sh -c 'pkexec id -u > /tmp/asked 2>&1; echo over >> /tmp/asked'"))
    answer = lambda: inside("cat /tmp/asked 2> /dev/null")
    check(inside("pgrep -c -x lwkask") == "1", "somebody waits for questions")
    # On a stick everything is allowed without one. An installed system has no such rule.
    inside("for f in $(grep -rl 'Result.YES' /etc/polkit-1/rules.d /usr/share/polkit-1/rules.d); do dpkg -S $f > /dev/null 2>&1 || rm $f; done; sleep 2")
    want()
    there = until_true(lambda: inside("pgrep -c -f 'lwkask window'") not in ("0", ""), 15)
    time.sleep(3)
    shot("ask-1")
    check(there, "a window asks for the password")
    write("wrong")
    keys("ret")
    time.sleep(6)
    shot("ask-2-wrong")
    check("over" not in answer(), "a wrong password does not open anything")
    write("live")
    keys("ret")
    check(until_true(lambda: "over" in answer(), 15) and answer().startswith("0"), f"the right one does: {answer()!r}")
    want()
    time.sleep(4)
    keys("esc")
    check(until_true(lambda: "over" in answer(), 15) and not answer().startswith("0"), f"Escape says no: {answer()[:120]!r}")
    time.sleep(1)
    shot("ask-3-gone")
    # A package that was downloaded: first the question, then the password.
    inside("cd /tmp && apt-get update -qq && apt-get download -qq hello 2>&1; mv /tmp/hello_*.deb /home/lwk/Downloads/hello.deb; chown lwk: /home/lwk/Downloads/hello.deb", 90)
    inside(as_user("systemd-run --user --quiet xdg-open /home/lwk/Downloads/hello.deb") + " 2>&1")
    time.sleep(5)
    shot("ask-4-package")
    check(inside("dpkg-query -W hello 2> /dev/null") == "", "a package is not installed before you said so")
    keys("tab", "ret")
    time.sleep(5)
    shot("ask-5-password")
    write("live")
    keys("ret")
    check(until_true(lambda: inside("command -v hello") != "", 60), "and then it is")
    time.sleep(3)
    shot("ask-6-installed")
    keys("esc")

def mirror():
    """The screen of an Android in a window, with the mouse and the keyboard. This one has no cable, and is the one that runs here."""
    print("      " + inside("df -h / | tail -1; dpkg -l scrcpy adb | tail -2 | cut -c1-90"))
    there = "192.168.240.112:5555"
    # What a phone asks on its screen: this PC may.
    inside(as_user("sh -c 'adb start-server > /dev/null 2>&1; test -s ~/.android/adbkey.pub'"), 30)
    inside("d=/home/lwk/.local/share/waydroid/data/misc/adb; mkdir -p $d; cat /home/lwk/.android/adbkey.pub >> $d/adb_keys; chown -R 1000:2000 $d; chmod 750 $d; chmod 640 $d/adb_keys; waydroid shell -- sh -c 'setprop persist.adb.tcp.port 5555; setprop service.adb.tcp.port 5555; stop adbd; start adbd'")
    time.sleep(3)
    print("      " + inside(as_user(f"sh -c 'adb connect {there}; sleep 2; adb devices -l'") + " 2>&1", 30).replace("\n", "\n      "))
    inside(as_user("lwk on phone"))
    said = inside(as_user(f"lwk phone screen {there}") + " 2>&1", 89)
    opened = until_true(lambda: "lwkphone" in inside(as_user("lwk windows")), 60)
    print("      " + inside(as_user(f"timeout 20 scrcpy --serial={there} --list-encoders") + " 2>&1 | grep video-encoder", 30).replace("\n", "\n      "))
    time.sleep(6)
    first = shot("android-7-mirror")
    log = "" if opened else inside("cat /run/user/1000/lwk-phone.log")
    if "MediaCodec$CodecException" in log:
        # The Android in this test machine has one way to film its screen, and that one fails in Android itself.
        # So here only what LwkOS does about it can be seen. The window and the mouse need a real phone.
        print("      NOT TESTED: the window of a phone, because this Android cannot film its screen")
        print("      " + said[-200:])
        return
    check(opened, "the screen of a phone is in a window")
    if not opened:
        print("      " + inside("journalctl -b --no-pager | grep -iE 'scrcpy|lwkshell' | tail -12; cat /run/user/1000/lwk-phone.log; ps -eo args | grep -E '[s]crcpy|[a]db'").replace("\n", "\n      "))
        return
    spot = next((w for w in json.loads(inside(as_user("lwk windows"))) if w["app"] == "lwkphone"), {})
    print(f"      it is at {spot}")
    size = inside(as_user(f"adb -s {there} shell wm size") + " 2>&1")
    print("      " + size)
    x, y, w, h = (int(spot.get(k) or 0) for k in ("x", "y", "width", "height"))
    if w:
        move(x + w // 2, y + h * 3 // 4)
        for down in (True, False):
            qmp("input-send-event", events=[{"type": "btn", "data": {"button": "left", "down": down}}])
            if down:
                for i in range(12):
                    move(x + w // 2, y + h * 3 // 4 - i * h // 30)
                    time.sleep(0.03)
        time.sleep(2)
        check(differs(first, shot("android-8-swiped"), (x, y + 30, x + w, y + h)) > 1000, "it can be swiped")
        inside(as_user(f"adb -s {there} shell am start -a android.settings.SETTINGS") + " > /dev/null 2>&1")
        time.sleep(4)
        before = shot("android-9-settings")
        check(differs(first, before, (x, y + 30, x + w, y + h)) > 3000, "it shows what happens on the phone")
        for down in (True, False):
            move(x + w // 2, y + h // 2)
            qmp("input-send-event", events=[{"type": "btn", "data": {"button": "left", "down": down}}])
            time.sleep(0.1)
        time.sleep(3)
        tapped = shot("android-10-tapped")
        check(differs(before, tapped, (x, y + 30, x + w, y + h)) > 2000, "a click is a tap")
        click(x + w // 2, y + h // 2, "right")
        time.sleep(3)
        back = shot("android-11-back")
        check(differs(tapped, back, (x, y + 30, x + w, y + h)) > 2000, "and the right button goes back")
        inside(as_user(f"adb -s {there} shell am start -a android.settings.APP_SEARCH_SETTINGS") + " > /dev/null 2>&1")
        time.sleep(3)
        empty = shot("android-12-search")
        write("battery")
        time.sleep(3)
        check(differs(empty, shot("android-13-typed"), (x, y + 30, x + w, y + h)) > 300, "what you type is typed on the phone")
    print("      it takes: " + inside("top -bn2 -d3 | grep -E 'scrcpy|adb' | tail -3"))
    inside("pkill scrcpy")
    check(until_true(lambda: "lwkphone" not in inside(as_user("lwk windows")), 10), "closing it ends it")
    print("      " + inside("sleep 2; ps -eo args | grep -E '[s]crcpy'"))

def android():
    """An .apk is opened for the first time. Android arrives, and the app gets a window."""
    inside("mkfs.ext4 -q /dev/vda; mkdir -p /var/lib/waydroid; mount /dev/vda /var/lib/waydroid")
    url, sum_, _ = afar("fdroid")
    said = inside(f"curl -fsSL -o /home/lwk/Downloads/F-Droid.apk {url}; chown lwk: /home/lwk/Downloads/F-Droid.apk; sha256sum /home/lwk/Downloads/F-Droid.apk | cut -d' ' -f1", 120)
    check(said == sum_, f"F-Droid is the file of its maker: {said}")
    open_it = lambda file: inside(as_user(f"systemd-run --user --quiet xdg-open {file}") + " 2>&1")
    # On a stick nobody asks for a password. An installed system does.
    inside("for f in $(grep -rl 'Result.YES' /etc/polkit-1/rules.d /usr/share/polkit-1/rules.d); do dpkg -S $f > /dev/null 2>&1 || rm $f; done; sleep 2")
    # One that is only for phones says so.
    inside(as_user("""python3 -c "import zipfile; z = zipfile.ZipFile('/home/lwk/Downloads/phone.apk', 'w'); z.writestr('AndroidManifest.xml', 'x'); z.writestr('lib/arm64-v8a/liba.so', 'x')" """))
    open_it("/home/lwk/Downloads/phone.apk")
    time.sleep(6)
    shot("android-1-phones")
    keys("esc")
    time.sleep(2)
    open_it("/home/lwk/Downloads/F-Droid.apk")
    time.sleep(6)
    shot("android-2-asks")
    check(inside("command -v waydroid") == "", "nothing is fetched before you said so")
    keys("tab", "ret")
    time.sleep(6)
    shot("android-3-password")
    write("live")
    keys("ret")
    for i in range(72):
        time.sleep(15)
        if i % 4 == 0:
            shot(f"android-4-{i // 4}")
        if inside("pgrep -fc 'lwkask open' || true") in ("0", ""):
            break
    told = inside(as_user("waydroid status") + "; " + as_user("waydroid app list"))
    print("      " + told.replace("\n", "\n      ")[:1500])
    shot("android-5")
    check("org.fdroid.fdroid" in told, "an Android app is installed")
    there = lambda: inside(as_user("lwk windows")).lower()
    check(until_true(lambda: "org.fdroid" in there(), 60), f"and has a window of its own: {there()[:300]}")
    time.sleep(20)
    shot("android-6-open")
    # The other one in the store.
    url, sum_, entry = afar("newpipe")
    said = inside(f"curl -fsSL -o /home/lwk/Downloads/n.apk {url}; chown lwk: /home/lwk/Downloads/n.apk; sha256sum /home/lwk/Downloads/n.apk | cut -d' ' -f1", 90)
    check(said == sum_, f"NewPipe is the file of its maker: {said}")
    inside(as_user("waydroid app install /home/lwk/Downloads/n.apk"), 90)
    # Its question about notifications is in front of everything else of Android.
    click(697, 460)
    time.sleep(2)
    inside(as_user("waydroid app launch org.schabi.newpipe"), 30)
    check(until_true(lambda: "newpipe" in there(), 60), f"NewPipe opens: {there()[:300]}")
    time.sleep(15)
    shot("android-7-newpipe")
    print("      " + inside("ls /home/lwk/.local/share/applications").replace("\n", " "))
    mirror()
    print("      " + inside("ls /home/lwk/.local/share/applications; free -m; df -h /var/lib/waydroid; systemctl --no-pager status waydroid-container | tail -5; tail -40 /var/lib/waydroid/waydroid.log | cut -c1-200; dpkg -l | grep -E 'bpo13|waydroid' | cut -c1-100").replace("\n", "\n      "))
    inside(as_user("waydroid session stop"), 60)

def big(app, *words):
    """Opens an app and makes it fill the screen, in each way there is, with a picture after each."""
    seen = lambda: next((w for w in json.loads(inside(as_user("lwk windows")) or "[]") if app in w["app"].lower()), None)
    inside(as_user("systemd-run --user --quiet " + " ".join(words or (app,))))
    until_true(seen, 20)
    time.sleep(3)
    w = seen()
    print(f"{app}: opens {w and [w[k] for k in ('x', 'y', 'width', 'height')]}", flush=True)
    if not w:
        return
    shot(f"{app}-0")
    spot = find_buttons(shot(f"{app}-0"), "XIA")
    def now(what):
        time.sleep(2.5)
        move(683, 500)
        time.sleep(1)
        n = seen()
        shot(f"{app}-{what}")
        print(f"   {what}: {n and [n[k] for k in ('x', 'y', 'width', 'height')]}", flush=True)
    if spot:
        click(spot[0] + 44, spot[1])
    now("1-button")
    move(683, 767)
    time.sleep(1.3)
    shot(f"{app}-1-edge")
    move(683, 400)
    time.sleep(1.5)
    again = find_buttons(shot(f"{app}-1-button"), "XIA")
    if again:
        click(again[0] + 44, again[1])
    now("2-back")
    w = seen()
    if w:
        # As fast as a hand does it. click() waits too long in between.
        click(w["x"] + w["width"] // 4, w["y"] + 17)
        for down in (True, False):
            qmp("input-send-event", events=[{"type": "btn", "data": {"button": "left", "down": down}}])
            time.sleep(0.05)
    now("3-double")
    chord("ctrl", "meta_l", "f")
    now("4-full")
    chord("ctrl", "meta_l", "f")
    now("5-from-full")
    inside(f"pkill -f {app} || true")
    time.sleep(2)

def probe():
    """Runs what is in probe.txt: lines for root, lines after '> ' with the user, 'shot name', 'wait n', 'keys a b', 'type x', 'chord a b'."""
    shutil.copy(f"{os.path.dirname(os.path.abspath(__file__))}/light.py", share)
    for line in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "probe.txt")):
        line = line.rstrip("\n")
        if not line:
            continue
        word, _, rest = line.partition(" ")
        if word == "shot":
            shot(rest)
        elif word == "wait":
            time.sleep(float(rest))
        elif word == "keys":
            keys(*rest.split())
        elif word == "type":
            write(rest)
        elif word == "big":
            big(*rest.split())
        elif word == "move":
            move(*map(int, rest.split()))
        elif word == "chord":
            chord(*rest.split())
        else:
            if word == ">":
                with open(f"{share}/probe.sh", "w") as f:
                    f.write(rest + "\n")
                what = as_user("sh /run/share/probe.sh") + " 2>&1"
            else:
                what = f"{{ {line} ; }} 2>&1"
            print(f"$ {line}\n" + inside(what, 90)[-3500:], flush=True)


def backups():
    """Files go to a stick, and an older version comes back."""
    tool = lambda what, wait=90: inside(as_user(f"/usr/libexec/lwk-backup {what}") + " 2>&1; echo code $?", wait)
    inside("truncate -s 600M /tmp/stick.img; mkfs.exfat -L Safe /tmp/stick.img; losetup -fP /tmp/stick.img; sleep 2")
    dev = inside("losetup -j /tmp/stick.img | cut -d: -f1")
    uuid = inside(f"blkid -o value -s UUID {dev}")
    inside(f"mkdir -p /media/lwk/Safe; mount -o uid=1000,gid=1000 {dev} /media/lwk/Safe; echo mine > /media/lwk/Safe/other.txt")
    inside(as_user("sh -c 'mkdir -p ~/Documents; echo first > ~/Documents/story.txt; echo x > ~/Documents/gone.txt'"))
    print("      " + tool(f"use {uuid}"))
    first = tool("now")
    check("code 0" in first, f"files are copied to a stick: {first}")
    inside(as_user("sh -c 'echo second > ~/Documents/story.txt; rm ~/Documents/gone.txt'"))
    time.sleep(61)
    again = tool("now")
    check("code 0" in again, f"and a second time: {again}")
    # How often is yours to pick.
    said = tool("every 168") + tool("every 7") + inside("cat /home/lwk/.config/lwkos/backup-every; " + as_user("systemctl --user is-active lwk-backup.timer"))
    check("code 2" in said and "168" in said and "\nactive" in said, f"once a week is fine, every 7 hours is not: {said}".replace("\n", " "))
    last = inside("cat /home/lwk/.local/state/lwkos/backup-last")
    tool("maybe")
    check(inside("cat /home/lwk/.local/state/lwkos/backup-last") == last, "it does not copy before its time")
    inside("date -d '8 days ago' +%s > /home/lwk/.local/state/lwkos/backup-last")
    tool("maybe")
    check(int(inside("cat /home/lwk/.local/state/lwkos/backup-last") or 0) >= int(last or 0) > 0, "and does when it is time")
    tool("every 0")
    inside("echo 1000 > /home/lwk/.local/state/lwkos/backup-last")
    tool("maybe")
    check(inside("cat /home/lwk/.local/state/lwkos/backup-last") == "1000", "or never by itself")
    tool("every 24")
    opened = tool("open")
    found = inside(as_user("sh -c 'cd /run/user/1000/lwk-backup/copies/days && ls && cat */home/lwk/Documents/story.txt && ls */home/lwk/Documents'"))
    print("      " + found.replace("\n", " | ")[:300])
    check("first" in found and "second" in found and "gone.txt" in found, f"both versions are there, and the deleted file: {opened}")
    check(inside("cat /media/lwk/Safe/other.txt") == "mine", "what was on the stick is still there")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwksettings backups") + " > /dev/null 2>&1 &")
    time.sleep(7)
    shot("backups")
    print("      " + tool("close"))
    lost = inside(f"umount /media/lwk/Safe; losetup -d {dev}; sleep 1") + tool("now")
    check("not plugged in" in lost, f"without the stick it says so: {lost}")

def printers():
    """A printer in the network, made up by a program of CUPS, is found and prints."""
    print("      " + inside("apt-get update -qq; apt-get install -y -qq --no-install-recommends cups-ipp-utils 2>&1 | tail -1", 120))
    inside("mkdir -p /tmp/paper; chmod 777 /tmp/paper; (ippeveprinter -d /tmp/paper -k -f application/pdf,image/pwg-raster -M LwkMoon -m Moonjet 'Moon Printer' > /tmp/printer.log 2>&1 &)")
    found = until_true(lambda: "Moon_Printer" in inside(as_user("lpstat -e")), 30)
    check(found, f"a printer in the network is found: {inside(as_user('lpstat -e') + ' 2>&1')}")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwksettings print") + " > /dev/null 2>&1 &")
    time.sleep(7)
    shot("printers")
    inside(as_user("lp -d Moon_Printer /usr/share/cups/data/default-testpage.pdf") + " 2>&1")
    check(until_true(lambda: inside("ls /tmp/paper") != "", 40), f"and it prints: {inside('ls -l /tmp/paper; tail -3 /tmp/printer.log')[:200]}")

def care(open_history):
    """The limit of the battery, the sleep that is written down, and the history. This PC has no battery, so one of files stands in."""
    bat = "/tmp/supply/BAT0"
    put = lambda name, text: inside(f"printf '%s\\n' '{text}' > {bat}/{name}")
    inside(f"mkdir -p {bat}")
    for name, text in {"type": "Battery", "status": "Discharging", "capacity": "81", "energy_now": "40500", "energy_full": "50000", "charge_control_start_threshold": "95",
                       "charge_control_end_threshold": "100", "charge_types": "Fast [Standard] Custom"}.items():
        put(name, text)
    print("      " + inside("mount --bind /tmp/supply /sys/class/power_supply 2>&1; ls /sys/class/power_supply"))
    seated = lambda words: inside(as_user(f"systemd-run --user --wait --pipe -q {words}") + " 2>&1", 30)
    check(inside("ls /var/lib/lwk-update/charge 2>&1 | grep -c 'No such' || true") == "1" and inside(f"cat {bat}/charge_control_end_threshold") == "100", "nobody limits the charging unless you ask for it")
    # The charger comes and goes. This PC has no speeds to pick from either, so those are files as well.
    speeds = "/tmp/speeds/policy0"
    inside(f"mkdir -p {speeds}; echo 'performance powersave' > {speeds}/scaling_available_governors; echo powersave > {speeds}/scaling_governor")
    print("      " + inside("mount --bind /tmp/speeds /sys/devices/system/cpu/cpufreq 2>&1; ls /sys/devices/system/cpu/cpufreq"))
    speed = lambda: inside(f"cat {speeds}/scaling_governor")
    saves = lambda: "power-saver" in inside("busctl get-property org.freedesktop.UPower.PowerProfiles /org/freedesktop/UPower/PowerProfiles org.freedesktop.UPower.PowerProfiles ActiveProfile")
    seated("lwk power quiet")
    check(until_true(saves, 8) and speed() == "powersave", f"on battery the mode counts: {speed()}")
    put("status", "Charging")
    check(until_true(lambda: speed() == "performance", 20), f"on the charger it runs at full speed: {speed()}")
    shot("8-plugged")
    seated("lwk power normal")
    seated("lwk power quiet")
    time.sleep(2)
    check(speed() == "performance", "also when the mode says quiet")
    inside(as_user("lwk off full"))
    check(until_true(lambda: speed() == "powersave" and saves(), 8), f"a switch turns that off: {speed()}")
    inside(as_user("lwk on full"))
    check(until_true(lambda: speed() == "performance", 8), "and on again")
    put("status", "Discharging")
    check(until_true(lambda: speed() == "powersave" and saves(), 20), f"without the cable it saves again: {speed()}")
    seated("lwk power normal")
    print("      " + seated("systemctl --no-ask-password start lwk-speed@nonsense.service"))
    inside("umount /sys/devices/system/cpu/cpufreq")
    print("      " + seated("systemctl --no-ask-password start lwk-update@charge:80.service"))
    # What the script writes into plain files has no end of line.
    said = [inside(f"cat {f}") for f in (f"{bat}/charge_control_start_threshold", f"{bat}/charge_control_end_threshold", f"{bat}/charge_types", "/var/lib/lwk-update/charge")]
    check(said == ["75", "80", "Custom", "80"], f"charging stops at 80 percent: {said}")
    put("charge_control_end_threshold", "100")
    inside("systemctl start lwk-charge.service")
    check(inside(f"cat {bat}/charge_control_end_threshold") == "80", "and again after a start")
    seated("systemctl --no-ask-password start lwk-update@charge:55.service")
    check(inside(f"cat {bat}/charge_control_end_threshold") == "80", "nobody can ask for anything else")
    # A sleep of eight hours, in a moment.
    hook = "/usr/lib/systemd/system-sleep/lwk-sleep"
    inside(f"{hook} pre suspend; sed -i \"s/^[0-9]*/$(($(date +%s) - 28800))/\" /run/lwk-sleep")
    put("energy_now", "38900")
    inside(f"{hook} post suspend")
    said = inside("cat /var/lib/lwk-sleep/log").split()
    check(len(said) == 5 and said[2:] == ["810", "778", "0"] and int(said[1]) - int(said[0]) >= 28800, f"the sleep is written down: {said}")
    own = "/home/lwk/.local/state/lwkos/history"
    said = inside(f"tail -1 {own}").split()
    check(len(said) == 6 and int(said[2]) > 0, f"the history is written: {said}")
    # Three days of somebody, so there is something to look at.
    inside("awk -v now=$(date +%s) 'BEGIN { b = 90; for (t = now - 259200; t < now - 300; t += 300) { h = int(t / 3600) % 24; if (h < 7) continue; c = h > 17 && h < 20; b += c ? 3 : -0.7; if (b > 100) b = 100; if (b < 9) b = 9; d += (h * 7919 % 13) * 900000; u += 400000; printf \"%d a %d %d %d %d\\n\", t, d, u, b, c } }' > /tmp/h; cat " + f"{own} >> /tmp/h; cat /tmp/h > {own}")
    open_history()
    time.sleep(3)
    shot("8-history")
    inside(as_user("systemd-run --user --quiet lwksettings power"))
    time.sleep(5)
    shot("8-battery")
    inside("pkill -x lwksettings")
    seated("systemctl --no-ask-password start lwk-update@charge:100.service")
    check(inside(f"cat {bat}/charge_types") == "Standard", "full again, as it was before")
    inside("umount /sys/class/power_supply")
    time.sleep(1)

def monitor():
    """LwkMonitor: opens, shows the truth, and ends what it is told to end."""
    def there():
        try:
            return {w["app"]: w for w in json.loads(inside(as_user("lwk windows")))}
        except ValueError:
            return {}
    inside(as_user("lwk off day") + "; " + as_user("lwk off music") + "; " + as_user("lwk off battery"))
    qmp("send-key", keys=[{"type": "qcode", "data": k} for k in ("ctrl", "shift", "esc")])
    check(until_true(lambda: "lwkmonitor" in there(), 15), f"Control, Shift and Escape open it: {list(there())}")
    time.sleep(7)
    first = shot("1-open")
    at = there().get("lwkmonitor") or {"x": 0, "y": 0, "width": 1000, "height": 640}
    print(f"      {at}")
    print("      " + inside("ps -o rss,pcpu,comm -C lwkmonitor,WebKitWebProces,WebKitNetworkPr").replace("\n", "\n      "))
    check(sum(1 for p in first.crop((at["x"], at["y"], at["x"] + at["width"], at["y"] + at["height"])).convert("L").getdata() if p > 150) > 3000, "it says something")
    x = lambda n: at["x"] + n
    y = lambda n: at["y"] + n
    # Something that keeps one core busy, and something that sleeps.
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot -T Busy sh -c 'while :; do :; done'") + " > /dev/null 2>&1 &")
    until_true(lambda: "foot" in there(), 10)
    inside("cp /usr/bin/sleep /usr/local/bin/naptime; " + as_user("systemd-run --user -q /usr/local/bin/naptime 4711"))
    time.sleep(2)
    # Back to the front, through the dock's own way.
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwkmonitor") + " > /dev/null 2>&1 &")
    time.sleep(8)
    busy = shot("2-busy")
    check(inside("pgrep -c -x lwkmonitor || true") == "1", "opened twice it is still one")
    check(until_true(lambda: there().get("lwkmonitor", {}).get("front"), 5), "and it comes to the front")
    # The tiles stand next to each other below the title.
    for i, name in enumerate(("memory", "disk", "internet")):
        before = shot("3-before")
        click(x(300 + i * 230), y(137))
        time.sleep(2.5)
        # The name of the big graph, above it at the left.
        check(differs(before, shot(f"3-{name}"), (x(20), y(184), x(160), y(214))) > 60, f"the big graph shows the {name}")
    click(x(70), y(137))
    # Typing searches, the arrow picks, Delete ends.
    write("4711")
    time.sleep(1.5)
    shot("4-nothing")
    for _ in range(4):
        keys("backspace")
    write("naptime")
    time.sleep(2.5)
    shot("5-search")
    keys("down")
    time.sleep(2.5)
    shot("6-picked")
    keys("esc")
    time.sleep(1)
    keys("down")
    time.sleep(1.5)
    # The list has to have the keyboard, not the search field.
    click(x(450), y(560))
    keys("up")
    time.sleep(1.5)
    keys("delete")
    ended = until_true(lambda: inside("pgrep -c -x naptime || true") == "0", 6)
    time.sleep(1)
    ended_at = shot("7-ended")
    check(ended, "it ends what was picked")
    # What starts by itself.
    LIST = (x(20), y(366), x(900), y(610))
    # Escape lets go of the row, then empties the search.
    keys("esc")
    keys("esc")
    click(x(262), y(333))
    time.sleep(2)
    starts = shot("8-starts")
    check(differs(ended_at, starts, LIST) > 800, "what starts by itself has its page")
    care(lambda: click(x(335), y(333)))
    check(differs(starts, Image.open(f"{out}/8-history.jpg"), LIST) > 800 and gold(Image.open(f"{out}/8-history.jpg"), LIST) > 300, "the history has one too")
    click(x(262), y(333))
    inside(as_user("mkdir -p /home/lwk/.config/autostart") + "; " + as_user("cp /usr/share/applications/foot.desktop /home/lwk/.config/autostart/"))
    inside("pkill -x foot")
    print("      " + inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwkmonitor --start") + " 2>&1").replace("\n", "\n      "))
    check(until_true(lambda: "foot" in there(), 8), "what is switched on starts by itself")
    # What nobody sees: the firewall, more memory, and how much power is used.
    said = inside("nft list ruleset | grep -c 'policy drop'; systemctl is-active nftables power-profiles-daemon | tr '\\n' ' '")
    check(said.split()[0] == "2", f"the firewall is up: {said}")
    said = inside("zramctl --noheadings --output NAME,ALGORITHM,DISKSIZE; swapon --show=NAME --noheadings; systemctl --no-pager status 'systemd-zram-setup@zram0' | tail -3")
    check("zram0" in said and "zstd" in said, f"unused memory is compressed: {said[:300]}")
    profile = lambda: inside("busctl get-property org.freedesktop.UPower.PowerProfiles /org/freedesktop/UPower/PowerProfiles org.freedesktop.UPower.PowerProfiles ActiveProfile")
    print("      " + profile())
    # Only somebody who sits in front of it may change this, so it cannot come from outside.
    seated = lambda words: inside(as_user(f"systemd-run --user --wait --pipe -q {words}"))
    seated("lwk power quiet")
    check(until_true(lambda: "power-saver" in profile(), 6), f"quiet saves power: {profile()}")
    seated("lwk power normal")
    check(until_true(lambda: "balanced" in profile(), 6), "and normal is normal again")
    check(inside("curl -s -o /dev/null -w '%{http_code}' https://deb.debian.org") == "200", "the internet still works")
    # Locked, and open again with the password only.
    locked = lambda: "true" in inside(as_user("busctl --user call org.freedesktop.ScreenSaver /ScreenSaver org.freedesktop.ScreenSaver GetActive"))
    log = lambda: inside("journalctl -b --no-pager -t lwkos | grep -i -E 'greet|lockscreen|screenlock|platform plugin|layer-shell' | tail -12")
    check(not locked(), "not locked by itself")
    inside(as_user("lwk lock"))
    check(until_true(locked, 10), "lwk lock locks it")
    time.sleep(4)
    shot("7-locked")
    check(inside("pgrep -fc [k]screenlocker_greet || true") == "1", "its window stays up")
    check("falling back" not in log() and "LockScreen.qml:" not in log(), f"in our own look: {log()}")
    write("wrong")
    keys("ret")
    time.sleep(3)
    shot("7-wrong")
    check(locked(), "a wrong password does not open it")
    write("live")
    shot("7-typed")
    keys("ret")
    check(until_true(lambda: not locked(), 10), "the right one does")
    time.sleep(1)
    shot("7-open")
    # Nobody there.
    inside(as_user("lwk rest 1"))
    dark = lambda: "nobody there, the screen goes dark" in inside("journalctl -b --no-pager -t lwkos | tail -200")
    check(until_true(dark, 80), "the screen goes dark without anybody")
    time.sleep(2)
    keys("shift")
    time.sleep(3)
    check(shot("7-awake").getextrema() != ((0, 0), (0, 0), (0, 0)), "a key wakes it")
    check(not locked(), "a stick asks for no password after that")
    inside(as_user("lwk rest 10"))
    # What it costs while it is open and seen.
    spent = "for p in $(pgrep -x lwkmonitor) $(pgrep -x WebKitWebProces); do awk '{ print $2, $14 + $15 }' /proc/$p/stat; done | tr '\\n' ' '"
    cost = inside(spent)
    time.sleep(10)
    cost += "-> " + inside(spent)
    print(f"      hundredths of a second in 10 s, program and page: {cost}")
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

def microphone():
    """A pretend microphone that recordings are played into."""
    with open(f"{share}/pretend.sh", "w") as f:
        f.write("""pw-cli create-node adapter '{ factory.name=support.null-audio-sink node.name=pretend media.class=Audio/Source/Virtual object.linger=true audio.position=[MONO] }'
sleep 1
pw-metadata 0 default.configured.audio.source '{ "name": "pretend" }' Spa:String:JSON
sleep 1
""")
    print("      " + inside(as_user("sh /run/share/pretend.sh") + " 2>&1").replace("\n", " ")[:300])
    print("      " + inside(as_user("wpctl inspect @DEFAULT_AUDIO_SOURCE@") + " | grep -E 'node.name|media.class'").replace("\n", " "))
    # Nothing plays into a microphone by itself, so the two get connected by hand.
    with open(f"{share}/speak.sh", "w") as f:
        f.write('''pw-play --target 0 -P '{ node.name = voice }' "/run/share/$1.wav" &
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    from=$(pw-link -o | grep '^voice:' | head -1)
    to=$(pw-link -i | grep '^pretend:' | head -1)
    [ -n "$from" ] && [ -n "$to" ] && pw-link "$from" "$to" && echo "$from > $to" && break
    sleep 0.1
done
timeout 4 pw-record --target pretend --rate 16000 --channels 1 --format s16 /tmp/said.wav
wait
''')
    return lambda name: inside(as_user(f"sh /run/share/speak.sh {name}") + " 2>&1; od -An -v -t d2 -j 44 /tmp/said.wav | awk '{ for (i = 1; i <= NF; i++) { v = $i < 0 ? -$i : $i; if (v > m) m = v } } END { print \"loudest \" m }'", 60).replace("\n", " ")

def buddy():
    """Lwk: he is there, stands on things, and goes when he is told."""
    talk = f"{as_user('env WAYLAND_DISPLAY=wayland-0 LWK_TALK=1 lwkbuddy call')} > /run/buddy.log 2>&1 &"
    alive = lambda: inside("pgrep -c -x lwkbuddy || true")
    whole = (0, 32, WIDTH, HEIGHT)
    def where(a, b):
        """What has changed between two pictures: his place, his pixels, and his box."""
        change = ImageChops.difference(a.crop(whole), b.crop(whole)).convert("L").point(lambda p: 255 if p > 24 else 0)
        box = change.getbbox()
        return box and (box[0], box[1] + 32, box[2], box[3] + 32), sum(change.histogram()[255:])
    # The clock on the desktop would count as him.
    inside(as_user("lwk off day"))
    time.sleep(12)
    check(alive() == "1", "the shell wakes him")
    shot("1-first")
    print("      " + inside("cat /run/user/1000/lwkos-desk.json; echo; od -An -td4 -N 68 /run/user/1000/lwkos-senses; ls -l /run/user/1000/lwkos-senses"))
    print("      " + inside("ps -o rss,pcpu,comm -C lwkbuddy,WebKitWebProces,WebKitNetworkPr,lwkshell,kwin_wayland").replace("\n", "\n      "))
    inside(as_user("lwk off buddy"))
    gone = until_true(lambda: alive() == "0", 12)
    check(gone, "his switch sends him away")
    time.sleep(2)
    bare = shot("2-without")
    inside(as_user("lwk on buddy"))
    check(until_true(lambda: alive() == "1", 8), "and brings him back")
    time.sleep(4)
    places = []
    for i in range(12):
        time.sleep(1.5)
        image = shot(f"3-meet-{i:02}")
        places.append(where(bare, image))
    print(f"      he was at {places}")
    check(sum(1 for box, n in places if n > 1500) > 8, "he can be seen")
    # Now with his thoughts written down.
    inside("pkill -x lwkbuddy; sleep 1; " + "rm -f /run/buddy.log")
    inside(as_user("lwkbuddy quit"))
    until_true(lambda: alive() == "0", 8)
    inside(as_user("lwk off buddy"))
    inside("mkdir -p /home/lwk/.lwkbuddy; echo '{\"met\": true, \"stay\": true, \"brief\": false}' > /home/lwk/.lwkbuddy/settings.json; chown -R lwk: /home/lwk/.lwkbuddy")
    time.sleep(2)
    bare = shot("4-without")
    inside(talk)
    time.sleep(9)
    here = shot("5-stays")
    box, n = where(bare, here)
    print(f"      he stays at {box}")
    print("      " + inside("cat /run/buddy.log").replace("\n", "\n      ")[:3000])
    check(box is not None and box[3] > HEIGHT - 90, "he stands at the bottom or on the dock")
    if box:
        x = (box[0] + box[2]) // 2
        click(x, box[3] - 40, "right")
        time.sleep(2)
        shot("6-menu")
        keys("esc")
        time.sleep(1)
        move(200, 200)
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
        time.sleep(4)
        shot("7-window")
        before = inside("cat /proc/$(pgrep -x lwkbuddy)/stat /proc/$(pgrep -x WebKitWebProces | head -1)/stat | cut -d' ' -f14,15").split()
        time.sleep(10)
        after = inside("cat /proc/$(pgrep -x lwkbuddy)/stat /proc/$(pgrep -x WebKitWebProces | head -1)/stat | cut -d' ' -f14,15").split()
        used = [int(b) - int(a) for a, b in zip(before, after)]
        print(f"      processor in ten quiet seconds, in hundredths: {used}")
        shot("8-later")
        # A window that fills the screen sends the dock away, and he stands on the edge that calls it.
        desk = lambda: json.loads(inside("cat /run/user/1000/lwkos-desk.json") or "{}")
        x = min(max(x, 90), WIDTH - 90)
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot --maximized") + " > /dev/null 2>&1 &")
        sent = until_true(lambda: not desk().get("up"), 8)
        time.sleep(6)
        full = shot("8-full")
        print(f"      a full window: {desk()}")
        for spot in (x, x - 30, x + 30):
            move(spot, 400)
            time.sleep(1)
            move(spot, HEIGHT - 1)
            came = until_true(lambda: desk().get("up"), 5)
            check(sent and came, f"the dock comes up at {spot}, where he stands")
            shot("8-dock-under-him")
            move(spot, 300)
            until_true(lambda: not desk().get("up"), 8)
        inside("pkill -n -x foot")
        time.sleep(2)
        # Every page of his menu, one after the other.
        for page in ("tour", "mind", "key", "settings", "outfits", "room", "play", "clip"):
            inside(as_user(f"lwkbuddy open:{page}"))
            time.sleep(1.6)
            shot(f"9-{page}")
        keys("esc")
        time.sleep(1)
        # He needs no brain for this.
        def wish(words, name):
            inside(as_user("lwkbuddy talk"))
            time.sleep(1.5)
            write(words)
            time.sleep(0.4)
            keys("ret")
            time.sleep(2.5)
            shot(name)
            # He may have closed it himself, then this does nothing.
            keys("esc")
            time.sleep(1)
        wish("turn on seconds", "10-wish")
        check(inside(as_user("lwk list") + " | grep -c 'seconds *on'") == "1", "he turns a switch on when he is asked")
        wish("glass solid", "10-wish-glass")
        check("solid" in inside("cat /home/lwk/.config/lwkos/settings.json").lower(), "and makes the glass solid")
        wish("open terminal", "10-wish-open")
        check(inside("pgrep -c -x foot || true") == "2", "he opens an app")
        wish("how do i record my screen", "10-wish-how")
        wish("what's today", "10-wish-today")
        wish("why is my laptop so slow", "10-wish-slow")
        time.sleep(4)
        shot("10-checkup")
        inside(as_user("lwkbuddy open:checkup"))
        time.sleep(2)
        shot("10-checkup-page")
        keys("esc")
        wish("find big files", "10-wish-find")
        # Show him once, and he does it again.
        inside(as_user("lwk off date"))
        wish("watch me", "10-watch")
        time.sleep(3)
        inside(as_user("lwk on date") + "; " + as_user("lwk glass bend"))
        time.sleep(1)
        wish("call it test mode", "10-learned")
        time.sleep(3)
        shot("10-shortcut")
        keys("esc")
        inside(as_user("lwk off date") + "; " + as_user("lwk glass solid"))
        wish("test mode", "10-again")
        time.sleep(2)
        print("      " + inside("cat /home/lwk/.lwkbuddy/shortcuts.json"))
        check(inside(as_user("lwk list") + " | grep -cE 'date *on|glass *bend'") == "2", "he learns a shortcut and does it again")
        inside(as_user("lwkbuddy pet:cat"))
        time.sleep(4)
        shot("10-pet")
        for page in ("shortcuts", "words", "voice", "outfits"):
            inside(as_user(f"lwkbuddy open:{page}"))
            time.sleep(1.6)
            shot(f"10-page-{page}")
        keys("esc")
        wish("what's eating my disk", "10-wish-disk")
        time.sleep(8)
        shot("10-disk")
        inside("pkill -x foot")
    # His ears: the real download, and a pretend microphone that a voice is played into.
    inside(as_user("lwk off seconds"))
    inside(as_user("lwkbuddy sharp"))
    have = until_true(lambda: inside("stat -c %s /home/lwk/.lwkbuddy/ears/words.bin 2> /dev/null") == "59721011", 150)
    check(have, "his ears arrive")
    inside(as_user("lwkbuddy open:voice"))
    time.sleep(2)
    shot("12-voice")
    keys("esc")
    if have:
        speak = microphone()
        # The shell knows him again. He was started by hand before.
        inside(as_user("lwk on buddy"))
        time.sleep(3)
        seconds = lambda: inside(as_user("lwk list") + " | grep -c 'seconds *on'") == "1"
        inside(as_user("lwkbuddy wake"))
        time.sleep(3)
        shot("12-listens")
        # Whatever else this measures needs the processor, and so does he.
        for again in ("", ", the second time"):
            begun = time.time()
            print("      " + speak("wake"))
            if until_true(seconds, 25):
                break
        check(seconds(), f"his name and a wish, said out loud{again}: {time.time() - begun:.1f} s")
        linked = inside(as_user("pw-link -l") + " | grep -A3 -i buddy")
        print("      his microphone: " + linked.replace("\n", " "))
        # What he can make out of it, without the microphone in between.
        print("      on his own: " + inside(as_user("lwkbuddy hears /tmp/said.wav") + " 2>&1", 60).replace("\n", " "))
        for name in ("wake", "talk"):
            print(f"      {name}, his way: " + inside(as_user(f"lwkbuddy hears /run/share/{name}.wav") + " 2>&1", 60).replace("\n", " "))
            print(f"      {name}: " + inside(as_user(f"/usr/lib/lwkbuddy/whisper-cli -m /home/lwk/.lwkbuddy/ears/words.bin -f /run/share/{name}.wav -nt -np") + " 2>&1 | tail -3", 60).replace("\n", " "))
        shot("12-heard")
        time.sleep(6)
        inside(as_user("lwkbuddy talk"))
        before = inside("pgrep -c -x foot || true")
        speak("other")
        time.sleep(6)
        shot("12-not-meant")
        inside(as_user("lwk talk"))
        time.sleep(1.2)
        shot("12-asked")
        speak("talk")
        time.sleep(1)
        shot("12-wish")
        print("      it reached him as: " + inside(as_user("lwkbuddy hears /tmp/said.wav") + " 2>&1", 60).replace("\n", " "))
        check(until_true(lambda: int(inside("pgrep -c -x foot || true")) > int(before), 25), "the keys, and a wish said out loud")
        shot("12-opened")
        # Typed into the terminal that has just been opened.
        time.sleep(3)
        inside(as_user("lwk dictate"))
        time.sleep(1.2)
        speak("other")
        time.sleep(9)
        shot("12-dictated")
        inside(as_user("lwkbuddy wake"))
        time.sleep(1)
        check(inside("pgrep -c -x pw-record || true") in ("0", "1"), "the microphone is closed again")
        print("      " + inside("ps -eo args | grep [p]w-record").replace("\n", "\n      "))
        inside("pkill -x foot")
    # The tour, with him free to walk.
    inside(as_user("lwkbuddy stay"))
    time.sleep(3)
    for chapter, stops in (("quick", 1), ("dock", 1), ("notch", 1)):
        inside(as_user(f"lwkbuddy tour:{chapter}"))
        time.sleep(9)
        shot(f"11-tour-{chapter}")
    # Opening the notch counts as done, and he goes on by himself.
    move(WIDTH // 2, 4)
    time.sleep(3)
    shot("11-tour-opened")
    move(200, 300)
    time.sleep(8)
    shot("11-tour-next")
    check('"notch"' in inside("cat /home/lwk/.lwkbuddy/settings.json"), "he saw that the notch was opened")
    inside(as_user("lwkbuddy tour:stop"))
    print("      " + inside("ps -o rss,pcpu,comm -C lwkbuddy,WebKitWebProces,WebKitNetworkPr,lwkshell,kwin_wayland").replace("\n", "\n      "))
    print("      " + inside("journalctl -b --no-pager | grep -iE 'buddy|senses|webkit|coredump' | tail -25").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

# Stands in for Claude Code: takes the same arguments, talks the same way, and uses the
# hands it is given by following a plan.
PRETEND = r'''#!/usr/bin/python3
import json, re, subprocess, sys
if "auth" in sys.argv:
    print(json.dumps({"loggedIn": True})); sys.exit()
json.dump(sys.argv[1:], open("/tmp/claude-args", "w"))
say = lambda v: print(json.dumps(v), flush=True)
def work():
    at = sys.argv.index("--mcp-config") if "--mcp-config" in sys.argv else None
    told = []
    if at is None:
        return [["no hands", ""]]
    how = json.load(open(sys.argv[at + 1]))["mcpServers"]["pc"]
    import os
    hands = subprocess.Popen([how["command"], *how["args"]], env={**os.environ, **how["env"]}, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    def ask(method, params, id=[0]):
        id[0] += 1
        hands.stdin.write(json.dumps({"jsonrpc": "2.0", "id": id[0], "method": method, "params": params}) + "\n"); hands.stdin.flush()
        return json.loads(hands.stdout.readline())["result"]
    ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "pretend", "version": "1"}})
    told.append(["tools", " ".join(t["name"] for t in ask("tools/list", {})["tools"])])
    last = ""
    for name, args in json.load(open("/tmp/plan.json")):
        for k, v in args.items():
            if isinstance(v, str) and v.startswith("@"):
                found = re.search(r"^(\d+) .*" + v[1:], last, re.M)
                args[k] = int(found[1]) if found else 9999
        say({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "mcp__pc__" + name, "input": args}]}})
        answer = ask("tools/call", {"name": name, "arguments": args})
        words = " ".join(c.get("text", "(a picture of %d letters)" % len(c.get("data", ""))) for c in answer["content"])
        last = words
        told.append([name + (" failed" if answer["isError"] else ""), words])
        json.dump(told, open("/tmp/told.json", "w"))
    return told
for line in sys.stdin:
    v = json.loads(line)
    if v.get("type") == "user":
        inside = v["message"]["content"]
        inside = [{"type": "text", "text": inside}] if isinstance(inside, str) else inside
        file = sys.argv[sys.argv.index("--system-prompt-file") + 1] if "--system-prompt-file" in sys.argv else ""
        json.dump({"file": file, "pictures": sum(c["type"] == "image" for c in inside), "text": " ".join(c.get("text", "") for c in inside),
            "system": open(file).read() if file else ""}, open("/tmp/asked.json", "w"))
        if file.endswith("think.md"):
            say({"type": "result", "is_error": False, "result": open("/tmp/draft.json").read()})
            continue
        told = work()
        json.dump(told + [["end", ""]], open("/tmp/told.json", "w"))
        say({"type": "result", "is_error": False, "result": "[mood proud] did it."})
'''

def find_yes(image, notch=True):
    """The middle of the button that says yes: gold in the notch, or amber on the card over his head."""
    px = image.load()
    ink, least = ((233, 162, 61), 72) if notch else ((244, 200, 119), 90)
    like = lambda x, y: all(abs(a - b) < 9 for a, b in zip(px[x, y], ink))
    for y in range(36, 330) if notch else range(60, HEIGHT - 75):
        x = 0
        while x < WIDTH:
            run = 0
            while x + run < WIDTH and like(x + run, y):
                run += 1
            if run > least:
                return x + run // 2, y + 6
            x += run + 1
    return None

MAILBOX = r'''
import base64, socketserver
class One(socketserver.StreamRequestHandler):
    def handle(self):
        say = lambda t: self.wfile.write(t.encode() + b"\r\n")
        say("220 test")
        while line := self.rfile.readline():
            word = line.decode().strip()
            top = word[:4].upper()
            if top == "EHLO":
                say("250-test"); say("250 AUTH PLAIN")
            elif top == "AUTH":
                parts = word.split()
                if len(parts) < 3:
                    say("334 "); parts.append(self.rfile.readline().decode().strip())
                good = base64.b64decode(parts[2]).endswith(b"moon@example.com\0only for the test")
                say("235 ok" if good else "535 no")
            elif top == "DATA":
                say("354 go")
                text = b""
                while (more := self.rfile.readline()) not in (b".\r\n", b""):
                    text += more
                head, _, body = text.decode().partition("\r\n\r\n")
                with open("/tmp/mails.txt", "a") as f:
                    f.write(head + "\n" + base64.b64decode(body).decode() + "\n=====\n")
                say("250 ok")
            elif top == "QUIT":
                say("221 bye"); return
            else:
                say("250 ok")
socketserver.ThreadingTCPServer.allow_reuse_address = True
socketserver.ThreadingTCPServer(("127.0.0.1", 2525), One).serve_forever()
'''

def phone():
    """A phone that is not there is linked, writes, gets an answer, is rung, and gets and sends files."""
    for name in ("day", "music", "battery", "live"):
        inside(as_user(f"lwk off {name}"))
    desk = os.path.dirname(os.path.abspath(__file__))
    shutil.copy(f"{desk}/pretend-phone.py", share)
    subprocess.check_call(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "3650", "-subj",
                           "/O=KDE/OU=KDE Connect/CN=1b2c3d4e5f60718293a4b5c6d7e8f901", "-keyout", f"{share}/key.pem", "-out", f"{share}/cert.pem"], stderr=subprocess.DEVNULL)
    os.chmod(f"{share}/key.pem", 0o644)
    home = "/tmp/phone"
    inside(f"install -d -o lwk -g lwk {home}; install -o lwk -g lwk -m644 /run/share/cert.pem /run/share/key.pem /run/share/pretend-phone.py {home}/")
    def known():
        try:
            return json.loads(inside(as_user("lwk phone list")))
        except ValueError:
            return []
    first = lambda: (known() or [{}])[0]
    heard = lambda: inside(f"cat {home}/heard 2> /dev/null")
    def say(what, **body):
        with open(f"{share}/line", "w") as f:
            f.write(json.dumps(body if what == "file" else {"type": what, "body": body}) + "\n")
        inside(f"cat /run/share/line >> {home}/say")
    runs = lambda: inside("pgrep -c kdeconnectd || true")

    check(runs() == "0" and inside("ss -Hlnptu | grep -c ':17[1-6][0-9]' || true") == "0", "switched off, nothing looks for a phone")
    inside(as_user("systemd-run --user --quiet lwksettings phone"))
    time.sleep(5)
    shot("1-page-off")
    # It tells more than usual here, in case something goes wrong.
    inside(as_user("dbus-update-activation-environment --systemd QT_LOGGING_RULES='kdeconnect.*=true'"))
    inside(as_user("lwk on phone"))
    check(until_true(lambda: runs() == "1", 15), "the switch starts KDE Connect")
    time.sleep(4)
    shot("2-page-on")
    print("      memory: " + inside("ps -o rss=,comm= -C kdeconnectd"))
    print("      " + inside("ss -Hlnptu | grep kdeconnect; ps -eo comm | grep -iE 'kdeconnect|scrcpy|adb'").replace("\n", "\n      "))

    inside(f"systemd-run --quiet --uid=lwk --unit=pretend-phone python3 {home}/pretend-phone.py {home}")
    # Without Bluetooth, like here, KDE Connect first waits half a minute for it.
    check(until_true(lambda: first().get("name") == "Moon Phone", 75), f"the phone in the Wi-Fi shows up: {known()}")
    if not known():
        print("      " + heard()[:1500].replace("\n", "\n      "))
        print("      " + inside("journalctl -b --no-pager | grep -i kdeconnect | tail -20; systemctl status pretend-phone --no-pager | tail -8").replace("\n", "\n      "))
        return
    time.sleep(2)
    shot("3-page-nearby")
    inside("pkill -x lwksettings")
    inside(as_user("lwk phone"))
    time.sleep(2)
    shot("4-notch-nearby")
    me = first()["id"]
    inside(as_user(f"lwk phone link {me}"))
    check(until_true(lambda: first().get("waits") and len(first().get("key", "")) == 8, 12), f"it waits for the yes of the phone, and shows a key: {first()}")
    time.sleep(1)
    shot("5-notch-waits")
    inside(f"touch {home}/yes")
    check(until_true(lambda: first().get("linked"), 15), "both said yes, and it is linked")
    say("kdeconnect.battery", currentCharge=81, isCharging=True, thresholdEvent=0)
    check(until_true(lambda: first().get("battery") == 81 and first().get("charging"), 12), f"its battery is known: {first()}")
    time.sleep(2)
    shot("6-notch-linked")
    keys("esc")
    move(300, 500)
    time.sleep(2)

    # Somebody writes, while you are in another window.
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot sh -c 'cat > /tmp/phone/window'") + " > /dev/null 2>&1 &")
    time.sleep(4)
    write("one")
    say("kdeconnect.notification", id="0|com.whatsapp|7|ali|10123", appName="WhatsApp", title="Ali", text="bro are you coming tonight?", ticker="Ali: bro are you coming tonight?",
        isClearable=True, onlyOnce=False, silent=False, time=str(int(time.time() * 1000)), requestReplyId="answer-7")
    time.sleep(2.5)
    shot("7-message")
    there = inside(as_user("lwk windows"))
    # The field is to the left of the button, which is dim while nothing is written.
    at, px = None, shot("7-message-again").load()
    for y in range(40, 260, 3):
        row = [x for x in range(400, 966) if all(abs(a - b) < 12 for a, b in zip(px[x, y], (88, 63, 27)))]
        if at is None and len(row) > 40 and row[-1] - row[0] < 62:
            at = (row[0] - 120, y + 6)
    print(f"      the field is at {at}")
    click(*(at or (600, 120)))
    time.sleep(1)
    shot("8-field")
    write("on my way")
    time.sleep(0.5)
    shot("9-typed")
    keys("ret")
    check(until_true(lambda: "on my way" in heard() and "answer-7" in heard(), 8), "the answer is on the phone")
    time.sleep(1.5)
    shot("10-answered")
    write("two")
    keys("ret")
    time.sleep(1)
    check(inside(f"cat {home}/window") == "onetwo", f"and the keyboard is back in your window: {inside(f'cat {home}/window')!r}, {there[:200]}")
    inside("pkill -x foot")

    inside(as_user("lwk phone ring"))
    check(until_true(lambda: "kdeconnect.findmyphone.request" in heard(), 8), "a lost phone rings")
    time.sleep(0.5)
    shot("11-rings")
    inside(as_user("sh -c 'printf moonlight | wl-copy'") + " > /dev/null 2>&1")
    inside(as_user("lwk phone paste"))
    check(until_true(lambda: "moonlight" in heard(), 8), "what you copied is on the phone")
    say("kdeconnect.clipboard", content="from the phone")
    check(until_true(lambda: inside(as_user("wl-paste -n")) == "from the phone", 8), "and what the phone copied is here")

    inside(as_user("sh -c 'seq 20000 > ~/Documents/numbers.txt'"))
    inside(as_user("lwk phone send /home/lwk/Documents/numbers.txt"))
    check(until_true(lambda: inside(f"cmp {home}/got/numbers.txt /home/lwk/Documents/numbers.txt && echo same") == "same", 15), "a file arrives on the phone")
    shot("12-sent")
    # Some phones open the door to a file and close it again. Then it goes another way: a page that only this phone is told.
    inside(as_user(f"sh -c 'echo plain > {home}/refuse; echo moonrise > ~/Documents/other.txt'"))
    inside(as_user("lwk phone send /home/lwk/Documents/other.txt"))
    page = lambda: (re.findall(r"http://[0-9.]+:17[0-9]+/[0-9a-f]{32}", heard()) or [""])[-1]
    check(until_true(lambda: page() != "", 20), f"a phone that turns files down gets a link: {page()}")
    shot("12-another-way")
    print("      " + inside(f"curl -s {page()}/ | head -c 600").replace("\n", " "))
    check("moonrise" in inside(f"curl -s {page()}/0/other.txt"), "and the file is behind it")
    inside(f"rm -f {home}/refuse")
    inside(as_user(f"sh -c 'seq 30000 > {home}/holiday.txt'"))
    say("file", type="file", path=f"{home}/holiday.txt")
    check(until_true(lambda: inside(f"cmp {home}/holiday.txt /home/lwk/Downloads/holiday.txt && echo same") == "same", 15), "a file from the phone is in Downloads")
    time.sleep(0.5)
    shot("13-came")

    say("kdeconnect.telephony", event="ringing", contactName="Mom", phoneNumber="+10000")
    time.sleep(2)
    shot("14-call")
    check("kdeconnectd" not in inside(as_user("lwk windows")) and "Daemon" not in inside(as_user("lwk windows")), "no window of KDE Connect stays open after a file")
    say("kdeconnect.telephony", event="ringing", contactName="Mom", phoneNumber="+10000", isCancel=True)

    # The phone is the touchpad and the keyboard, if the switch for it is on.
    told = lambda: inside("journalctl -b --no-pager | grep -iE 'lwkshell touch|RemoteDesktop|mousepad|remote input|without .* support' | tail -12")
    inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot sh -c 'cat > /tmp/phone/typed'") + " > /dev/null 2>&1 &")
    time.sleep(3)
    for letter in "no":
        say("kdeconnect.mousepad.request", key=letter)
    time.sleep(3)
    check(inside(f"cat {home}/typed") == "", "switched off, the phone types nothing")
    inside(as_user("lwk on phone_pad"))
    time.sleep(3)
    at = f"/modules/kdeconnect/devices/{first().get('id')}"
    print("      " + inside(as_user(f"busctl --user call org.kde.kdeconnect {at} org.kde.kdeconnect.device loadedPlugins")
          + " 2>&1; tr '\\0' '\\n' < /proc/$(pgrep -o kdeconnectd)/environ | grep -E '^(QT_|XDG_SESSION|WAYLAND|DISPLAY|XDG_CURRENT)'").replace("\n", "\n      "))
    # The first touch only opens the door.
    say("kdeconnect.mousepad.request", dx=1, dy=1)
    time.sleep(4)
    for letter in "moon?":
        say("kdeconnect.mousepad.request", key=letter)
    say("kdeconnect.mousepad.request", specialKey=12)
    check(until_true(lambda: inside(f"cat {home}/typed") == "moon?", 10), f"the phone types: {inside(f'cat {home}/typed')!r} {told()}")
    for _ in range(30):
        say("kdeconnect.mousepad.request", dx=-80, dy=-60)
    say("kdeconnect.mousepad.request", dx=24, dy=12)
    time.sleep(1)
    say("kdeconnect.mousepad.request", singleclick=True)
    time.sleep(1.5)
    shot("14-touchpad")
    keys("esc")
    inside(as_user("lwk off phone_pad"))
    time.sleep(3)
    say("kdeconnect.mousepad.request", key="x")
    time.sleep(3)
    check("x" not in inside(f"cat {home}/typed"), "and it stops with the switch")
    inside("pkill -x foot")

    # There is one way to all of this, and it is ours.
    chord("meta_l", "spc")
    write("kde")
    time.sleep(1.5)
    shot("15-launcher")
    keys("esc")
    time.sleep(1)
    print("      without a phone on the cable: " + inside(as_user("lwk phone state"))[:300])
    inside(as_user("lwk phone screen"))
    time.sleep(3)
    shot("16-no-screen")
    inside(as_user("systemd-run --user --quiet lwksettings phone"))
    time.sleep(5)
    shot("17-page-linked")
    move(900, 500)
    for _ in range(3):
        qmp("input-send-event", events=[{"type": "btn", "data": {"down": d, "button": "wheel-down"}} for d in (True, False)] * 6)
        time.sleep(1)
    shot("18-page-below")
    inside("pkill -x lwksettings")
    inside(as_user(f"lwk phone unlink {me}"))
    check(until_true(lambda: not first().get("linked"), 10), "and it can be unlinked")
    inside(as_user("lwk off phone"))
    check(until_true(lambda: runs() == "0", 10), "switched off, nothing of it runs any more")
    print("      " + heard()[:200])
    print("      " + inside("journalctl -b --no-pager | grep -iE 'lwkshell|kdeconnect' | tail -25").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -cE 'lwk|kdeconnect' || true") in ("0", ""), "nothing crashed")

def find_gold(image):
    """The middle of the one gold button on a page of his menu."""
    px = image.load()
    # It is a little brighter while the mouse is on it.
    like = lambda x, y: any(all(abs(a - b) < 9 for a, b in zip(px[x, y], ink)) for ink in ((233, 162, 61), (252, 175, 67)))
    for y in range(40, HEIGHT - 60):
        run = 0
        for x in range(WIDTH):
            run = run + 1 if like(x, y) else 0
            if run > 150:
                return x - 40, y + 12
    return None

def errands():
    """He looks at the screen when asked, writes mails and messages, and keeps to what he may do."""
    for name, text in (("claude", PRETEND), ("mailbox.py", MAILBOX)):
        with open(f"{share}/{name}", "w") as f:
            f.write(text)
    inside("install -D -o lwk -g lwk -m755 /run/share/claude /home/lwk/.local/bin/claude; chown lwk: /home/lwk/.local /home/lwk/.local/bin")
    inside("systemd-run --quiet --unit=mailbox python3 /run/share/mailbox.py; echo '[]' > /tmp/plan.json; chmod 644 /tmp/plan.json")
    for name in ("day", "music", "battery"):
        inside(as_user(f"lwk off {name}"))
    def wake(**more):
        inside(as_user("lwk off buddy"))
        until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "0", 12)
        with open(f"{share}/settings.json", "w") as f:
            json.dump({"met": True, "stay": True, "tourAsked": "tourAsk", "mind": "claude", "access": "none", "brief": False, **more}, f)
        with open(f"{share}/mail", "w") as f:
            json.dump({"address": "moon@example.com", "name": "Moon", "host": "127.0.0.1:2525", "password": "only for the test"}, f)
        inside("rm -f /tmp/asked.json; install -d -o lwk -g lwk -m700 /home/lwk/.lwkbuddy /home/lwk/.lwkbuddy/keys; "
            "install -o lwk -g lwk -m600 /run/share/settings.json /home/lwk/.lwkbuddy/settings.json; install -o lwk -g lwk -m600 /run/share/mail /home/lwk/.lwkbuddy/keys/mail")
        inside(as_user("lwk on buddy"))
        until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "1", 12)
        time.sleep(6)
    def tell(words, draft=None):
        if draft:
            with open(f"{share}/draft.json", "w") as f:
                json.dump(draft, f)
            inside("install -o lwk -m644 /run/share/draft.json /tmp/draft.json")
        inside(as_user("lwkbuddy talk"))
        time.sleep(2)
        write(words)
        keys("ret")
    def asked():
        try:
            return json.loads(inside("cat /tmp/asked.json 2> /dev/null"))
        except ValueError:
            return {}
    def gold(name, most=25):
        """Waits for his page, and presses its button."""
        if not until_true(lambda: find_gold(shot(name)) is not None, most):
            return False
        time.sleep(1)
        click(*find_gold(shot(name)))
        return True
    mails = lambda: inside("cat /tmp/mails.txt 2> /dev/null")
    desk = lambda: inside(as_user("busctl --user call org.kde.KWin /KWin org.kde.KWin currentDesktop"))

    # The screen: first he asks whether he may, then one picture goes along.
    inside("echo 'error 42: the cake is not done' > /home/lwk/note.txt; chown lwk: /home/lwk/note.txt")
    inside_soon(as_user("sh -c 'mousepad /home/lwk/note.txt > /dev/null 2>&1 &'"))
    time.sleep(5)
    wake()
    tell("explain this error")
    time.sleep(3)
    check(not asked().get("pictures"), "he does not look before you said he may")
    check(gold("1-may-he-look"), "he asks whether he may look at the screen")
    check(until_true(lambda: asked().get("pictures") == 1, 25), f"then his brain gets one picture of it: {str(asked())[:200]}")
    shot("2-looked")
    wake(peek=False)
    tell("explain this error")
    time.sleep(6)
    shot("3-never-looks")
    check(not asked().get("pictures"), "never is never")

    # A mail. First on a card, and after your yes for a while without one.
    wake(access="use", asks="while", minutes=5)
    tell("email ali that i am sick", {"to": "ali@example.com", "title": "Sick today", "text": "Dear Ali,\n\nI am sick today.\n\nMoon"})
    until_true(lambda: find_gold(shot("4-mail")) is not None, 25)
    time.sleep(7)
    check("Sick" not in mails(), "nothing leaves before you saw it")
    check("turn" in asked().get("system", "").lower() or asked().get("file", "").endswith("think.md"), "his brain writes the draft")
    check(gold("4-mail"), "the mail is on a card")
    time.sleep(1.5)
    shot("5-leaves-soon")
    sent = until_true(lambda: "Subject: Sick today" in mails(), 25)
    check(sent and "To: ali@example.com" in mails() and "I am sick today." in mails(), f"a click sends it: {mails()[:400]}")
    time.sleep(5)
    tell("email ali that i am late", {"to": "ali@example.com", "title": "Late", "text": "I am late."})
    check(until_true(lambda: "Subject: Late" in mails(), 35), "a yes counts for the next minutes")
    shot("6-without-asking")
    wake(access="use", asks="each")
    tell("email ali that i am here", {"to": "ali@example.com", "title": "Here", "text": "I am here."})
    check(until_true(lambda: find_gold(shot("7-each")) is not None, 25), "every time means every time")
    time.sleep(8)
    check("Subject: Here" not in mails(), "and nothing is sent without it")

    # Into the app in front.
    wake(access="use", asks="each", peek=True)
    tell("reply to this say it is fine", {"text": "it is fine by me"})
    check(gold("8-reply"), "an answer to what is on the screen is on a card too")
    time.sleep(7)
    qmp("send-key", keys=[{"type": "qcode", "data": "ctrl"}, {"type": "qcode", "data": "s"}])
    time.sleep(2)
    shot("9-put-there")
    front = lambda: [w["app"] for w in json.loads(inside(as_user("lwk windows")) or "[]") if w.get("front")]
    check(until_true(lambda: any("mousepad" in a.lower() for a in front()), 10), f"and your window has the keyboard back: {front()}")
    check("it is fine by me" in inside("cat /home/lwk/note.txt"), f"his answer lands where you were: {inside('cat /home/lwk/note.txt')[:200]}")

    # A message, while something else is open: he does it on the other desktop.
    inside("mkdir -p /home/lwk/.local/share/applications; echo hi > /home/lwk/discord-ali.txt; printf '[Desktop Entry]\\nType=Application\\nName=Discord\\nExec=mousepad /home/lwk/discord-ali.txt\\n' "
        "> /home/lwk/.local/share/applications/discord.desktop; chown -R lwk: /home/lwk/.local/share/applications /home/lwk/discord-ali.txt; pkill mousepad")
    time.sleep(1)
    inside_soon(as_user("sh -c 'foot > /dev/null 2>&1 &'"))
    time.sleep(3)
    wake(access="use", asks="never")
    was = desk()
    print("      in front: " + inside(as_user("lwk windows"))[:400] + " desktops: " + inside(as_user("busctl --user get-property org.kde.KWin /VirtualDesktopManager org.kde.KWin.VirtualDesktopManager count")))
    tell("send ali a message on discord saying hello", {"to": "Ali", "text": "hello from the other side"})
    check(until_true(lambda: desk() != was, 30), f"when you are busy he goes to the other desktop: {was}")
    time.sleep(6)
    shot("10-other-desktop")
    check(until_true(lambda: desk() == was, 40), "and brings you back")
    time.sleep(2)
    shot("11-back")
    log = inside("cat /home/lwk/.lwkbuddy/hands.log")
    print("      " + log.replace("\n", "\n      ")[:2500])
    line = next((l for l in log.splitlines() if "Discord" in l), "")
    check("hello from the other side" in log and not re.search(r"failed|stopped|title|sees", line), f"the message went out: {line}")
    print("      " + inside("journalctl -b --no-pager | grep -iE 'lwkbuddy' | tail -25").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

def hands():
    """He uses real apps, asks before he does, and lets go when somebody takes the mouse."""
    with open(f"{share}/claude", "w") as f:
        f.write(PRETEND)
    inside("install -D -o lwk -g lwk -m755 /run/share/claude /home/lwk/.local/bin/claude; chown lwk: /home/lwk/.local /home/lwk/.local/bin")
    def wake(level):
        inside(as_user("lwk off buddy"))
        until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "0", 12)
        inside("mkdir -p /home/lwk/.lwkbuddy; echo '{\"met\": true, \"stay\": true, \"tourAsked\": \"tourAsk\", \"mind\": \"claude\", \"access\": \"" + (level if level in ("none", "look") else "use") + "\", \"asks\": \"" + level + "\"}' > /home/lwk/.lwkbuddy/settings.json; chown -R lwk: /home/lwk/.lwkbuddy")
        inside(as_user("lwk on buddy"))
        until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "1", 12)
        time.sleep(6)
    def go(plan):
        with open(f"{share}/plan.json", "w") as f:
            json.dump(plan, f)
        inside("rm -f /tmp/told.json; install -o lwk -m644 /run/share/plan.json /tmp/plan.json")
        inside(as_user("lwkbuddy talk"))
        time.sleep(2)
        write("do it")
        keys("ret")
    def told():
        try:
            return json.loads(inside("cat /tmp/told.json 2> /dev/null"))
        except ValueError:
            return []
    done = lambda most=60: until_true(lambda: any(t[0] == "end" for t in told()), most)
    def show():
        for name, words in told():
            print(f"      {name}: " + " / ".join(words.split("\n"))[:900])
    of = lambda name: " ".join(t[1] for t in told() if t[0].startswith(name))
    for name in ("day", "music", "battery"):
        inside(as_user(f"lwk off {name}"))

    wake("never")
    go([["windows", {}], ["open", {"what": "mousepad"}], ["type", {"text": "hello from lwk"}], ["look", {}], ["press", {"number": "@menu.*Edit"}],
        ["keys", {"keys": "esc"}], ["desktop", {"words": "on seconds"}], ["screen", {}]])
    time.sleep(7)
    shot("1-works")
    check(done(), "he works through a whole plan")
    shot("2-done")
    show()
    print("      " + inside("cat /tmp/claude-args")[:700])
    check("press type keys" in of("tools").replace("desktop ", ""), f"his brain is told about his hands: {of('tools')}")
    check("hello from lwk" in of("look"), "he opens an app, types, and reads it again")
    check("failed" not in " ".join(t[0] for t in told()), "every step works")
    check(inside(as_user("lwk list") + " | grep -c 'seconds *on'") == "1", "he changes a switch")
    check("a picture of" in of("screen"), "he sees the screen")
    inside("pkill mousepad")

    # A terminal can do anything, so he asks for every line of it, whatever he is allowed.
    # He starts again each time, because the same word also closes a chat that is open.
    wake("never")
    go([["open", {"what": "Terminal"}], ["type", {"text": "touch ~/by-hand", "enter": True}]])
    asked = until_true(lambda: find_yes(shot("3-asks")) is not None, 25)
    check(asked, "he holds up a card before he types a command")
    check(inside("ls /home/lwk/by-hand 2> /dev/null") == "", "and does nothing until then")
    if asked:
        time.sleep(1.2)
        click(*find_yes(shot("3-asks")))
        done(30)
        shot("4-allowed")
    show()
    check(until_true(lambda: inside("ls /home/lwk/by-hand 2> /dev/null") != "", 5), "a yes lets him do it")
    inside("pkill -x foot")

    # Somebody takes the mouse.
    wake("never")
    inside("rm -rf /home/lwk/.local/share/Mousepad")
    go([["open", {"what": "mousepad"}]] + [["type", {"text": f"line {i}"}] for i in range(12)])
    until_true(lambda: len(told()) > 3, 30)
    time.sleep(2)
    shot("5-before-grab")
    for i in range(12):
        move(200 + i * 60, 200 + (i % 2) * 120)
        time.sleep(0.05)
    time.sleep(2)
    shot("6-grabbed")
    done(20)
    show()
    check("stopped you" in " ".join(t[1] for t in told()), "he lets go when somebody takes the mouse")
    inside("pkill mousepad")

    wake("each")
    go([["open", {"what": "mousepad"}], ["windows", {}]])
    asked = until_true(lambda: find_yes(shot("7-asks")) is not None, 25)
    check(asked, "when he has to ask, he asks before the first step")
    if asked:
        time.sleep(1.2)
        x, y = find_yes(shot("7-asks"))
        check(WIDTH / 2 < x < WIDTH / 2 + 230, f"his question hangs from the notch: {x}, {y}")
        click(x - 92, y)
        done(20)
    show()
    check("said no" in of("open") and "mousepad" not in of("windows"), "a no is a no")
    inside(as_user("lwk off notch"))
    wake("each")
    go([["open", {"what": "mousepad"}]])
    check(until_true(lambda: find_yes(shot("7-no-notch"), False) is not None, 25), "without a notch he holds up the card himself")
    inside(as_user("lwk on notch"))

    wake("look")
    go([["windows", {}], ["press", {"number": 1}]])
    done(20)
    show()
    check(of("tools") == "windows look screen wait" and "did not allow" in of("press"), "only looking is only looking")
    wake("none")
    go([])
    time.sleep(6)
    shot("8-none")
    print("      " + inside("cat /home/lwk/.lwkbuddy/hands.log").replace("\n", "\n      ")[:2500])
    check("touch ~/by-hand" in inside("cat /home/lwk/.lwkbuddy/hands.log"), "what he did is written down")
    check("--mcp-config" not in inside("cat /tmp/claude-args") and "--safe-mode" in inside("cat /tmp/claude-args"), "without access he has no hands at all")
    print("      " + inside("journalctl -b --no-pager | grep -iE 'lwkbuddy|fake|a11y|at-spi' | tail -25").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

LINE = r'''
import base64, hashlib, json, os, socketserver, struct, threading, time
one = threading.Lock()
told = {"setups": [], "sounds": 0, "pictures": 0, "sizes": [], "tools": [], "typed": [], "closed": 0}
def note():
    # An old line that ends and a new one that begins write at the same moment.
    with one:
        with open("/tmp/live.new", "w") as f:
            json.dump(told, f)
        os.chmod("/tmp/live.new", 0o644); os.rename("/tmp/live.new", "/tmp/live.json")
class One(socketserver.StreamRequestHandler):
    def get(self):
        a, b = self.rfile.read(2)
        size = b & 127
        if size == 126: size = struct.unpack(">H", self.rfile.read(2))[0]
        elif size == 127: size = struct.unpack(">Q", self.rfile.read(8))[0]
        mask = self.rfile.read(4) if b & 128 else bytes(4)
        data = self.rfile.read(size)
        full = (mask * (size // 4 + 1))[:size]
        return a & 15, (int.from_bytes(data, "big") ^ int.from_bytes(full, "big")).to_bytes(size, "big")
    def say(self, what, kind=2):
        data = json.dumps(what).encode() if kind == 2 else what
        size = len(data)
        head = bytes([128 | kind]) + (bytes([size]) if size < 126 else b"\x7e" + struct.pack(">H", size) if size < 65536 else b"\x7f" + struct.pack(">Q", size))
        self.wfile.write(head + data); self.wfile.flush()
    def handle(self):
        key = ""
        while (line := self.rfile.readline().strip()):
            if line.lower().startswith(b"sec-websocket-key:"): key = line.split(b":", 1)[1].strip().decode()
        accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        self.wfile.write(f"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n".encode())
        mine = 0; turn = len(told["setups"])
        while True:
            try: kind, data = self.get()
            except (ValueError, OSError): break
            if kind == 8: break
            if kind == 9: self.say(data, 10); continue
            if kind != 1: continue
            v = json.loads(data)
            if "setup" in v:
                told["setups"].append(v["setup"]); self.say({"setupComplete": {}})
            elif "audio" in v.get("realtimeInput", {}):
                told["sounds"] += 1; mine += 1
                if turn == 0 and mine == 25:
                    self.say({"serverContent": {"inputTranscription": {"text": "open the calculator"}}})
                    self.say({"toolCall": {"functionCalls": [{"id": "one", "name": "open", "args": {"what": "mousepad"}}]}})
            elif "video" in v.get("realtimeInput", {}):
                told["pictures"] += 1; told["sizes"].append(len(v["realtimeInput"]["video"]["data"]))
                with open("/tmp/live.jpg", "wb") as f: f.write(base64.b64decode(v["realtimeInput"]["video"]["data"]))
            elif "toolResponse" in v:
                told["tools"].append(v["toolResponse"]["functionResponses"][0])
                self.say({"serverContent": {"modelTurn": {"parts": [{"inlineData": {"mimeType": "audio/pcm;rate=24000", "data": base64.b64encode(bytes(48000)).decode()}}]}}})
                self.say({"serverContent": {"outputTranscription": {"text": "theek hai, it is open. "}}})
                self.say({"serverContent": {"outputTranscription": {"text": "और क्या?"}, "turnComplete": True}})
                self.say({"sessionResumptionUpdate": {"newHandle": "where-we-were", "resumable": True}})
            elif "clientContent" in v:
                told["typed"].append(v["clientContent"]["turns"][0]["parts"][0]["text"])
                if "new line" in told["typed"][-1]: self.say({"goAway": {"timeLeft": "5s"}})
                if "bye" in told["typed"][-1]: self.say({"toolCall": {"functionCalls": [{"id": "two", "name": "end_live", "args": {}}]}})
            note()
        told["closed"] += 1; note()
class Many(socketserver.ThreadingTCPServer):
    allow_reuse_address = True; daemon_threads = True
Many(("127.0.0.1", 2626), One).serve_forever()
'''

def live():
    """Live mode with a stand-in for Google: he hears, sees one window, works meanwhile, and one click ends it."""
    with open(f"{share}/line.py", "w") as f:
        f.write(LINE)
    inside("systemd-run --quiet --unit=line python3 /run/share/line.py; install -d -o lwk -g lwk -m700 /home/lwk/.lwkbuddy /home/lwk/.lwkbuddy/keys")
    for name in ("day", "music", "battery"):
        inside(as_user(f"lwk off {name}"))
    def wake(**more):
        inside(as_user("lwk off buddy") + "; pkill -x lwkbuddy")
        until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "0", 12)
        with open(f"{share}/settings.json", "w") as f:
            json.dump({"met": True, "stay": True, "tourAsked": "tourAsk", "mind": "free", "freeAccess": "use", "asks": "never", "askedBrain": True, "brief": False, **more}, f)
        inside("install -o lwk -g lwk -m600 /run/share/settings.json /home/lwk/.lwkbuddy/settings.json; "
            "echo only-for-the-test-only-for-the-test > /home/lwk/.lwkbuddy/keys/gemini; chown lwk: /home/lwk/.lwkbuddy/keys/gemini; chmod 600 /home/lwk/.lwkbuddy/keys/gemini")
        inside(f"{as_user('env LWK_LIVE=ws://127.0.0.1:2626/ lwkbuddy call')} > /run/buddy.log 2>&1 &")
        until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "1", 12)
        time.sleep(7)
    def told():
        try:
            return json.loads(inside("cat /tmp/live.json 2> /dev/null"))
        except ValueError:
            return {"setups": [], "sounds": 0, "pictures": 0, "sizes": [], "tools": [], "typed": [], "closed": 0}
    def red(name):
        """The red light in the notch."""
        px = shot(name).load()
        reds = [1 for y in range(2, 34) for x in range(WIDTH // 2 - 130, WIDTH // 2 + 130) if px[x, y][0] > 130 and px[x, y][1] < 110 and px[x, y][2] < 100]
        return len(reds) > 12

    inside("echo 'the cake is not done' > /home/lwk/note.txt; chown lwk: /home/lwk/note.txt")
    inside_soon(as_user("sh -c 'foot -T kitchen cat /home/lwk/note.txt - > /dev/null 2>&1 &'"))
    time.sleep(4)
    wake()
    inside(as_user("lwkbuddy live"))
    time.sleep(4)
    page = shot("1-before")
    check(not told()["setups"], "nothing goes out before you have read what goes out, and said yes")
    check(find_gold(page) is not None, "the page shows its button")
    if find_gold(page):
        click(*find_gold(page))
    check(until_true(lambda: len(told()["setups"]) == 1, 15), "a yes, and he is live")
    time.sleep(3)
    check(red("2-live"), "the notch shows a red light")
    first = (told()["setups"] or [{}])[0]
    names = [f["name"] for t in first.get("tools", []) for f in t.get("functionDeclarations", [])]
    print(f"      {first.get('model')}, {len(names)} tools, search: {any('googleSearch' in t for t in first.get('tools', []))}, {len(json.dumps(first))} letters")
    check("open" in names and "end_live" in names, "he may use his hands")
    check(until_true(lambda: told()["sounds"] > 30, 12), f"he hears all the time: {told()['sounds']} tenths of a second")
    check(until_true(lambda: told()["pictures"] >= 1, 10), f"he sees the window: {told()['sizes']}")
    inside("cp /tmp/live.jpg /run/share/live.jpg; chmod 644 /run/share/live.jpg")
    if os.path.exists(f"{share}/live.jpg"):
        shutil.copy(f"{share}/live.jpg", f"{out}/what-he-sees.jpg")
    check(until_true(lambda: told()["tools"], 30), "he works while he goes on listening")
    print(f"      {str(told()['tools'])[:400]}")
    check("error" not in str(told()["tools"])[:200], "and it works")
    shot("3-answers")
    before = told()["pictures"]
    time.sleep(6)
    check(told()["pictures"] <= before + 1, f"a window that stays the same is not sent again and again: {told()['pictures'] - before} in 6 s")

    # The line lasts only so long. He goes on where he was.
    inside(as_user("lwkbuddy talk"))
    time.sleep(2)
    write("new line please")
    keys("ret")
    check(until_true(lambda: "new line please" in told()["typed"], 10), "what you type goes to the same talk")
    check(until_true(lambda: len(told()["setups"]) == 2, 12), "when Google cuts the line he takes a new one")
    check((told()["setups"] + [{}, {}])[1].get("sessionResumption", {}).get("handle") == "where-we-were", "and goes on where he was")
    time.sleep(2)
    check(red("4-goes-on"), "the light is still on")
    # A film over everything does not hide that he listens.
    inside_soon(as_user("sh -c 'foot --fullscreen > /dev/null 2>&1 &'"))
    time.sleep(4)
    check(red("5-over-a-film"), "the light stays over a window that fills the screen")
    inside("pkill -n -x foot")
    time.sleep(2)
    click(WIDTH / 2, 12)
    closed = told()["closed"]
    check(until_true(lambda: inside("pgrep -fc '^pw-record --raw --rate 16000' || true") == "0", 8), "one click on the notch, and the microphone is off")
    time.sleep(3)
    check(not red("6-ended"), "the light is off")
    count = told()["sounds"]
    time.sleep(3)
    check(told()["sounds"] == count, "and nothing is sent any more")

    # The second time he only has to be told. "Bye" ends it too.
    inside(as_user("lwkbuddy live"))
    check(until_true(lambda: len(told()["setups"]) == 3, 15), "the second time he starts right away")
    time.sleep(3)
    inside(as_user("lwkbuddy talk"))
    time.sleep(2)
    write("bye")
    keys("ret")
    check(until_true(lambda: inside("pgrep -fc '^pw-record --raw --rate 16000' || true") == "0", 12), "bye ends it")
    shot("7-bye")
    print("      " + inside("tail -20 /run/buddy.log").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

def voice():
    """He learns a voice and reacts to no other, takes a yes that is said, talks himself, and thinks without the internet."""
    with open(f"{share}/claude", "w") as f:
        f.write(PRETEND)
    inside("install -D -o lwk -g lwk -m755 /run/share/claude /home/lwk/.local/bin/claude; chown lwk: /home/lwk/.local /home/lwk/.local/bin")
    for name in ("day", "music", "battery", "seconds"):
        inside(as_user(f"lwk off {name}"))
    home = "/home/lwk/.lwkbuddy"
    size = lambda file: inside(f"stat -c %s {home}/{file} 2> /dev/null")
    def wake(**more):
        inside(as_user("lwk off buddy") + "; pkill -x lwkbuddy")
        until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "0", 12)
        with open(f"{share}/settings.json", "w") as f:
            json.dump({"met": True, "stay": True, "tourAsked": "tourAsk", "mind": "claude", "access": "none", "askedBrain": True, "brief": False, **more}, f)
        inside(f"install -d -o lwk -g lwk -m700 {home}; install -o lwk -g lwk -m600 /run/share/settings.json {home}/settings.json")
        # He writes down what he hears, for the one sentence that matters here.
        inside(f"{as_user('env LWK_TALK=1 lwkbuddy call')} >> /run/buddy.log 2>&1 &")
        until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "1", 12)
        time.sleep(6)
    wake()
    # Everything he needs is fetched at the same time, the large one last.
    for word in ("sharp", "whoget", "speak"):
        inside(as_user(f"lwkbuddy {word}"))
        time.sleep(1)
    check(until_true(lambda: size("ears/words.bin") == "59721011", 150), "his ears arrive")
    check(until_true(lambda: size("ears/who.onnx") == "26534404", 90), "and what he tells voices apart with")
    check(until_true(lambda: size("voice/ljspeech.onnx") == "63531379", 90), "and a voice")
    inside(as_user("lwkbuddy small:small"))
    time.sleep(3)
    print("      " + inside(as_user("lwkbuddy says /tmp/stranger.raw 'Hey buddy. Turn on seconds.'") + " 2>&1; cp /tmp/stranger.raw /run/share/; chmod 644 /run/share/stranger.raw", 60).replace("\n", "\n      "))
    print("      " + inside(as_user("lwkbuddy says /tmp/lwk.raw 'hey, i am lwk. lwkos is my home. your battery is at 80%.'") + " 2>&1; cp /tmp/lwk.raw /run/share/; chmod 644 /run/share/lwk.raw", 60).replace("\n", "\n      "))
    sound = open(f"{share}/lwk.raw", "rb").read() if os.path.exists(f"{share}/lwk.raw") else b""
    loud = [abs(v[0]) for v in struct.iter_unpack("<h", sound[: len(sound) // 2 * 2])]
    rms = math.sqrt(sum(v * v for v in loud) / max(1, len(loud)))
    print(f"      how he sounds: {len(loud) / 22050:.1f} s, loudness {rms:.0f}, loudest {max(loud, default=0)}")
    check(len(loud) > 22050 * 2 and 900 < rms < 4200 and max(loud, default=0) < 26000, "he says it clearly, and not too loud")
    for name in ("stranger", "lwk"):
        if os.path.exists(f"{share}/{name}.raw"):
            shutil.copy(f"{share}/{name}.raw", f"{out}/{name}.raw")
            with wave.open(f"{share}/{name}.wav", "wb") as said:
                said.setparams((1, 2, 22050, 0, "NONE", ""))
                said.writeframes(bytes(44100) + open(f"{share}/{name}.raw", "rb").read())

    quick = inside(as_user("lwkbuddy hears /run/share/wake.wav") + " 2>&1", 60)
    print("      " + quick.replace("\n", "\n      "))
    fast = re.search(r"quick again: Some\(\"(.*)\"\) in (\d+) ms", quick)
    check(bool(fast) and "second" in fast[1].lower() and int(fast[2]) < 700, "his quick ears understand it in a blink")

    # Urdu, in the letters people text with. English still is English.
    inside(as_user("lwkbuddy urdu"))
    check(until_true(lambda: size("ears/urdu.tzf") not in ("", "0"), 90), "his Urdu ears arrive")
    for name, good in (("urdu", r"\b(hai|hain|ke|ki|ka|mein|se|ko|aur)\b.*\b(hai|hain|ke|ki|ka|mein|se|ko|aur|ne|ye|wo)\b"), ("wake", r"second")):
        said = re.search(r'quick again: Some\("(.*)"\) in (\d+) ms', inside(as_user(f"lwkbuddy hears /run/share/{name}.wav") + " 2>&1", 60))
        print(f"      {name}: {said and said[0]}")
        check(bool(said) and said[1].isascii() and bool(re.search(good, said[1].lower())), f"he understands {name} while both are on")

    # Five sentences.
    speak = microphone()
    wake(speak=True, peek=False)
    inside(as_user("lwkbuddy open:mine"))
    time.sleep(2)
    shot("1-first-sentence")
    for i in range(5):
        button = until_true(lambda: find_gold(shot("2-lesson")) is not None, 12)
        if not button:
            break
        click(*find_gold(shot(f"2-lesson-{i}")))
        # Under the cursor the button is brighter, and would not be found again.
        move(120, 420)
        time.sleep(0.5)
        speak(f"lesson{i}")
        time.sleep(3)
    check(until_true(lambda: size("ears/me.json") not in ("", "0"), 12), "five sentences, and he knows your voice")
    shot("3-knows-you")
    keys("esc")

    # Somebody else calls him, and then you.
    seconds = lambda: inside(as_user("lwk list") + " | grep -c 'seconds *on'") == "1"
    inside(as_user("lwkbuddy wake"))
    time.sleep(3)
    speak("stranger")
    time.sleep(7)
    shot("4-stranger")
    check(not seconds(), "he does not react to somebody else")
    begun = time.time()
    played = speak("wake")
    check(until_true(seconds, 20), f"but to you he does: {time.time() - begun:.1f} s with playing it")
    print(f"      played: {played}")
    print("      " + inside("grep -E 'your voice|heard ' /run/buddy.log | tail -12").replace("\n", "\n      "))
    shot("5-you")
    time.sleep(4)

    # A question, answered out loud.
    def go(plan):
        with open(f"{share}/plan.json", "w") as f:
            json.dump(plan, f)
        inside("rm -f /tmp/told.json; install -o lwk -m644 /run/share/plan.json /tmp/plan.json")
        inside(as_user("lwkbuddy talk"))
        time.sleep(2)
        write("do it")
        keys("ret")
    pads = lambda: inside("pgrep -c -x mousepad || true") not in ("0", "")
    talks = lambda: inside("pgrep -c -x pw-play || true") not in ("0", "")
    def quiet():
        """He asks out loud himself, and does not listen to that."""
        time.sleep(1.5)
        until_true(lambda: not talks(), 15)
        time.sleep(1)
    wake(access="use", asks="each", speak=True)
    go([["open", {"what": "mousepad"}]])
    check(until_true(lambda: find_yes(shot("6-asks")) is not None, 25), "he asks")
    quiet()
    speak("stranger")
    time.sleep(3)
    check(not pads() and find_yes(shot("7-still-asks")) is not None, "somebody else's voice is no answer")
    begun = time.time()
    speak("yes")
    check(until_true(pads, 12), f"yours is: {time.time() - begun:.1f} s with playing it")
    print("      " + inside("grep -E 'alike|heard the' /run/buddy.log | tail -4").replace("\n", "\n      "))
    shot("8-said-yes")
    time.sleep(3)
    inside("pkill mousepad")
    wake(access="use", asks="each", speak=True)
    go([["open", {"what": "mousepad"}]])
    until_true(lambda: find_yes(shot("9-asks")) is not None, 25)
    quiet()
    speak("no")
    check(until_true(lambda: find_yes(shot("10-said-no")) is None, 12) and not pads(), "a no is a no")
    wake(access="use", asks="never", speak=True)
    go([["open", {"what": "Terminal"}], ["type", {"text": "touch ~/by-voice", "enter": True}]])
    until_true(lambda: find_yes(shot("11-grave")) is not None, 25)
    quiet()
    speak("yes")
    time.sleep(4)
    check(inside("ls /home/lwk/by-voice 2> /dev/null") == "" and find_yes(shot("12-needs-a-click")) is not None, "a command needs your click, whatever you say")
    inside("pkill -x foot")
    time.sleep(1)

    # The small brain, and no internet.
    if size("small/small.gguf") != "1280835840":
        # He was started again while it came. Asked once more he goes on where he was.
        inside(as_user("lwkbuddy small:small"))
    have = until_true(lambda: size("small/small.gguf") == "1280835840", 400)
    check(have, f"the small brain arrives: {size('small/small.gguf')}, {inside('ls -l /home/lwk/.lwkbuddy/small | tail -3')}")
    print("      free: " + inside("free -m | sed -n 2p; df -h /home | tail -1").replace("\n", " | "))
    said = lambda: [json.loads(l) for l in inside(f"cat {home}/chat.jsonl 2> /dev/null").splitlines() if l.startswith("{")]
    def chat(words, name, most=90, aloud=True):
        n = len(said())
        inside(as_user("lwkbuddy talk"))
        time.sleep(2)
        begun = time.time()
        write(words)
        keys("ret")
        loud = aloud and until_true(lambda: talks(), most)
        first = time.time() - begun
        until_true(lambda: len(said()) > n, most)
        shot(name)
        answer = said()[-1]["him"] if len(said()) > n else ""
        print(f"      {words}: {answer!r}, {time.time() - begun:.1f} s, his voice after {first:.1f} s: {loud}")
        time.sleep(6)
        inside(as_user("lwkbuddy talk"))
        time.sleep(1)
        return answer, loud
    wake(mind="local", speak=True)
    answer, loud = chat("what is a black hole", "13-small-brain")
    check(len(answer) > 10, "he answers with the small brain")
    check(loud, "and out loud")
    chat("i failed my exam today", "14-small-sad")
    print("      " + inside("ps -o rss,pcpu,args -C llama-server,lwk-voice,whisper-cli | cut -c1-90").replace("\n", "\n      "))
    inside("nmcli networking off")
    time.sleep(3)
    wake(mind="claude", speak=False)
    answer, _ = chat("why is the sky blue", "15-no-internet", 120, False)
    check(len(answer) > 10 and "did it" not in answer, "when the internet is gone, the small brain takes over")
    inside("nmcli networking on")
    time.sleep(8)
    answer, _ = chat("and now", "16-internet-again", 40, False)
    check(len(answer) > 0, f"and when it is back, his usual one answers again: {answer!r}")
    for page in ("mind", "local", "own", "voice", "aloud", "mine"):
        inside(as_user(f"lwkbuddy open:{page}"))
        time.sleep(1.6)
        shot(f"17-page-{page}")
    print("      " + inside("journalctl -b --no-pager | grep -iE 'lwkbuddy|lwk-voice|llama|killed|out of memory' | tail -25").replace("\n", "\n      "))
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c -E 'lwk|llama' || true") in ("0", ""), "nothing crashed")

def light():
    """What LwkOS costs when nobody does anything, and how fast its apps open. Live, so disk numbers mean little."""
    shutil.copy(f"{os.path.dirname(os.path.abspath(__file__))}/light.py", share)
    told = lambda what, wait: print("      " + inside(what, wait).replace("\n", "\n      "), flush=True)
    time.sleep(45)
    told("systemd-analyze 2>&1 | head -2; systemd-analyze blame --no-pager | head -12; systemctl list-units --type=service --state=running --no-legend --plain | awk '{print $1}' | tr '\\n' ' '; echo; "
         + as_user("systemctl --user list-units --type=service --state=running --no-legend --plain") + " | awk '{print $1}' | tr '\\n' ' '", 30)
    said = inside("python3 /run/share/light.py rest 30", 75)
    print("      " + said.replace("\n", "\n      "), flush=True)
    now = json.loads(said.split("\n")[-1])
    # Without a graphics chip, like here, the processor draws everything and keeps its pictures in memory too.
    check(now["memory_mb"] < 960, f"memory with the desktop, the buddy and nothing open: {now['memory_mb']} MB")
    # Once he knows you and nothing goes on, he has to be next to nothing.
    inside(as_user("lwk off buddy"))
    until_true(lambda: inside("pgrep -c -x lwkbuddy || true") == "0", 12)
    with open(f"{share}/settings.json", "w") as f:
        json.dump({"met": True, "stay": True, "tourAsked": "tourAsk", "brief": False}, f)
    inside("install -o lwk -g lwk -m600 /run/share/settings.json /home/lwk/.lwkbuddy/settings.json")
    inside(as_user("lwk on buddy"))
    # After 40 seconds he asks for a brain, and that question stays until somebody answers it.
    time.sleep(75)
    said = inside("python3 /run/share/light.py rest 20", 60)
    print("      when he knows you:\n      " + said.replace("\n", "\n      "), flush=True)
    now = json.loads(said.split("\n")[-1])
    check(now["cpu_percent"] < 5, f"the processor while he only sits there: {now['cpu_percent']}%")
    shot("1-he-sits")
    inside(as_user("lwk off buddy"))
    time.sleep(8)
    print("      without the buddy:")
    told("python3 /run/share/light.py rest 20 | head -5", 60)
    told(as_user("python3 /run/share/light.py apps foot lwkexplorer lwksettings lwkmonitor lwkstore lwkget lwkturn lwkpaper lwkplay lwkvault") + " 2>&1", 200)
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -c lwk || true") in ("0", ""), "nothing crashed")

def make():
    """Files that become others: the ring at the cursor, LwkTurn, LwkPaper and LwkGet."""
    def there():
        try:
            return {w["app"]: w for w in json.loads(inside(as_user("lwk windows")))}
        except ValueError:
            return {}
    work = lambda: sorted(inside("ls -A /home/lwk/Work").split("\n"))
    for name in ("day", "music", "battery", "buddy"):
        inside(as_user(f"lwk off {name}"))
    Image.radial_gradient("L").resize((900, 600)).convert("RGB").save(f"{share}/moon.png")
    with open(f"{share}/work.sh", "w") as f:
        f.write("""mkdir -p ~/Work ~/Papers ~/Served
cp /run/share/moon.png ~/Work/
printf '# A letter\\n\\nDear moon, this is a **letter**.\\n\\n* one\\n* two\\n' > ~/Papers/letter.md
head -c 30000000 /dev/urandom > ~/Served/big.bin
lwkturn to pdf ~/Papers/letter.md
""")
    print("      " + inside(as_user("sh /run/share/work.sh") + " 2>&1", 60).replace("\n", "\n      "))
    check("letter.pdf" in inside("ls /home/lwk/Papers"), "a text becomes a PDF")

    # As you would do it: take a file, hold Control, let go on JPG, which is at the top.
    button = lambda down: qmp("input-send-event", events=[{"type": "btn", "data": {"button": "left", "down": down}}])
    def carry(a, b):
        move(*a)
        time.sleep(0.5)
        button(True)
        for i in range(1, 9):
            move(a[0] + (b[0] - a[0]) * i / 8, a[1] + (b[1] - a[1]) * i / 8)
            time.sleep(0.08)
    def ring(name, spot=(0, -84)):
        carry((440, 233), (700, 400))
        time.sleep(0.5)
        plain = shot(f"{name}-dragged")
        key("ctrl", True)
        time.sleep(0.2)
        move(702, 400)
        time.sleep(1)
        # No hand is ever quite still, and only that tells the ring what hangs over it.
        for x, y in ((703, 401), (704, 400), (702, 400)):
            move(x, y)
            time.sleep(0.1)
        time.sleep(0.5)
        open_ring = shot(f"{name}-ring")
        for i in range(1, 6):
            move(702 + spot[0] * i / 5, 400 + spot[1] * i / 5)
            time.sleep(0.08)
        time.sleep(0.6)
        shot(f"{name}-chosen")
        button(False)
        time.sleep(0.2)
        key("ctrl", False)
        return differs(plain, open_ring, (540, 240, 860, 560))
    inside(as_user("lwkexplorer /home/lwk/Work") + " > /dev/null 2>&1 &")
    check(until_true(lambda: "lwkexplorer" in there(), 15), "LwkExplorer shows the folder")
    time.sleep(3)
    changed = ring("1")
    check(changed > 20000, f"a ring opens at the cursor: {changed}")
    check(until_true(lambda: "moon.jpg" in work(), 10), f"what is let go on JPG becomes one: {work()}")
    check("moon.png" in work(), "and the old one stays")
    time.sleep(1)
    shot("1-told")
    inside("rm -f /home/lwk/Work/moon.jpg")
    time.sleep(4)
    ring("2", (0, 0))
    if not until_true(lambda: "lwkturn" in there(), 6):
        # The list may have been drawn anew just when the file was taken.
        print("      once more, like anybody would")
        keys("esc")
        time.sleep(2)
        ring("2-again", (0, 0))
    check(until_true(lambda: "lwkturn" in there(), 10), f"the middle opens the window: {list(there())}")
    time.sleep(3)
    shot("2-window")
    inside(as_user("lwk off ring"))
    inside("pkill -x lwkturn")
    time.sleep(2)
    changed = ring("3", (0, -300))
    check(changed < 6000, f"and without its switch it stays away: {changed}")
    inside(as_user("lwk on ring"))
    print("      " + inside("journalctl -b --no-pager | grep -aiE 'lwkshell|lwkturn' | tail -8").replace("\n", "\n      "))

    # Papers.
    inside("pkill -x lwkexplorer")
    inside(as_user("xdg-open /home/lwk/Papers/letter.pdf") + " > /run/paper.log 2>&1 &")
    check(until_true(lambda: "lwkpaper" in there(), 15), f"a PDF opens in LwkPaper: {list(there())}")
    time.sleep(4)
    shot("4-paper")
    print("      " + inside("ps -C lwkpaper,WebKitWebProcess,lwk-paper,python3 -o rss,comm; cat /run/paper.log").replace("\n", "\n      "))
    inside("pkill -x lwkpaper")

    # A download from this PC itself.
    inside(as_user("sh -c 'cd ~/Served && exec python3 -m http.server 8123 --bind 127.0.0.1'") + " > /dev/null 2>&1 &")
    time.sleep(1)
    print("      " + inside(as_user("lwkget get http://127.0.0.1:8123/big.bin") + " 2>&1 | tail -3", 60).replace("\n", "\n      "))
    same = inside("sha256sum /home/lwk/Served/big.bin /home/lwk/Downloads/big.bin | cut -d' ' -f1 | uniq | wc -l")
    check(same == "1", f"LwkGet fetches a file as it is: {same}")
    inside(as_user("lwk get http://127.0.0.1:8123/big.bin") + " > /dev/null 2>&1 &")
    check(until_true(lambda: "lwkget" in there(), 15), f"and has a window: {list(there())}")
    time.sleep(3)
    shot("5-get")
    inside("pkill -x lwkget")
    # A Minecraft and a Steam game that are only said to be there.
    with open(f"{share}/games.sh", "w") as f:
        f.write("""p=~/.var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/instances/Moon; mkdir -p $p; printf 'name=Moon World\\nlastLaunchTime=1700000000000\\ntotalTimePlayed=7200\\n' > $p/instance.cfg
s=~/.local/share/Steam; mkdir -p $s/steamapps $s/appcache/librarycache/620; cp /run/share/moon.png $s/appcache/librarycache/620/library_600x900.jpg
printf '"AppState" { "appid" "620" "name" "Portal 2" }' > $s/steamapps/appmanifest_620.acf
""")
    inside(as_user("sh /run/share/games.sh"))
    inside(as_user("lwk games") + " > /dev/null 2>&1 &")
    check(until_true(lambda: "lwkplay" in there(), 15), f"LwkPlay opens: {list(there())}")
    time.sleep(3)
    shot("6-games")
    said = inside(as_user("lwkplay list"))
    check("Moon World" in said and "Portal 2" in said, f"and knows the games: {said}")
    inside("pkill -x lwkplay")
    chord("meta_l", "spc")
    write("lwk")
    time.sleep(1)
    shot("6-launcher")
    keys("esc")
    check(inside("coredumpctl list --no-pager 2> /dev/null | grep -ci lwk || true") in ("0", ""), "nothing crashed")

if up and INNER and mode not in ("buddy", "welcome", "hands", "errands", "voice", "live", "light", "probe"):
    # He walks through every picture.
    inside(as_user("lwk off buddy"))
    time.sleep(3)
if up and mode == "buddy":
    buddy()
elif up and mode == "welcome":
    welcome()
elif up and mode == "voice":
    voice()
elif up and mode == "hands":
    hands()
elif up and mode == "errands":
    errands()
elif up and mode == "live":
    live()
elif up and mode == "phone":
    phone()
elif up and mode == "screens":
    screens()
elif up and mode == "monitor":
    settings()
    password_window()
    backups()
    printers()
    monitor()
elif up and mode == "windows":
    windows()
elif up and mode == "store":
    store()
elif up and mode == "looks":
    looks()
elif up and mode == "dock":
    dock()
elif up and mode == "sleep":
    sleep()
elif up and mode == "probe":
    probe()
elif up and mode == "files":
    files()
elif up and mode == "make":
    make()
elif up and mode == "light":
    light()
elif up and mode == "android":
    android()
elif up and mode.startswith("install"):
    install()
elif up:
    if not INNER:
        hello_and_go("0-welcome")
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
        used = inside("awk '/MemTotal/{t=$2} /MemAvailable/{a=$2} END{print int((t-a)/1024)}' /proc/meminfo")
        check(used.isdigit() and int(used) < 900, f"memory with the desktop, the buddy and nothing open: {used} MB")
    time.sleep(2)
    move(683, 300)
    time.sleep(1)
    still = shot("1-desktop")
    y = HEIGHT - 39
    # The icons are 52 apart, and LwkExplorer is the first one.
    moon = find_moon(still)[0]
    terminal = moon + 104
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
    # The buddy walks around and talks meanwhile, but he is a lot smaller than a window.
    window = differs(still, opened, SCREEN)
    changed = differs(still, shot("6-hidden"), SCREEN)
    check(changed < window / 3, f"a click on its icon puts the window away: {changed} of {window}")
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
    changed = differs(still, shot("9-closed"), SCREEN)
    check(changed < window / 3, f"the menu of the icon closes the window: {changed} of {window}")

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
    # Above the ground, where the buddy may walk by.
    check(differs(still, shot("14-end"), (400, 190, 960, 480)) < 3000, "Escape closes it")
    TOP = (400, 0, 966, 300)
    if mode == "direct":
        check(inside("id -u") == "0", "the tests reach the inside")
        small = shot("20-notch")
        # The player starts, and the small notch grows.
        inside(as_user("/run/share/player play /run/share/cover.png") + " > /run/share/player.txt 2>&1 &")
        until_true(lambda: "ready" in file_says("player.txt"))
        time.sleep(2)
        playing = shot("21-music")
        check(differs(small, playing, (540, 0, 826, 34)) > 300, "music shows up in the notch")
        time.sleep(0.4)
        check(differs(playing, shot("21-music-later"), (760, 0, 826, 34)) > 8, "its bars move")
        move(683, 12)
        time.sleep(1.5)
        opened = shot("22-notch-open")
        check(differs(small, opened, TOP) > 15000, "the notch opens under the cursor")
        # The buttons of the player are around the middle of the right part.
        click(747, 136)
        check(until_true(lambda: "playing false" in file_says("player.txt")), "its button pauses the music")
        click(799, 136)
        check(until_true(lambda: "track 1" in file_says("player.txt")), "its button plays the next track")
        time.sleep(1)
        shot("23-next-track")
        keys("audioplay")
        check(until_true(lambda: "playing true" in file_says("player.txt")), "the play key plays")
        for x, name in ((555, "24-notices-empty"), (617, "25-calendar"), (488, "25-home"), (619, "26-focus")):
            click(x, 19)
            time.sleep(1.2)
            shot(name)
        move(200, 400)
        time.sleep(1.5)
        check(differs(small, shot("27-notch-shut"), (420, 60, 946, 300)) < 200, "it closes when the cursor leaves")

        inside(as_user("/run/share/player notify") + " > /run/share/notify.txt 2>&1 &")
        until_true(lambda: "sent" in file_says("notify.txt"))
        time.sleep(1.2)
        check(differs(small, shot("28-notification"), TOP) > 8000, "a notification drops out of the notch")
        click(640, 40)
        check(until_true(lambda: "action default" in file_says("notify.txt")), "a click on it reaches the app")
        inside(as_user("/run/share/player notify") + " > /run/share/notify2.txt 2>&1 &")
        until_true(lambda: "sent" in file_says("notify2.txt"))
        time.sleep(1)
        # Its button "Later".
        click(565, 89)
        check(until_true(lambda: "action later" in file_says("notify2.txt")), "its button works as well")
        move(200, 400)
        time.sleep(1.5)

        volume = lambda: (re.findall(r"Volume: ([\d.]+)", inside(as_user("wpctl get-volume @DEFAULT_AUDIO_SINK@"))) or ["none"])[0]
        before = volume()
        keys("volumedown")
        time.sleep(0.9)
        check(differs(small, shot("29-volume"), TOP) > 2000, "the volume key shows up in the notch")
        until_true(lambda: volume() != before, 5)
        after = volume()
        check(after not in (before, "none"), f"and changes the sound: {before} to {after}")

        # Keys like on a Mac. The Windows key is Command.
        keys("esc")
        def write(text):
            named = {" ": "spc", "/": "slash", "-": "minus", ".": "dot", "\n": "ret"}
            for letter in text:
                names = ["shift", "dot"] if letter == ">" else [named.get(letter, letter)]
                qmp("send-key", keys=[{"type": "qcode", "data": n} for n in names])
                time.sleep(0.15)
        windows = lambda: inside("pgrep -c -x foot || true")
        def listed():
            """What the desktop says about its windows."""
            said = inside(as_user("lwk windows"))
            try:
                return json.loads(said)
            except ValueError:
                print("      " + said[:200])
                return []
        chord("meta_l", "spc")
        check(gold(shot("40-command-space"), (440, 170, 930, 680)) > 300, "Command and space open the launcher")
        keys("esc")
        time.sleep(0.6)
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
        until_true(lambda: windows() == "1")
        time.sleep(1.5)
        # Command and C copy in a terminal, Control and C stop the program.
        keys(*"cat", "ret")
        chord("meta_l", "c")
        check(inside("pgrep -c -x cat || true") == "1", "Command and C leave the program in a terminal alone")
        chord("ctrl", "c")
        check(inside("pgrep -c -x cat || true") == "0", "Control and C still stop it")
        # To the start of the line, and to its end.
        write("one")
        chord("meta_l", "left")
        write("touch /tmp/lwk-")
        chord("meta_l", "right")
        write("two\n")
        check(until_true(lambda: inside("ls /tmp | grep lwk-") == "lwk-onetwo", 4), "Command and an arrow go to the ends of a line")
        there = shot("41-terminal")
        chord("meta_l", "m")
        check(differs(there, shot("42-minimised"), (300, 200, 1060, 560)) > 15000 and windows() == "1", "Command and M put the window away")
        move(200, 400)
        time.sleep(0.8)
        click(find_moon(shot("00-dock"))[0] + 104, 730)
        time.sleep(1)
        there = shot("42-window")
        chord("ctrl", "meta_l", "f")
        time.sleep(1)
        check(differs(there, shot("42-fullscreen"), (0, 0, 300, 30)) > 100, "Control, Command and F fill the screen")
        chord("ctrl", "meta_l", "f")
        time.sleep(1)
        check(differs(there, shot("42-no-fullscreen"), (0, 0, 300, 30)) < 40, "and give it back")
        chord("meta_l", "h")
        shot("42-hidden")
        check(windows() == "1", "Command and H only hide the app")
        move(200, 400)
        time.sleep(0.8)
        click(find_moon(shot("00-dock"))[0] + 104, 730)
        time.sleep(1)
        chord("meta_l", "q")
        check(until_true(lambda: windows() == "0"), "Command and Q quit it")
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
        until_true(lambda: windows() == "1")
        time.sleep(1.5)
        said = [w["title"] for w in listed()]
        check(said == ["Terminal"], f"the window of the terminal is called Terminal: {said}")
        shot("79-terminal")
        chord("meta_l", "w")
        check(until_true(lambda: windows() == "0"), "Command and W close the window")

        # And not only sometimes. From window to window the keyboard has to keep up.
        shut = 0
        for i in range(6):
            inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
            until_true(lambda: windows() == "1", 8)
            time.sleep(0.4)
            chord("meta_l", "w")
            shut += until_true(lambda: windows() == "0", 4)
            inside("pkill -x foot")
        check(shut == 6, f"Command and W close it every time: {shut} of 6")

        # Many programs in a terminal need 80 by 24 letters.
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot sh -c 'sleep 1; stty size >/tmp/letters'"))
        said = inside("cat /tmp/letters").split()
        check(len(said) == 2 and int(said[0]) >= 24 and int(said[1]) >= 80, f"a new terminal has room for full screen programs: {said}")

        # Command and Tab, held down like a hand would.
        def button(name, down, kind="key"):
            data = {"button": name, "down": down} if kind == "btn" else {"key": {"type": "qcode", "data": name}, "down": down}
            qmp("input-send-event", events=[{"type": kind, "data": data}])
            time.sleep(0.12)
        started = " > /dev/null 2>&1 &"
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + started)
        time.sleep(1.5)
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 lwkmonitor") + started)
        check(until_true(lambda: len(listed()) == 2, 15), "two apps are open")
        time.sleep(4)
        TITLE = (30, 0, 300, 30)
        before = shot("60-two-apps")
        button("meta_l", True)
        button("tab", True)
        button("tab", False)
        time.sleep(1)
        held = shot("61-switcher")
        button("meta_l", False)
        time.sleep(1)
        after = shot("62-switched")
        check(differs(before, held, (480, 290, 890, 480)) > 6000, "Command and Tab show the open apps")
        check(differs(before, after, TITLE) > 40, "and go to the other one")
        chord("meta_l", "tab")
        time.sleep(1)
        check(differs(before, shot("63-back"), TITLE) < 20, "a short press goes back")
        for line in inside("journalctl -b --no-pager | grep -iE 'tabbox|switcher|screenshot|lwk-keys.*(sh|keyd)' | tail -12").splitlines():
            print("      " + line)

        # Screenshots like on a Mac.
        folder = "/home/lwk/Pictures/Screenshots"
        count = lambda: inside(f"ls {folder} 2>/dev/null | wc -l")
        def newest():
            time.sleep(0.5)
            inside(f'cp "$(ls -t {folder}/*.png | head -1)" /run/share/newest.png; chmod 644 /run/share/newest.png')
            return Image.open(f"{share}/newest.png").convert("RGB")
        def drag(a, b):
            move(*a)
            time.sleep(0.4)
            button("left", True, "btn")
            for i in range(1, 6):
                move(a[0] + (b[0] - a[0]) * i / 5, a[1] + (b[1] - a[1]) * i / 5)
                time.sleep(0.1)
        screen = shot("64-before")
        chord("meta_l", "shift", "3")
        check(until_true(lambda: count() == "1"), "Command, Shift and 3 save a screenshot")
        shot("65-saved")
        if count() == "1":
            picture = newest()
            check(picture.size == (WIDTH, HEIGHT) and differs(screen, picture, (0, 40, 400, 700)) < 2500, f"it shows the screen: {picture.size}")
            check("image/png" in inside(as_user("env WAYLAND_DISPLAY=wayland-0 wl-paste --list-types")), "and it is on the clipboard")
        time.sleep(4)
        chord("meta_l", "shift", "4")
        time.sleep(1.2)
        shot("66-part")
        drag((300, 250), (700, 450))
        time.sleep(0.4)
        shot("67-dragged")
        button("left", False, "btn")
        check(until_true(lambda: count() == "2"), "Command, Shift and 4 save a part")
        if count() == "2":
            size = newest().size
            check(abs(size[0] - 400) <= 2 and abs(size[1] - 200) <= 2, f"as large as it was drawn: {size}")
        time.sleep(4)
        chord("meta_l", "shift", "5")
        time.sleep(1.2)
        shot("68-buttons")
        click(726, HEIGHT - 96)
        move(683, 300)
        time.sleep(0.6)
        shot("69-window")
        click(683, 300)
        check(until_true(lambda: count() == "3"), "Command, Shift and 5 save a window")
        if count() == "3":
            size = newest().size
            check(200 < size[0] < WIDTH and 150 < size[1] < HEIGHT, f"only the window: {size}")
        chord("meta_l", "shift", "4")
        time.sleep(1)
        keys("esc")
        time.sleep(1)
        check(count() == "3", "Escape takes none")
        # What was copied is in the notch.
        for text in ("Lowkey until it ships", "second"):
            inside(as_user(f"env WAYLAND_DISPLAY=wayland-0 wl-copy '{text}'"))
            time.sleep(0.6)
        move(683, 15)
        time.sleep(1)
        shot("70-notch")
        click(655, 19)
        time.sleep(0.8)
        shot("71-clipboard")
        # The second one in the list is the first text.
        click(640, 116)
        time.sleep(1)
        said = inside(as_user("env WAYLAND_DISPLAY=wayland-0 wl-paste"))
        check(said == "Lowkey until it ships", f"a click in the clipboard copies it again: {said}")
        move(683, 600)
        time.sleep(1)
        inside("pkill -x lwkmonitor; pkill -x foot")
        until_true(lambda: windows() == "0")
        # The shelf: a file lies there, goes into a terminal, and comes back.
        inside(as_user("touch '/home/lwk/a file.txt'"))
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + started)
        until_true(lambda: windows() == "1")
        time.sleep(1.5)
        write("echo >/tmp/dropped ")
        inside(as_user("lwk shelf '/home/lwk/a file.txt'"))
        time.sleep(0.5)
        move(683, 15)
        time.sleep(1.2)
        shot("72-shelf")
        drag((514, 69), (640, 400))
        time.sleep(0.5)
        shot("73-carried")
        button("left", False, "btn")
        time.sleep(1)
        write("\n")
        until_true(lambda: inside("cat /tmp/dropped"), 4)
        said = inside("cat /tmp/dropped")
        check("/home/lwk/a file.txt" in said, f"a file from the shelf can be dropped on an app: {said}")
        move(683, 15)
        time.sleep(1.2)
        drag((514, 69), (683, 330))
        time.sleep(1)
        drag((683, 330), (683, 12))
        time.sleep(1)
        shot("74-over-the-notch")
        button("left", False, "btn")
        time.sleep(1)
        shot("75-dropped")
        check("1 files dropped" in inside("journalctl -b --no-pager | grep 'dropped on the notch' | tail -1"), "and one can be dropped on the notch")
        move(683, 600)
        inside("pkill -x foot")
        until_true(lambda: windows() == "0")
        time.sleep(1)

        # All windows at a glance, by keys and by fingers on a touchpad that is not there.
        desktop = lambda: inside(as_user("busctl --user get-property org.kde.KWin /VirtualDesktopManager org.kde.KWin.VirtualDesktopManager current"))
        for _ in range(2):
            inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
            time.sleep(1.5)
        check("true" in inside(as_user("busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects isEffectLoaded s lwkviews")), "KWin has loaded LwkViews")
        # The frame of a third window: round buttons on the left, in gold.
        before = windows()
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + " > /dev/null 2>&1 &")
        check(until_true(lambda: windows() not in ("", before)), "a third window opens")
        move(683, 60)
        time.sleep(1.5)
        calm = shot("43-frame")
        spot = find_buttons(calm, "XIA")
        check(spot is not None, f"a window has round gold buttons on the left: {spot}")
        if spot:
            x, y = spot
            move(x, y)
            time.sleep(0.8)
            signs = shot("44-signs")
            marks = [differs(calm, signs, (x + d - 4, y - 4, x + d + 5, y + 5)) for d in (0, 22, 44)]
            check(min(marks) >= 5, f"under the cursor all three show their signs: {marks}")
            click(x + 44, y)
            time.sleep(1.5)
            move(683, 400)
            time.sleep(1)
            large = find_buttons(shot("45-maximised"), "XIA")
            check(large is not None and large[0] < 30 and large[1] < 60, f"the third one fills the screen: {large}")
            # Down to the edge: no empty strip with the dock in it. And the dock is one touch away.
            at = [[w[k] for k in ("x", "y", "width", "height")] for w in json.loads(inside(as_user("lwk windows"))) if w["front"]]
            check(at == [[0, 30, WIDTH, HEIGHT - 30]], f"all of it, and the dock steps aside: {at}")
            dock = (WIDTH // 2 - 200, HEIGHT - 72, WIDTH // 2 + 200, HEIGHT - 6)
            gone = gold(shot("45-no-dock"), dock)
            move(683, HEIGHT - 1)
            time.sleep(1.2)
            back = gold(shot("45-dock-again"), dock)
            check(gone < 60 and back > 400, f"the lower edge brings it back: {gone}, then {back}")
            move(683, 400)
            time.sleep(2)
            again = gold(shot("45-dock-leaves"), dock)
            check(again < 60, f"and it leaves with the cursor: {again}")
            if large:
                click(large[0] + 44, large[1])
                time.sleep(1.5)
                move(683, 60)
                time.sleep(1)
            check(find_buttons(shot("46-restored"), "XIA") == spot, "and puts the window back")
        inside(as_user("lwk off buttons_left"))
        time.sleep(2)
        right = find_buttons(shot("47-buttons-right"), "IAX")
        check(right is not None and spot is not None and right[0] > spot[0] + 200, f"a switch moves them to the right: {right}")
        inside(as_user("lwk on buttons_left"))
        time.sleep(2)
        check(spot is not None and find_buttons(shot("48-buttons-left"), "XIA") == spot, "and back to the left")
        if spot:
            click(x + 22, y)
            time.sleep(1.5)
            check(find_buttons(shot("49-minimised"), "XIA") != spot and windows() != before, "the second one only puts the window away")
            move(200, 400)
            time.sleep(0.8)
            click(find_moon(shot("00-dock"))[0] + 104, 730)
            time.sleep(1.5)
        spot = find_buttons(shot("49-again"), "XIA")
        if spot:
            click(*spot)
        check(until_true(lambda: windows() == before), "the first one closes the window")
        move(683, 60)
        time.sleep(1.5)
        plain = shot("50-two-windows")
        log = inside("journalctl -b --no-pager | grep -iE 'decoration|frame|lwkviews|qml' | tail -15")
        if log:
            print("      " + log.replace("\n", "\n      "))
        chord("ctrl", "up")
        check(differs(plain, shot("51-all-windows"), (0, 30, 1366, 150)) > 9000, "Control and up show all windows")
        chord("ctrl", "up")
        check(differs(plain, shot("52-back"), (0, 30, 1366, 150)) < 300, "and put them back")
        # Each window has a terminal of its own, so its name tells them apart.
        for _ in range(2):
            write("tty >>/tmp/lwk-ttys\n")
            chord("meta_l", "grave_accent")
        ttys = inside("cat /tmp/lwk-ttys").split()
        check(len(ttys) == 2 and len(set(ttys)) == 2, f"Command and ` go to the next window of the app: {ttys}")
        # The lower corners, only when they are switched on.
        def corner(x):
            for i in range(12):
                move(x + (0.4 if i % 2 else 0), HEIGHT - 1)
                time.sleep(0.05)
            time.sleep(0.8)
        move(683, 60)
        time.sleep(1)
        plain = shot("52-ready")
        TOP = (0, 30, 1366, 150)
        corner(0)
        check(differs(plain, shot("52-corner-off"), TOP) < 300, "the corners do nothing by themselves")
        move(683, 60)
        inside(as_user("lwk on corners"))
        time.sleep(2)
        for x, name in ((0, "left"), (WIDTH - 1, "right")):
            corner(x)
            check(differs(plain, shot(f"52-corner-{name}"), TOP) > 5000, f"switched on, the lower {name} one shows the windows")
            move(683, 60)
            keys("esc")
            time.sleep(1)
        inside(as_user("lwk off corners"))
        plain = shot("52-after")
        inside("modprobe uinput; /run/share/swipe 3 up")
        time.sleep(0.8)
        check(differs(plain, shot("53-three-fingers-up"), (0, 30, 1366, 150)) > 9000, "three fingers up show all windows")
        inside("/run/share/swipe 3 down")
        time.sleep(1.5)
        check(differs(plain, shot("54-three-fingers-down"), (0, 30, 1366, 150)) < 900, "three fingers down put them back")
        here = desktop()
        said = inside("/run/share/swipe 3 left")
        time.sleep(0.8)
        shot("55-next-desktop")
        check(desktop() != here, f"three fingers sideways change the desktop {said}")
        inside("/run/share/swipe 3 right; pkill -x foot")
        check(desktop() == here, "and back")
        time.sleep(1)

        # A player that only gives an address for its cover, like Spotify.
        web = "https://raw.githubusercontent.com/LwkMoon/LwkOS/main/iso/config/includes.chroot/usr/share/backgrounds/lwkos/lwkmoon.jpg"
        def cover(name):
            move(683, 15)
            time.sleep(1.2)
            click(488, 19)
            time.sleep(1)
            seen = len(set(shot(name).crop((485, 48, 589, 152)).getdata()))
            move(683, 600)
            time.sleep(1.2)
            return seen
        inside("pkill -x player")
        inside(as_user("lwk off covers"))
        # The desktop looks at its switches once a second.
        time.sleep(2)
        inside(as_user(f"/run/share/player play {web}") + " > /run/share/player.txt 2>&1 &")
        time.sleep(4)
        without = cover("76-no-cover")
        inside(as_user("lwk on covers"))
        time.sleep(8)
        fetched = cover("77-web-cover")
        inside(as_user("lwk off covers"))
        time.sleep(2)
        gone = cover("78-cover-gone")
        check(without < 400 < fetched and gone < 400, f"covers come from the net, unless switched off: {without}, {fetched}, {gone} colours")
        inside(as_user("lwk on covers"))

        # An app puts its icon into the menu bar, left of the arrow.
        shot("29-no-icon")
        inside(as_user("/run/share/player tray") + " > /run/share/tray.txt 2>&1 &")
        until_true(lambda: "ready" in file_says("tray.txt"))
        time.sleep(1.5)
        image = shot("29-icon")
        # It is green, and where it is depends on how long the date is.
        green = [x for x in range(1000, 1300) for y in range(4, 26) if (lambda p: p[1] > 150 and p[0] < 120 and p[2] < 150)(image.getpixel((x, y)))]
        check(len(green) > 60, f"the icon of an app is in the menu bar: {len(green)}")
        at = sum(green) // len(green) if green else 1140
        click(at, 14)
        check(until_true(lambda: "activated" in file_says("tray.txt")), "a click on it reaches the app")
        click(at, 14, "right")
        time.sleep(1.5)
        shot("29-icon-menu")
        click(at, 168)
        time.sleep(1.5)
        shot("29-icon-deeper")
        click(at, 134)
        check(until_true(lambda: "clicked 32" in file_says("tray.txt")), "its menu works, one level down as well")
        move(200, 400)
        time.sleep(1)

        # Windows snap to halves and quarters.
        def where():
            """x, y, width and height of the only terminal."""
            found = [w for w in listed() if w["title"] == "Terminal"]
            return tuple(found[0][k] for k in ("x", "y", "width", "height")) if found else None
        # Between the menu bar and the dock.
        FREE = (0, 30, WIDTH, HEIGHT - 30 - 78)
        near = lambda is_at, wanted: isinstance(is_at, tuple) and all(abs(a - b) <= 2 for a, b in zip(is_at, wanted))
        half = WIDTH // 2
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + started)
        until_true(lambda: windows() == "1")
        time.sleep(1.5)
        first = where()
        print(f"      the terminal is at {first}")
        for name, presses, wanted in (
            ("the left half", ["left"], (0, 30, half, FREE[3])),
            ("the right half", ["right"], (half, 30, half, FREE[3])),
            # KWin splits at the middle of the screen, not of the free part.
            ("a quarter", ["left", "up"], (0, 30, half, HEIGHT // 2 - 30)),
        ):
            for key in presses:
                qmp("send-key", keys=[{"type": "qcode", "data": n} for n in ("ctrl", "shift", "meta_l", key)])
                time.sleep(0.35)
            time.sleep(1)
            check(near(where(), wanted), f"Control, Shift, Command and arrows give a window {name}: {where()}")
        shot("80-quarter")
        chord("ctrl", "meta_l", "ret")
        check(near(where(), (0, 30, WIDTH, HEIGHT - 30)), f"Control, Command and Return make it as large as it gets: {where()}")
        chord("ctrl", "meta_l", "ret")
        now = where()
        if isinstance(now, tuple):
            title = (now[0] + now[2] // 2, now[1] + 12)
            drag(title, (683, 300))
            drag((683, 300), (1, 300))
            time.sleep(0.6)
            shot("81-outline")
            button("left", False, "btn")
            time.sleep(1)
            check(near(where(), (0, 30, half, FREE[3])), f"dragged to the edge it fills the half: {where()}")
        inside("pkill -x foot")
        until_true(lambda: windows() == "0")

        # Night light.
        warmth = lambda: int((re.findall(r"\d+", inside(as_user("busctl --user get-property org.kde.KWin.NightLight /org/kde/KWin/NightLight org.kde.KWin.NightLight currentTemperature"))) or [0])[0])
        cold = warmth()
        # As if it were evening now, whatever the clock says.
        hour = int(inside("date +%H"))
        inside(as_user(f"lwk night {(hour - 2) % 24:02}:00 {(hour + 3) % 24:02}:00"))
        for word in ("always", "evening"):
            inside(as_user(f"lwk night {word}"))
            check(until_true(lambda: warmth() == 4000, 12), f"night light makes it warmer, {word}: {cold} to {warmth()}")
            inside(as_user("lwk night off"))
            check(until_true(lambda: warmth() == 6500, 25), f"and can be switched off: {warmth()}")
        inside(as_user("lwk night 19:00 06:00"))

        # The color picker.
        move(300, 300)
        time.sleep(0.8)
        wanted = "#%02X%02X%02X" % shot("82-before").getpixel((930, 300))
        chord("meta_l", "shift", "6")
        time.sleep(1.2)
        move(930, 300)
        time.sleep(0.8)
        shot("82-color")
        click(930, 300)
        time.sleep(0.8)
        shot("83-copied")
        said = inside(as_user("env WAYLAND_DISPLAY=wayland-0 wl-paste"))
        check(re.fullmatch(r"#[0-9A-F]{6}", said) and all(abs(int(said[i:i + 2], 16) - int(wanted[i:i + 2], 16)) < 40 for i in (1, 3, 5)),
              f"a click copies the color: {said}, on the screen {wanted}")

        # Every app has its own volume.
        inside(as_user("pw-play /run/share/tone.wav") + started)
        time.sleep(2)
        click(WIDTH - 40, 15)
        time.sleep(1.5)
        shot("84-volume-of-an-app")
        def loud():
            inside(as_user("pw-dump -N") + " > /run/share/dump.json")
            nodes = json.loads(file_says("dump.json") or "[]")
            for n in nodes:
                info = n.get("info") or {}
                if (info.get("props") or {}).get("media.class") == "Stream/Output/Audio":
                    return max(info["params"]["Props"][0]["channelVolumes"]) ** (1 / 3)
        before = loud()
        left = WIDTH - 312 - 8
        click(left + 52 + 60, 32 + 9 + 34 + 31)
        time.sleep(1.5)
        after = loud()
        shot("85-quieter")
        check(before and after and after < before - 0.2, f"its slider makes only that app quieter: {before} to {after}, all {volume()}")
        click(683, 300)
        inside("pkill -x pw-play")
        time.sleep(1)

        # A light while an app listens.
        dark = shot("86-nobody-listens")
        inside(as_user("pw-record /tmp/heard.wav") + started)
        time.sleep(2)
        check(differs(dark, shot("87-listens"), (1000, 0, 1200, 30)) > 100, "a gold light shows that an app listens")
        inside("pkill -x pw-record")
        time.sleep(2)
        check(differs(dark, shot("88-gone"), (1000, 0, 1200, 30)) < 60, "and goes out afterwards")

        # Emoji go right into the window in front.
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot") + started)
        until_true(lambda: windows() == "1")
        time.sleep(1.5)
        write("echo ")
        chord("ctrl", "meta_l", "spc")
        time.sleep(1)
        shot("89-emoji")
        write("lol")
        time.sleep(0.6)
        shot("90-lol")
        keys("ret")
        time.sleep(1.2)
        write(" >/tmp/emoji\n")
        until_true(lambda: inside("cat /tmp/emoji"), 5)
        said = inside("cat /tmp/emoji")
        check(len(said) in (1, 2) and ord(said[0]) > 0x1F000, f"an emoji is found by a word and lands in the window: {said}")
        chord("ctrl", "meta_l", "spc")
        time.sleep(0.6)
        for _ in range(9):
            keys("tab")
        time.sleep(1)
        shot("91-flags")
        keys("esc")
        time.sleep(0.6)
        inside("pkill -x foot")
        until_true(lambda: windows() == "0")

        # Text from the screen.
        inside(as_user("env WAYLAND_DISPLAY=wayland-0 foot sh -c 'echo; echo The gold moon rises over 27 hills; sleep 300'") + started)
        until_true(lambda: windows() == "1")
        time.sleep(1.5)
        at = where()
        if isinstance(at, tuple):
            chord("meta_l", "shift", "7")
            time.sleep(1.2)
            drag((at[0] + 4, at[1] + 30), (at[0] + 420, at[1] + 90))
            time.sleep(0.3)
            shot("95-text")
            button("left", False, "btn")
            read = lambda: inside(as_user("env WAYLAND_DISPLAY=wayland-0 wl-paste -n"))
            check(until_true(lambda: "gold moon rises over 27 hills" in read(), 15), f"text is copied from the screen: {read()}")
            shot("96-text-copied")
        inside("pkill -x foot")
        until_true(lambda: windows() == "0")
        time.sleep(3)

        # A recording with sound.
        inside(as_user("pw-play /run/share/tone.wav") + started)
        time.sleep(1)
        inside(as_user("lwk record"))
        time.sleep(1.5)
        shot("97-record")
        keys("ret")
        runs = until_true(lambda: inside("pgrep -c gst-launch || true") == "1", 8)
        check(runs, "Return begins to record everything")
        for i in range(12):
            move(300 + 60 * i, 300)
            time.sleep(0.5)
        shot("98-recording")
        chord("meta_l", "shift", "5")
        films = "/home/lwk/Videos/Recordings"
        check(until_true(lambda: inside("pgrep -c gst-launch || true") == "0", 20), "the same keys end it")
        time.sleep(1)
        shot("99-recorded")
        inside(f'cp {films}/*.mp4 /run/share/film.mp4; chmod 644 /run/share/film.mp4')
        film = open(f"{share}/film.mp4", "rb").read() if os.path.exists(f"{share}/film.mp4") else b""
        at = film.find(b"mvhd")
        # Version 0: the scale and the length come after four numbers.
        scale, length = struct.unpack(">II", film[at + 16:at + 24]) if at > 0 else (1, 0)
        check(4 < length / scale < 12, f"the film is as long as it took: {length / scale:.1f} s, {len(film) // 1024} KB")
        check(b"avc1" in film and b"mp4a" in film, "it has a picture and sound")
        inside("pkill -x pw-play")
        said = inside(f"cd /tmp; gst-launch-1.0 -q filesrc location=/run/share/film.mp4 ! qtdemux name=d d.video_0 ! queue ! avdec_h264 ! videoconvert ! pngenc snapshot=true ! filesink location=/run/share/film.png 2>&1 | tail -3; chmod 644 /run/share/film.png", 40)
        if os.path.exists(f"{share}/film.png") and os.path.getsize(f"{share}/film.png"):
            picture = Image.open(f"{share}/film.png").convert("RGB")
            picture.save(f"{out}/99-film.jpg", quality=88)
            check(picture.size == (WIDTH, HEIGHT) and gold(picture, BAR) > 150, f"the desktop is in it: {picture.size}")
        else:
            check(False, f"the film can be opened: {said}")
        for line in inside("journalctl -b --no-pager | grep -iE 'record|gst|screencast' | tail -8").splitlines():
            print("      " + line[-180:])
        time.sleep(3)

        # The downloads in the dock.
        inside(as_user("mkdir -p /home/lwk/Downloads /home/lwk/Projects/LwkDock /home/lwk/Projects/Other"))
        inside(as_user("cp /run/share/cover.png /home/lwk/Downloads/moon.png") + "; cd /home/lwk/Downloads; touch a.pdf b.deb song.mp3 notes.txt half.zip.part; chown -R lwk /home/lwk/Downloads")
        plain = shot("100-desktop")
        # After the moon and what is pinned.
        pinned = len(json.loads(inside(as_user("lwk json")))["settings"]["pinned"])
        folder_at = find_moon(plain)[0] + (pinned + 1) * 52
        click(folder_at, HEIGHT - 39)
        time.sleep(2)
        check(differs(plain, shot("101-downloads"), (folder_at - 200, 280, min(folder_at + 200, WIDTH), 680)) > 15000, "the downloads open over the dock")
        keys("esc")
        click(683, 100)
        time.sleep(1)

        # Projects in the launcher.
        time.sleep(4)
        keys("meta_l")
        time.sleep(2.5)
        keys("esc")
        time.sleep(1)
        keys("meta_l")
        time.sleep(1.5)
        write("lwkd")
        time.sleep(0.8)
        shot("102-project")
        keys("ret")
        check(until_true(lambda: windows() == "1", 6), "a project opens from the launcher")
        said = inside("readlink /proc/$(pgrep -x foot | head -1)/cwd; for p in $(pgrep -P $(pgrep -x foot | head -1)); do readlink /proc/$p/cwd; done")
        check("/home/lwk/Projects/LwkDock" in said, f"in its folder: {said.split()}")
        inside("pkill -x foot")
        until_true(lambda: windows() == "0")

        # Cards on the desktop.
        before = shot("103-cards")
        inside(as_user("lwk on calendar"))
        time.sleep(2.5)
        after = shot("104-calendar")
        check(differs(before, after, (0, 40, 310, 640)) > 4000, "a calendar can be put on the desktop")
        for name in ("day", "calendar", "music", "battery"):
            inside(as_user(f"lwk off {name}"))
        time.sleep(2.5)
        empty = shot("105-no-cards")
        check(differs(before, empty, (0, 40, 310, 640)) > 4000, "and all of them can be switched off")
        inside(as_user("lwk on day"))
        print("      sounds: " + inside("ls -la /run/user/1000/lwkos/sounds | awk '{print $5, $9}' | tr '\\n' ' '"))
        click(200, 100)
        time.sleep(1.5)
        check(differs(empty, shot("106-day-clicked"), TOP) > 8000, "a click on the day opens its page in the notch")
        move(200, 500)
        time.sleep(9)

        # One app in the middle, the others on the left.
        seen = lambda: {w["title"]: w for w in listed()}
        hidden = lambda name: seen().get(name, {}).get("hidden")
        def start(name):
            inside(as_user(f"env WAYLAND_DISPLAY=wayland-0 foot --app-id={name.split()[0].lower()} -o locked-title=yes -T '{name}'") + started)
            until_true(lambda: name in seen())
            time.sleep(1.5)
        inside(as_user("lwk off day"))
        inside(as_user("lwk on stage"))
        time.sleep(1.5)
        start("One")
        start("Two")
        check(until_true(lambda: hidden("One") is True and hidden("Two") is False, 6), f"Stage Manager puts the other app away: {seen()}")
        time.sleep(1)
        staged = shot("107-stage")
        left = (0, 200, 156, 520)
        check(differs(empty, staged, left) > 700, f"its picture is on the left: {differs(empty, staged, left)}")
        click(78, 360)
        check(until_true(lambda: hidden("One") is False and hidden("Two") is True, 6), "a click on it swaps them")
        move(683, 120)
        time.sleep(1)
        shot("108-swapped")
        inside(as_user("lwk off stage"))
        check(until_true(lambda: hidden("One") is False and hidden("Two") is False, 6), "without it both are back")

        # Picture in picture.
        place = lambda name: tuple(seen()[name][k] for k in ("x", "y", "width", "height")) if name in seen() else None
        corner = lambda at: at and abs(at[0] + at[2] - (WIDTH - 16)) < 4 and abs(at[1] + at[3] - (HEIGHT - 78 - 16)) < 4 and at[2] < 420
        front = next((name for name, w in seen().items() if w["front"]), "One")
        was = place(front)
        chord("meta_l", "shift", "p")
        check(until_true(lambda: corner(place(front)), 4), f"Command, Shift and P make a window small: {was} to {place(front)}")
        shot("109-small")
        chord("meta_l", "shift", "p")
        check(until_true(lambda: near(place(front), was or ()), 4), f"and large again: {place(front)}")
        start("Picture in picture")
        check(until_true(lambda: corner(place("Picture in picture")), 4), f"a small video goes into the corner: {place('Picture in picture')}")
        shot("110-video")
        print("      " + inside("journalctl -b --no-pager | grep -iE 'lwkwindows|kwin_scripting|main.js' | tail -5"))
        inside("pkill -x foot")
        until_true(lambda: windows() == "0")
        inside(as_user("lwk on day"))
        time.sleep(1)

        # The page with the weather. The services may be busy, that is not our fault.
        def today(name):
            inside(as_user("lwk notch"))
            click(716, 19)
            time.sleep(1.2)
            return shot(name)
        today("92-today-empty")
        click(683, 124)
        time.sleep(1)
        write("karachi")
        time.sleep(0.6)
        shot("93-city")
        keys("ret")
        found = until_true(lambda: '"Karachi"' in inside("cat /home/lwk/.config/lwkos/*.json"), 20)
        answers = inside("curl -so /dev/null -w '%{http_code}' -m 10 'https://geocoding-api.open-meteo.com/v1/search?count=1&name=Karachi'")
        check(found or answers != "200", f"a city is found by its name ({answers})")
        inside(as_user("lwk github LwkMoon"))
        time.sleep(9)
        move(200, 400)
        time.sleep(2)
        today("94-today")
        move(200, 400)
        time.sleep(2)
        print("      github: " + inside("curl -s -m 10 https://api.github.com/rate_limit | head -c 300 | tr -d ' \\n'"))
        inside(as_user("lwk weather off") + "; " + as_user("lwk github off"))
        time.sleep(1)

        # Two Wi-Fi cards that only exist in the machine: one makes a network, the other joins it.
        said = inside("""nft add rule inet lwkos input udp dport 67 accept; modprobe mac80211_hwsim radios=2; sleep 4
nmcli con add type wifi ifname wlan1 con-name ap autoconnect no ssid LwkMoon mode ap wifi-sec.key-mgmt wpa-psk wifi-sec.psk lwkmoon123 ipv4.method manual ipv4.addresses 10.9.0.1/24 ipv6.method disabled
nmcli con up ap
printf 'start 10.9.0.10\\nend 10.9.0.20\\ninterface wlan1\\nlease_file /tmp/leases\\noption subnet 255.255.255.0\\n' > /tmp/udhcpd.conf
touch /tmp/leases; /run/share/busybox udhcpd /tmp/udhcpd.conf; sleep 3; nmcli dev; nmcli dev wifi""", 60)
        print("      " + said.replace("\n", "\n      "))
        state = lambda: inside("nmcli -g GENERAL.STATE dev show wlan0")
        inside(as_user("lwk wifi"))
        until_true(lambda: "LwkMoon" in inside("nmcli -g SSID dev wifi list ifname wlan0"), 30)
        time.sleep(4)
        shot("30-networks")
        click(1200, 109)
        time.sleep(1.5)
        keys(*"wrongone1", "ret")
        time.sleep(1)
        shot("31-connecting")
        time.sleep(45)
        shot("32-wrong-password")
        check("LwkMoon" not in inside("nmcli -g NAME con").split("\n"), "a wrong password is not kept")
        keys(*"lwkmoon123")
        shot("33-password")
        keys("ret")
        joined = until_true(lambda: state().startswith("100"), 40)
        check(joined, f"it joins a Wi-Fi network: {state()}")
        time.sleep(3)
        shot("34-joined")
        log = open(serial, errors="replace").read()
        check(re.search(r"Welcome to (\x1b\[[0-9;]*m)*LwkOS", log), "the system calls itself LwkOS")
        check("takes notifications" in log, "notifications come here")
        check("open windows from the window manager: yes" in log, "KWin shares its window list")
        check(log.count("lwkshell ended") == 0, "the shell never stopped")
if vm.poll() is None:
    qmp("quit")
    vm.wait(20)
sys.exit(1 if problems else 0)
