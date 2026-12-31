#!/usr/bin/env python3
"""Boots any live ISO on the same virtual machine and measures it from outside.

compare.py <iso> <folder>: a picture every 5 seconds, and the memory it uses.
"""
import json, os, shutil, socket, subprocess, sys, time
from PIL import Image, ImageChops
iso, out = sys.argv[1:3]
os.makedirs(out, exist_ok=True)
W, H = 1366, 768
shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", "/tmp/vars.fd")
assert os.access("/dev/kvm", os.W_OK), "no kvm"
vm = subprocess.Popen(["qemu-system-x86_64", "-machine", "q35", "-m", "4096", "-smp", "3", "-display", "none", "-enable-kvm", "-cpu", "host",
    "-device", f"virtio-vga,xres={W},yres={H}", "-device", "qemu-xhci", "-device", "usb-tablet", "-nic", "user",
    "-device", "virtio-balloon,id=mem", "-qmp", "unix:/tmp/q.sock,server,nowait",
    "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd", "-drive", "if=pflash,format=raw,file=/tmp/vars.fd",
    "-cdrom", iso])
sock = socket.socket(socket.AF_UNIX)
for _ in range(50):
    try: sock.connect("/tmp/q.sock"); break
    except OSError: time.sleep(0.2)
lines = sock.makefile("r"); lines.readline()
def qmp(name, **args):
    sock.sendall(json.dumps({"execute": name, "arguments": args}).encode() + b"\n")
    while True:
        r = json.loads(lines.readline())
        if "error" in r: raise RuntimeError(r["error"])
        if "return" in r: return r["return"]
def shot(name=None):
    qmp("screendump", filename="/tmp/s.png", format="png")
    im = Image.open("/tmp/s.png").convert("RGB")
    if name: im.save(f"{out}/{name}.jpg", quality=82)
    return im
def memory():
    try: s = qmp("qom-get", path="/machine/peripheral/mem", property="guest-stats")["stats"]
    except RuntimeError: return None
    t, a = s.get("stat-total-memory", 0), s.get("stat-available-memory", 0)
    return (t - a) / 1048576 if 0 < a < t < 2**50 else None
qmp("qmp_capabilities")
qmp("qom-set", path="/machine/peripheral/mem", property="guest-stats-polling-interval", value=2)
start, before, last = time.time(), None, 0
used = []
for i in range(36):
    time.sleep(max(0, start + 5 * (i + 1) - time.time()))
    t = round(time.time() - start)
    if t in range(6, 24): qmp("send-key", keys=[{"type": "qcode", "data": "ret"}])
    im = shot()
    moved = before is None or im.size != before.size or sum(ImageChops.difference(im, before).convert("L").histogram()[12:]) > 6000
    if moved: im.save(f"{out}/t{t:03}.jpg", quality=82); last = t
    before = im; m = memory(); used.append(m)
    print(f"{t:4} s  {im.size}  {'changed' if moved else '-':8} {'memory %.0f MB' % m if m else ''}", flush=True)
print(f"RESULT the picture last changed at {last} s")
rest = [m for m in used[-6:] if m]
print(f"RESULT memory in use at rest: {sum(rest)/len(rest):.0f} MB" if rest else "RESULT memory unknown")
def abs_(x, y):
    qmp("input-send-event", events=[{"type": "abs", "data": {"axis": a, "value": int(v * 32767 / f)}} for a, v, f in (("x", x, before.size[0]), ("y", y, before.size[1]))])
abs_(before.size[0] // 2, before.size[1] - 30); time.sleep(2); shot("u1-bottom")
qmp("send-key", keys=[{"type": "qcode", "data": "meta_l"}]); time.sleep(4); shot("u2-super")
qmp("send-key", keys=[{"type": "qcode", "data": "esc"}]); time.sleep(2); shot("u3-esc")
qmp("quit"); vm.wait(20)
