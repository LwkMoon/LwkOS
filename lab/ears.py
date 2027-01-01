import glob, json, os, random, re, resource, subprocess, time, unicodedata, wave
import numpy as np, onnxruntime as ort
SAY = """Open Spotify.|What is eating my disk?|Skip this song.|Turn the volume down to thirty.|Open Chrome.|Hey, can you close all of my windows?|Take a screenshot and put it on my desktop.|What time is it in London right now?|Remind me to call my mom in twenty minutes.|Write an email to my teacher that I am sick today.|Turn on do not disturb.|Make the screen a little darker.|How much battery do I have left?|Find the cheapest flight from Lahore to Istanbul next month.|Open my downloads folder.|Send a message on Discord that I will be late.|Yes.|No.|Yes, send it.|No, don't do that.|Stop.|Install Minecraft from the store.|Why is my laptop so slow today?|Play some music for studying.|Connect to the wifi.|Lock the computer.|Help me think of a name for my new project.|Put this window on the left half.|Delete that file from my desktop.|Is it going to rain tomorrow?""".split("|")
P = "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/"
VOICES = [("ryan/medium", "en_US-ryan-medium", [("ryan, american", None)]), ("l2arctic/medium", "en_US-l2arctic-medium", [("ASI, hindi", 10), ("RRBI, hindi", 19), ("SVBI, hindi", 2), ("TNI, hindi", 9)])]
def sounds(text):
    out = ""
    for part, stop in re.findall(r"([^.,;:!?]+)([.,;:!?]*)", text):
        if part.strip():
            ipa = subprocess.run(["espeak-ng", "-q", "--ipa", "-v", "en-us", part.strip()], stdout=-1, text=True).stdout
            out += re.sub(r"\([a-z-]+\)", "", " ".join(ipa.split())) + (stop[:1] + " " if stop else " ")
    return unicodedata.normalize("NFD", out.strip())
def put(name, x):
    x = np.concatenate([np.zeros(4800), x, np.zeros(9600)]); x = x + np.random.default_rng(1).normal(0, 12, len(x))
    with wave.open(name, "wb") as w: w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000); w.writeframes(np.clip(x, -32767, 32767).astype("<i2").tobytes())
def room(x, db):  # a fan, and voices of others behind it, this much quieter than you
    n = np.random.default_rng(len(x)).normal(0, 1, len(x)); f = np.fft.rfft(n); f /= np.maximum(np.arange(len(f)), 30) ** 0.8; n = np.fft.irfft(f, len(x))
    return x + n * np.sqrt((x ** 2).mean() / (n ** 2).mean()) * 10 ** (-db / 20)
os.makedirs("s", exist_ok=True); sets = {}
for at, file, who in VOICES:
    for e in (".onnx", ".onnx.json"): subprocess.run(["curl", "-fsSL", "-o", file + e, P + at + "/" + file + e], check=True)
    how = json.load(open(file + ".onnx.json")); table = how["phoneme_id_map"]; s = how["inference"]; rate = how["audio"]["sample_rate"]; net = ort.InferenceSession(file + ".onnx")
    for name, sid in who:
        for noise in ("quiet", "fan"):
            sets[f"{name}, {noise}"] = []
        for i, t in enumerate(SAY):
            ids = list(table["^"]) + list(table["_"])
            for c in sounds(t): ids += (list(table[c]) + list(table["_"])) if c in table else []
            feed = {"input": np.array([ids + list(table["$"])], "int64"), "input_lengths": np.array([len(ids) + 1], "int64"), "scales": np.array([s["noise_scale"], s["length_scale"], s["noise_w"]], "float32")}
            if sid is not None: feed["sid"] = np.array([sid], "int64")
            x = net.run(None, feed)[0].reshape(-1); x = x / max(abs(x).max(), 1e-6) * 9000; x = np.interp(np.arange(0, len(x), rate / 16000), np.arange(len(x)), x)
            for noise in ("quiet", "fan"):
                f = f"s/{name.split(',')[0]}-{noise}-{i}.wav"; put(f, room(x, 8) if noise == "fan" else x); sets[f"{name}, {noise}"].append((f, t))
