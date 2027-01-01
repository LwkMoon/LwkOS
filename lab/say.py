import json, os, re, struct, subprocess, time, unicodedata
import numpy as np
BASE = "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/"
VOICES = ["en_US/amy/medium", "en_US/lessac/medium", "en_US/hfc_female/medium", "en_US/kristin/medium", "en_US/ljspeech/medium", "en_GB/alba/medium", "en_GB/cori/medium",
          "en_GB/jenny_dioco/medium", "en_GB/southern_english_female/low", "en_US/joe/medium", "en_US/ryan/medium", "en_US/hfc_male/medium", "en_GB/alan/medium"]
WORDS = ["Hey Moon, it's me, Lwk!", "I have read your screen, and I have opinions.", "Shall I send it? Say yes, or say no."]
os.makedirs("voices", exist_ok=True)
def sounds(text, voice):
    out = ""
    for part, stop in re.findall(r"([^.,;:!?]+)([.,;:!?]*)", text):
        if part.strip():
            ipa = subprocess.run(["espeak-ng", "-q", "--ipa", "-v", voice, part.strip()], stdout=-1, text=True).stdout
            out += re.sub(r"\([a-z-]+\)", "", " ".join(ipa.split())) + (stop[:1] + " " if stop else " ")
    return unicodedata.normalize("NFD", out.strip())
def ids(text, table):
    out = list(table["^"]) + list(table["_"])
    for c in text:
        if c in table: out += list(table[c]) + list(table["_"])
    return out + list(table["$"])
def deeper(x, by): # lower, and as fast as before, because it was spoken faster
    at = np.arange(0, len(x) - 1, by); i = at.astype(int); f = at - i
    return x[i] * (1 - f) + x[i + 1] * f
def metal(x, rate):
    y = x.copy()
    for ms, much in ((7.3, 0.42), (11.9, 0.30)):
        d = int(rate * ms / 1000); z = x.copy()
        for k in range(1, 5):
            if d * k < len(x): z[d * k:] += x[:-d * k] * much ** k
        y += z * 0.5
    far = int(rate * 0.055); y[far:] += y[:-far] * 0.10
    return y / np.abs(y).max() * 29000
for v in VOICES:
    place, name, q = v.split("/"); file = f"{place}-{name}-{q}"
    get = lambda url, to: subprocess.run(["curl", "-fsSL", "-o", to, url], check=True)
    try: get(f"{BASE}{v}/{file}.onnx", "v.onnx"); get(f"{BASE}{v}/{file}.onnx.json", "v.json"); get(f"{BASE}{v}/MODEL_CARD", "card")
    except Exception as e: print(file, "missing", e); continue
    how = json.load(open("v.json")); rate = how["audio"]["sample_rate"]; s = how["inference"]
    print("==", file, rate, os.path.getsize("v.onnx"), subprocess.run(["sha256sum", "v.onnx", "v.json"], stdout=-1, text=True).stdout.split()[::2], how["espeak"], s, "speakers", how["num_speakers"])
    print("   ", " / ".join(l.strip() for l in open("card") if re.search("icen|URL|ataset|inetun", l)))
    for kind, by in (("plain", 1.0), ("cute", 1.2), ("tiny", 1.38)):
        p = subprocess.Popen(["./lwk-voice", "say", "v.onnx", str(s["noise_scale"]), str(s["length_scale"] * by), str(s["noise_w"])], stdin=-1, stdout=-1)
        all, t = [], time.time()
        for w in WORDS:
            line = ids(sounds(w, how["espeak"]["voice"]), how["phoneme_id_map"]); p.stdin.write((" ".join(map(str, line)) + "\n").encode()); p.stdin.flush()
            n = struct.unpack("<I", p.stdout.read(4))[0]; x = np.frombuffer(p.stdout.read(n * 2), "<i2").astype(float)
            if not all: first = time.time() - t
            if by != 1: x = deeper(x, by)
            all += [x, np.zeros(int(rate * 0.25))]
        p.stdin.close(); p.wait(); x = np.concatenate(all)
        print(f"    {kind}: first words after {first:.2f} s, {len(x) / rate:.1f} s of sound in {time.time() - t:.2f} s")
        subprocess.run(["lame", "--quiet", "-r", "-s", str(rate / 1000), "-m", "m", "--bitwidth", "16", "-b", "64", "-", f"voices/{name}-{kind}.mp3"], input=np.clip(x, -32767, 32767).astype("<i2").tobytes(), check=True)
