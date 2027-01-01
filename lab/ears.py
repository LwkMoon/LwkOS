import csv, json, os, random, re, subprocess, sys, time, unicodedata, wave, concurrent.futures as cf
sys.path.insert(0, "lab"); from roman import roman
import numpy as np, onnxruntime as ort
SAY = """स्पॉटिफ़ाई खोलो|سپاٹیفائی کھولو|spotify kholo
आवाज़ थोड़ी कम करो|آواز تھوڑی کم کرو|awaz thori kam karo
यह गाना स्किप करो|یہ گانا سکپ کرو|ye gana skip karo
स्क्रीनशॉट ले लो|سکرین شاٹ لے لو|screenshot le lo
मुझे बीस मिनट बाद याद दिलाना कि अम्मी को फ़ोन करना है|مجھے بیس منٹ بعد یاد دلانا کہ امی کو فون کرنا ہے|mujhe bees minute baad yaad dilana ke ammi ko phone karna hai
हाँ भेज दो|ہاں بھیج دو|haan bhej do
नहीं मत भेजो|نہیں مت بھیجو|nahi mat bhejo
मेरा लैपटॉप इतना स्लो क्यों है|میرا لیپ ٹاپ اتنا سلو کیوں ہے|mera laptop itna slow kyun hai
क्रोम बंद कर दो|کروم بند کر دو|chrome band kar do
आज मौसम कैसा है|آج موسم کیسا ہے|aaj mausam kaisa hai
अली को मैसेज करो कि मैं लेट आऊँगा|علی کو میسج کرو کہ میں لیٹ آؤں گا|ali ko message karo ke main late aaunga
स्क्रीन की लाइट कम करो|سکرین کی لائٹ کم کرو|screen ki light kam karo
वाईफ़ाई ऑन कर दो|وائی فائی آن کر دو|wifi on kar do
डाउनलोड्स वाला फ़ोल्डर खोलो|ڈاؤن لوڈز والا فولڈر کھولو|downloads wala folder kholo
लाहौर से इस्तांबुल की सबसे सस्ती फ़्लाइट ढूँढो|لاہور سے استنبول کی سب سے سستی فلائٹ ڈھونڈو|lahore se istanbul ki sabse sasti flight dhoondo
बस रुक जाओ|بس رک جاؤ|bas ruk jao
यार कुछ अच्छा सा गाना लगाओ|یار کچھ اچھا سا گانا لگاؤ|yaar kuch acha sa gana lagao
मेरी टीचर को ईमेल लिखो कि आज मैं बीमार हूँ|میری ٹیچر کو ای میل لکھو کہ آج میں بیمار ہوں|meri teacher ko email likho ke aaj main beemar hoon
डिस्क में क्या इतनी जगह ले रहा है|ڈسک میں کیا اتنی جگہ لے رہا ہے|disk mein kya itni jagah le raha hai
कंप्यूटर लॉक कर दो|کمپیوٹر لاک کر دو|computer lock kar do"""
SAY = [l.split("|") for l in SAY.split("\n")]
ROOT = "https://huggingface.co/rhasspy/piper-voices/resolve/main/"
VOICES = [("hi/hi_IN/pratham/medium", "hi_IN-pratham-medium", 0), ("hi/hi_IN/priyamvada/medium", "hi_IN-priyamvada-medium", 0), ("ur/ur_PK/fasih/medium", "ur_PK-fasih-medium", 1), ("ur/ur_PK/aegis_female/medium", "ur_PK-aegis_female-medium", 1)]
def put(name, x):
    x = np.concatenate([np.zeros(4800), x, np.zeros(9600)]) + np.random.default_rng(1).normal(0, 12, len(x) + 14400)
    with wave.open(name, "wb") as w: w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000); w.writeframes(np.clip(x, -32767, 32767).astype("<i2").tobytes())
os.makedirs("s", exist_ok=True); sets = {}
for at, file, which in VOICES:
    for e in (".onnx", ".onnx.json"): subprocess.run(["curl", "-fsSL", "-o", file + e, ROOT + at + "/" + file + e], check=True)
    how = json.load(open(file + ".onnx.json")); table = how["phoneme_id_map"]; s = how["inference"]; rate = how["audio"]["sample_rate"]; net = ort.InferenceSession(file + ".onnx"); kind = f"commands, {file[:-7]}"; sets[kind] = []
    for i, t in enumerate(SAY):
        ipa = subprocess.run(["espeak-ng", "-q", "--ipa", "-v", how["espeak"]["voice"], t[which]], stdout=-1, text=True).stdout
        ipa = unicodedata.normalize("NFD", re.sub(r"\([a-z-]+\)", "", " ".join(ipa.split())) + "."); ids = list(table["^"]) + list(table["_"])
        for c in ipa: ids += (list(table[c]) + list(table["_"])) if c in table else []
        feed = {"input": np.array([ids + list(table["$"])], "int64"), "input_lengths": np.array([len(ids) + 1], "int64"), "scales": np.array([s["noise_scale"], s["length_scale"], s["noise_w"]], "float32")}
        if how.get("num_speakers", 1) > 1: feed["sid"] = np.array([0], "int64")
        x = net.run(None, feed)[0].reshape(-1); x = x / max(abs(x).max(), 1e-6) * 9000; x = np.interp(np.arange(0, len(x), rate / 16000), np.arange(len(x)), x)
        f = f"s/{file}-{i}.wav"; put(f, x); sets[kind].append((f, t[2]))
