# Devanagari to the Roman letters people type
import re
C = dict(zip("कखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसह", "k kh g gh n ch chh j jh n t th d dh n t th d dh n p ph b bh m y r l v sh sh s h".split()))
N = {"क": "q", "ख": "kh", "ग": "gh", "ज": "z", "ड": "d", "ढ": "dh", "फ": "f", "झ": "zh", "य": "y"}
V = dict(zip("अआइईउऊऋएऐओऔऑऍ", "a aa i ee u oo ri e ai o au o e".split())); M = dict(zip("ािीुूृेैोौॉॅ", "aa i ee u oo ri e ai o au o e".split()))
SMALL = {"है": "hai", "हैं": "hain", "में": "mein", "मैं": "main", "नहीं": "nahi", "यह": "ye", "ये": "ye", "वह": "wo", "वो": "wo", "और": "aur", "का": "ka", "की": "ki", "के": "ke", "को": "ko", "से": "se", "कि": "ke", "क्या": "kya", "हाँ": "haan", "हां": "haan", "तो": "to", "भी": "bhi", "ही": "hi", "पर": "par", "था": "tha", "थी": "thi", "थे": "the", "हो": "ho", "कर": "kar", "करो": "karo", "ना": "na", "न": "na", "मेरा": "mera", "मेरी": "meri", "मेरे": "mere", "बहुत": "bohat", "हूँ": "hoon", "हूं": "hoon", "दो": "do", "लो": "lo"}
def word(w):
    if w in SMALL: return SMALL[w]
    out, i = [], 0  # [consonant or '', vowel or None (inherent)]
    w = w.replace("\u0958", "क़").replace("\u095b", "ज़").replace("\u095e", "फ़").replace("\u095c", "ड़").replace("\u095d", "ढ़")
    while i < len(w):
        c = w[i]; i += 1
        if c in C:
            r = C[c]
            if i < len(w) and w[i] == "़": r = N.get(c, r); i += 1
            v = "A"
            if i < len(w) and w[i] == "्": v = ""; i += 1
            elif i < len(w) and w[i] in M: v = M[w[i]]; i += 1
            out.append([r, v])
        elif c in V: out.append(["", V[c]])
        elif c in "ंँ": out.append(["n", ""]) if out else None
        elif c == "ः": out.append(["h", ""])
        elif c not in "़्": out.append([c, ""])
    # the silent a: at the end, and between two syllables that have vowels
    if len(out) > 1 and out[-1][1] == "A": out[-1][1] = ""
    for k in range(len(out) - 2, 0, -1):
        if out[k][1] == "A" and out[k - 1][1] and out[k + 1][1]: out[k][1] = ""
    t = "".join(a + ("a" if v == "A" else v) for a, v in out)
    t = re.sub("aa$", "a", t); t = re.sub("ee$", "i", t); t = re.sub("oo$", "u", t)
    return t
def roman(t): return re.sub(r"[\u0900-\u0963\u0970-\u097f]+", lambda m: word(m[0]), t).replace("।", ".")