random.seed(7); real = []
for t in sorted(glob.glob("LibriSpeech/dev-clean/*/*/*.txt")): real += [(t.rsplit("/", 1)[0] + "/" + l.split(" ", 1)[0] + ".flac", l.split(" ", 1)[1].strip()) for l in open(t)]
real = [r for r in random.sample(real, 700) if os.path.getsize(r[0]) < 130000][:120]; sets["real people, quiet"], sets["real people, fan"] = [], []
for i, (f, t) in enumerate(real):
    raw = subprocess.run(["flac", "-dcs", "--force-raw-format", "--endian=little", "--sign=signed", f], stdout=-1).stdout; x = np.frombuffer(raw, "<i2").astype(float)
    for noise in ("quiet", "fan"): n = f"s/real-{noise}-{i}.wav"; put(n, room(x, 8) if noise == "fan" else x); sets[f"real people, {noise}"].append((n, t))
ONES = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split(); TENS = "x x twenty thirty forty fifty sixty seventy eighty ninety".split()
def number(m):
    n = int(m[0]); return ONES[n] if n < 20 else (TENS[n // 10] + (" " + ONES[n % 10] if n % 10 else "")) if n < 100 else m[0]
def norm(t):
    t = t.lower().replace("wi-fi", "wifi").replace("-", " ").replace("\u2019", "'"); t = re.sub(r"\[[^]]*\]|\([^)]*\)", "", t); t = re.sub(r"\d+", number, t)
    for a, b in (("mr.", "mister"), ("mrs.", "missus"), ("dr.", "doctor"), ("okay", "ok"), ("can not", "cannot"), ("screen shot", "screenshot"), ("colour", "color")): t = t.replace(a, b)
    return re.sub(r"[^a-z' ]", " ", t).split()
def wrong(a, b):
    d = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        p, d[0] = d[0], i
        for j, y in enumerate(b, 1): p, d[j] = d[j], min(d[j] + 1, d[j - 1] + 1, p + (x != y))
    return d[-1]
HINT = "What is eating my disk? Skip this song, volume to 30. Open Chrome."
env = {**os.environ, "TINYASR_X86": "avx2"}; files = [f for s in sets.values() for f, _ in s]; two = ["taskset", "-c", "0,1"]
def whisper(model):
    out = {}
    for f in files:
        secs = os.path.getsize(f) / 32000; ac = max(768, min(1500, (int(secs * 50) + 130 + 63) // 64 * 64)) if secs < 26 else 0
        t = time.time(); p = subprocess.run(two + ["w/build/bin/whisper-cli", "-m", model, "-f", f, "-nt", "-np", "-sns", "-bs", "1", "-bo", "1", "-t", "2", "-ac", str(ac), "--prompt", HINT], stdout=-1, stderr=-3, text=True); out[f] = (p.stdout.strip(), (time.time() - t) * 1000)
    return out
def tiny(model, kind):
    p = subprocess.run(["/usr/bin/time", "-f", "memory %M KB"] + two + ["lab/ears/target/release/ears", model, "silero_vad.onnx", kind] + files, stdout=-1, stderr=-1, text=True, env=env); print("  ", p.stderr.strip()[-300:].replace("\n", " | ")); out, live = {}, {}
    for l in p.stdout.splitlines(): f, ms, said, work, end, heard = l.split("\t"); out[f] = (said, float(ms)); live[f] = (heard, float(end), float(work))
    return out, live
def tell(name, out):
    print(f"== {name}"); bad = []
    for s, items in sets.items():
        e = n = right = 0
        for f, t in items:
            a, b = norm(t), norm(out[f][0]); w = wrong(a, b); e += w; n += len(a); right += w == 0
            if w and "real" not in s: bad.append(f"{s}: {t} -> {out[f][0]}")
        ms = sorted(out[f][1] for f, _ in items); print(f"   {s:24} words wrong {100 * e / n:5.1f}%   all right {right:3}/{len(items)}   middle {ms[len(ms) // 2]:5.0f} ms, slow {ms[int(len(ms) * .95)]:5.0f} ms")
    print("\n".join("      " + b for b in random.Random(3).sample(bad, min(14, len(bad)))), flush=True)
tell("whisper base, as now", whisper("base.bin"))
for m in ("en-es-it-pt.tzf", "en-ru-uk.tzf"):
    out, live = tiny(m, "live"); tell("tiny " + m, out)
    if m.startswith("en-es"): tell("tiny live " + m, live); print("   work while speaking, part of the time:", round(sum(v[2] for v in live.values()) / sum(os.path.getsize(f) / 32 for f in files), 3)); tell("tiny with names " + m, tiny(m, "names")[0])
files = [f for f in files if "ryan" in f or "ASI" in f or "real-quiet" in f][:180]; sets = {k: [x for x in v if x[0] in files] for k, v in sets.items()}; sets = {k: v for k, v in sets.items() if v}
tell("whisper small, for comparison", whisper("small.bin"))