def sound(f):
    b = open(f, "rb").read(); at = b.index(b"data") + 8; bits = int.from_bytes(b[34:36], "little"); form = int.from_bytes(b[20:22], "little")
    return np.frombuffer(b[at:at + (len(b) - at) // (bits // 8) * (bits // 8)], "<f4" if form == 3 or bits == 32 else "<i2").astype(float) * (32767 if bits == 32 else 1)
random.seed(5)
for l, name in (("hi_in", "real people, Hindi"), ("ur_pk", "real people, Urdu"), ("en_us", "real people, English")):
    rows = [r for r in csv.reader(open(f"f/{l}.tsv", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE)]; rows = [r for r in rows if os.path.exists(f"f/{l}/test/{r[1]}") and os.path.getsize(f"f/{l}/test/{r[1]}") < 16000 * 4 * 14]; sets[name] = []
    for i, r in enumerate(random.sample(rows, min(50, len(rows)))): f = f"s/{l}-{i}.wav"; x = sound(f"f/{l}/test/{r[1]}"); put(f, x / max(abs(x).max(), 1) * 16000); sets[name].append((f, r[2]))
UR = {**dict.fromkeys("ثسصش", "s"), **dict.fromkeys("ذزضظژج", "j"), **dict.fromkeys("تطٹۃ", "t"), "خ": "k", "غ": "g", "ق": "k", "ک": "k", "ك": "k", "گ": "g", "چ": "C", "د": "d", "ڈ": "d", "ر": "r", "ڑ": "r", "ب": "b", "پ": "p", "ف": "f", "ل": "l", "م": "m"}
def bones(t):  # only the consonants that all three ways of writing have
    t = roman(unicodedata.normalize("NFC", t)).lower(); out = []
    for w in re.findall(r"[a-z]+|[\u0621-\u06d3]+", t):
        if w[0] >= "\u0600": b = "".join(UR.get(c, "") for c in w)
        else:
            for a, c in (("chh", "C"), ("ch", "C"), ("sh", "s"), ("ph", "f"), ("zh", "j"), ("z", "j"), ("x", "ks"), ("q", "k"), ("c", "k")): w = w.replace(a, c)
            b = re.sub("[aeiouywvhn]", "", w)
        out.append(re.sub(r"(.)\1+", r"\1", b) or "_")
    return out
def plain(t): return re.sub(r"[^a-z' ]", " ", t.lower().replace("-", " ")).split()
def wrong(a, b):
    d = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        p, d[0] = d[0], i
        for j, y in enumerate(b, 1): p, d[j] = d[j], min(d[j] + 1, d[j - 1] + 1, p + (x != y))
    return d[-1]
env = {**os.environ, "TINYASR_X86": "avx2"}; files = [f for s in sets.values() for f, _ in s]
def whisper(model):
    out = {}
    for f in files:
        secs = os.path.getsize(f) / 32000; ac = max(768, min(1500, (int(secs * 50) + 130 + 63) // 64 * 64)); t = time.time()
        p = subprocess.run(["taskset", "-c", "0,1", "w/build/bin/whisper-cli", "-m", model, "-f", f, "-l", "en", "-nt", "-np", "-sns", "-bs", "1", "-bo", "1", "-t", "2", "-ac", str(ac)], stdout=-1, stderr=-1, text=True); out[f] = (p.stdout.strip(), (time.time() - t) * 1000)
    return out
def tiny(model, lang):
    p = subprocess.run(["taskset", "-c", "2,3", "lab/ears/target/release/ears", model, "silero_vad.onnx", "plain"] + files, stdout=-1, stderr=-1, text=True, env={**env, "EARS_LANG": lang}); print("  ", p.stderr.strip()[-200:])
    return {(l := line.split("\t"))[0]: (l[2], float(l[1])) for line in p.stdout.splitlines()}
def tell(name, out):
    print(f"== {name}")
    for s, items in sets.items():
        e = n = right = 0; how = plain if "English" in s else bones
        for f, t in items: a, b = how(t), how(out.get(f, ("", 0))[0]); w = wrong(a, b); e += w; n += len(a); right += w == 0
        ms = sorted(out.get(f, ("", 0))[1] for f, _ in items); print(f"   {s:38} wrong {100 * e / n:5.1f}%  right {right:3}/{len(items)}  {ms[len(ms) // 2]:5.0f} ms")
    for s, items in sets.items():
        for f, t in items[: 20 if "fasih" in s or "pratham" in s else 4 if "real" in s else 0]: print(f"     {s[:28]}: {roman(t)[:120]} -> {roman(out.get(f, ('', 0))[0])[:170]}")
    sys.stdout.flush()
pool = cf.ThreadPoolExecutor(1); slow = pool.submit(whisper, "swift.bin")
tell("vani, one model for both", tiny("vani.tzf", "en")); tell("telegram hindi, and my letters", tiny("hi-mr-ur.tzf", "hi")); tell("telegram urdu, only to compare", tiny("hi-mr-ur.tzf", "ur")); tell("telegram english, for the english part", tiny("en-ru-uk.tzf", "en")); tell("whisper swift", slow.result())
