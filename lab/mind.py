import json, re, subprocess, time, urllib.request
def post(path, body):
    r = urllib.request.Request("http://127.0.0.1:8099" + path, json.dumps(body).encode(), {"Content-Type": "application/json"}); return json.load(urllib.request.urlopen(r, timeout=300))
t = time.time()
while True:
    try: urllib.request.urlopen("http://127.0.0.1:8099/health", timeout=2); break
    except Exception:
        if time.time() - t > 120: raise
        time.sleep(0.3)
print("ready after %.1f s" % (time.time() - t))
me = open("lab/small.md").read()
TRY = [("open spotify", r"\[pc open spotify\]"), ("can you launch the calculator for me", r"\[pc open .*calc"), ("next song please", r"\[pc (skip|next)"), ("its too loud, make it 20", r"\[pc volume 20\]"),
 ("turn on night light", r"\[pc turn on night light\]"), ("i dont want to see the seconds in the clock anymore", r"\[pc turn off seconds\]"), ("take a screenshot", r"\[pc screenshot\]"), ("find my physics notes", r"\[pc find .*physics"),
 ("remind me in half an hour to call my mum", r"\[remind 30 ?m.*\|.*mum"), ("remind me in 2 hours about the laundry", r"\[remind (2h|120 ?m).*laundry"), ("i need to study for 45 minutes", r"\[focus 45\]"), ("text ali on discord that i will be late", r"\[write .*ali.*discord.*late"),
 ("write an email to my teacher that i am sick", r"\[write .*(email|mail).*sick"), ("do a little dance", r"\[do dance\]"), ("my sister is called sara and she loves cats", r"\[remember .*sara"), ("pause the music", r"\[pc pause\]"), ("make the screen darker", r"\[pc darker\]"),
 ("what is the cheapest flight to dubai tomorrow", r"^(?!.*\[(pc|write|trip|remind)).*(internet|web|big brain|online)"), ("who are you?", r"^(?!.*\[(pc|write|remind|focus)).*lwk"), ("i failed my exam today", r"^\[mood (sad|worried|love)\](?!.*\[(pc|write|focus))"), ("what is 17 times 6", r"102"),
 ("explain what a black hole is in one sentence", r"^(?!.*\[(pc|write|remind|focus)).*(gravity|light)"), ("tell me something funny", r"^(?!.*\[(pc|write|remind|focus))"), ("should i go to sleep, its 3 am", r"^(?!.*\[(pc|write))")]
good = mood = long = 0; first = None; speeds = []
for say, want in TRY:
    t = time.time(); r = post("/v1/chat/completions", {"messages": [{"role": "system", "content": me}, {"role": "user", "content": say}], "max_tokens": 120, "temperature": 0.6, "chat_template_kwargs": {"enable_thinking": False}})
    a = r["choices"][0]["message"]["content"] or ""; d = r["timings"]; took = time.time() - t
    if first is None: first = "first answer %.1f s, prompt %d tokens at %.0f a second" % (took, d["prompt_n"], d["prompt_per_second"])
    ok = bool(re.search(want, a.replace("\n", " "), re.I)); good += ok; mood += a.startswith("[mood "); long += len(a.split()) > 45; speeds.append((took, d["predicted_per_second"]))
    print(("ok   " if ok else "FAIL ") + say + "  ->  " + a.replace("\n", " ")[:190])
print(first); print("right %d of %d, mood first %d, too long %d, answer takes %.1f s, %.1f words(tokens) a second" % (good, len(TRY), mood, long, sorted(s[0] for s in speeds)[12], sum(s[1] for s in speeds) / len(speeds)))
body = "You write for somebody. Answer only with JSON: {\"subject\": \"\", \"text\": \"\"}."
r = post("/v1/chat/completions", {"messages": [{"role": "system", "content": body}, {"role": "user", "content": "An email to my teacher Mrs Khan: I am sick and cannot come to school today. My name is Moon."}], "max_tokens": 300, "temperature": 0.4, "response_format": {"type": "json_object"}, "chat_template_kwargs": {"enable_thinking": False}})
print("email:", r["choices"][0]["message"]["content"].replace("\n", " ")[:600])
print("memory MB:", int(subprocess.run("ps -C llama-server -o rss= | head -1", shell=True, stdout=-1, text=True).stdout) // 1024)
