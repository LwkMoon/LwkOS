#!/usr/bin/env python3
"""How light LwkOS is right now: memory, processor, wake-ups and disk at rest, and how fast apps open.

light.py rest [SECONDS]      as root
light.py apps NAME...        as the one who is signed in

One line of JSON comes out, and a table for people before it.
"""
import glob
import json
import os
import signal
import subprocess
import sys
import time

TICK = os.sysconf("SC_CLK_TCK")
# A name for what belongs together.
GROUPS = (("WebKit", "page engine"), ("kwin", "window manager"), ("Xwayland", "old windows"), ("lwk", None), ("pipewire", "sound"), ("wireplumber", "sound"))


def read(path):
    try:
        with open(path, errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def people():
    """Every process: its name, memory of its own share in MB, ticks, times it woke up, and bytes it wrote."""
    all_ = {}
    for folder in glob.glob("/proc/[0-9]*"):
        stat = read(folder + "/stat")
        if not stat:
            continue
        name, rest = stat[stat.index("(") + 1:stat.rindex(")")], stat[stat.rindex(")") + 2:].split()
        words = read(folder + "/cmdline").split("\0")
        pss = [int(l.split()[1]) for l in read(folder + "/smaps_rollup").splitlines() if l.startswith(("Pss:", "SwapPss:"))]
        woke = sum(int(l.split()[1]) for l in "".join(read(t) for t in glob.glob(folder + "/task/*/status")).splitlines() if l.startswith("voluntary_ctxt"))
        wrote = [int(l.split()[1]) for l in read(folder + "/io").splitlines() if l.startswith("write_bytes")]
        full = os.path.basename(words[0].split(" ")[0]) or f"[{name}]"
        if full.startswith("python3") and len(words) > 1:
            full = os.path.basename(next((w for w in words[1:] if not w.startswith("-")), full))
        all_[int(folder[6:])] = {"name": full[:40], "up": int(rest[1]), "mb": sum(pss) / 1024, "ticks": int(rest[11]) + int(rest[12]), "woke": woke, "wrote": sum(wrote)}
    return all_


def top(rows, key, count=14, least=0.0):
    sums = {}
    for r in rows:
        sums[r["name"]] = sums.get(r["name"], 0) + r[key]
    return [(n, round(v, 2)) for n, v in sorted(sums.items(), key=lambda p: -p[1])[:count] if v > least]


def memory():
    m = {l.split(":")[0]: int(l.split()[1]) / 1024 for l in read("/proc/meminfo").splitlines()}
    return round(m["MemTotal"] - m["MemAvailable"]), round(m["MemTotal"])


def rest(seconds):
    a, cpu_a, t = people(), [int(x) for x in read("/proc/stat").split("\n")[0].split()[1:]], time.time()
    time.sleep(seconds)
    b, cpu_b, took = people(), [int(x) for x in read("/proc/stat").split("\n")[0].split()[1:]], time.time() - t
    used, full = memory()
    spent = [y - x for x, y in zip(cpu_a, cpu_b)]
    both = [{"name": b[p]["name"], "mb": b[p]["mb"], "cpu": (b[p]["ticks"] - a[p]["ticks"]) / TICK / took * 100, "woke": (b[p]["woke"] - a[p]["woke"]) / took,
             "wrote": (b[p]["wrote"] - a[p]["wrote"]) / 1024} for p in b if p in a and a[p]["name"] == b[p]["name"]]
    me = os.path.basename(__file__)
    both = [r for r in both if r["name"] != me]
    out = {"memory_mb": used, "of_mb": full, "processes": len(b), "cpu_percent": round(100 - (spent[3] + spent[4]) / max(1, sum(spent)) * 100, 2),
           "wakeups": round(sum(r["woke"] for r in both)), "written_kb": round(sum(r["wrote"] for r in both)),
           "by_memory": top(both, "mb", 24, 4), "by_cpu": top(both, "cpu", 10, 0.05), "by_wakeups": top(both, "woke", 12, 1), "by_writes": top(both, "wrote", 8, 1)}
    print(f"at rest: {used} of {full} MB, processor {out['cpu_percent']}%, {out['wakeups']} wake-ups a second, {out['written_kb']} KB written in {took:.0f} s, {len(b)} processes")
    for key, unit in (("by_memory", "MB"), ("by_cpu", "%"), ("by_wakeups", "a second"), ("by_writes", "KB")):
        print(f"  {key[3:]}: " + ", ".join(f"{n} {v:g}" for n, v in out[key]) + f" ({unit})")
    print(json.dumps(out))


def windows():
    try:
        return {w["app"] for w in json.loads(subprocess.run(["lwk", "windows"], capture_output=True, text=True, timeout=5).stdout)}
    except (ValueError, subprocess.TimeoutExpired, OSError):
        return set()


def family(pid, all_):
    mine = {pid}
    for _ in range(6):
        mine |= {p for p, r in all_.items() if r["up"] in mine}
    return mine


def apps(names):
    out = {}
    for name in names:
        times, mb = [], 0
        # The first time its files come from the disk, the second time from memory.
        for turn in range(2):
            before, t = windows(), time.time()
            child = subprocess.Popen([name], stdin=-3, stdout=-3, stderr=-3, start_new_session=True)
            while time.time() - t < 25 and not windows() - before:
                time.sleep(0.02)
            times.append(round((time.time() - t) * 1000) if time.time() - t < 25 else None)
            time.sleep(2.5)
            if turn:
                all_ = people()
                mb = round(sum(all_[p]["mb"] for p in family(child.pid, all_) if p in all_))
            try:
                os.killpg(child.pid, signal.SIGTERM)
            except OSError:
                pass
            child.wait()
            time.sleep(1)
        out[name] = {"first_ms": times[0], "again_ms": times[1], "mb": mb}
        print(f"  {name}: {times[0]} ms, then {times[1]} ms, {mb} MB")
    print(json.dumps(out))


if __name__ == "__main__":
    if sys.argv[1:2] == ["rest"]:
        rest(float(sys.argv[2]) if len(sys.argv) > 2 else 30)
    elif sys.argv[1:2] == ["apps"]:
        apps(sys.argv[2:])
    else:
        sys.exit(__doc__)
