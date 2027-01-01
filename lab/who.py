import glob, random, subprocess, time
from concurrent.futures import ThreadPoolExecutor
import numpy as np
random.seed(7); rng = np.random.default_rng(7)
def load(f): return np.frombuffer(subprocess.run(["flac", "-dcs", "--force-raw-format", "--endian=little", "--sign=signed", f], stdout=-1).stdout, "<i2")
def voiced(x):
    e = np.sqrt((x[:len(x) // 800 * 800].reshape(-1, 800).astype(float) ** 2).mean(1)); return e > np.percentile(e, 95) * 0.12
def cut(x, s):
    n = int(s * 16000); ok = voiced(x)
    for _ in range(60):
        i = random.randrange(0, max(1, len(x) - n)) // 800 * 800
        if ok[i // 800:(i + n) // 800].mean() > 0.8: return x[i:i + n]
    return x[:n]
def noisy(x, db):
    p = (x.astype(float) ** 2).mean(); return np.clip(x + rng.normal(0, np.sqrt(p / 10 ** (db / 10)), len(x)), -32768, 32767).astype("<i2")
def who(x):
    r = subprocess.run(["./lwk-voice", "who", "model.onnx"], input=x.tobytes(), stdout=-1, stderr=-1)
    assert r.returncode == 0, r.stderr
    return np.array([float(v) for v in r.stdout.split()])
people = sorted(glob.glob("LibriSpeech/dev-clean/*"))
LENGTHS = [0.4, 0.6, 0.8, 1.2, 2.0, 3.0]
def person(d):
    files = sorted(glob.glob(d + "/*/*.flac"), key=lambda f: random.random()); big = [x for x in map(load, files[:24]) if len(x) > 16000 * 5]
    teach = [cut(x, 3.5) for x in big[:5]]
    tries = {(s, c): [(noisy(cut(x, s), 15) if c else cut(x, s)) for x in big[5:13]] for s in LENGTHS for c in (0, 1)}
    return teach, tries
data = [person(d) for d in people]
t = time.time(); who(data[0][0][0]); print("one answer with starting up, 3.5 s of sound: %.2f s" % (time.time() - t))
t = time.time(); who(data[0][1][(0.8, 0)][0]); print("and 0.8 s of sound: %.2f s" % (time.time() - t))
with ThreadPoolExecutor(4) as pool:
    known = [np.mean(list(pool.map(who, t)), 0) for t, _ in data]
    known = [k / np.linalg.norm(k) for k in known]
    print("people", len(known), "size", len(known[0]))
    for key in data[0][1]:
        same, other = [], []
        for i, (_, tries) in enumerate(data):
            for v in pool.map(who, tries[key]):
                for j, k in enumerate(known): (same if i == j else other).append(float(v @ k))
        same, other = np.array(same), np.array(other)
        line = "%.1f s %s  same %.2f  others %.2f" % (key[0], "noise" if key[1] else "clean", np.median(same), np.median(other))
        for far in (0.05, 0.01, 0.002):
            at = np.quantile(other, 1 - far); line += " | let in %.1f%%: line %.2f, you refused %.0f%%" % (far * 100, at, (same < at).mean() * 100)
        print(line, flush=True)
