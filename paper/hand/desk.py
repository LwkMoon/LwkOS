"""The desk of LwkPaper: PDFs that are open, and everything that can be done to them.

One line of JSON in, one line out. Places on a page are in points from the top left, as you see the page.
"""
import base64
import html
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile

KEPT = 40
ROOM = 400 << 20
OPEN = {}
HANDS = None


class Paper:
    """One open file."""

    def __init__(self, doc, path, lock=""):
        self.doc, self.path, self.lock = doc, path, lock
        self.back, self.forth = [], []
        # How many changes there were, and how many of them are in the file.
        self.turn = self.kept = 0
        self.count = 0
        self.images = {}

    def page(self, n):
        if not 0 <= n < len(self.doc):
            raise HANDS.No("There is no such page.")
        return self.doc[n]

    def before(self):
        """Remembers how it is now, for going back."""
        self.back.append((self.turn, self.doc.tobytes()))
        self.forth.clear()
        while len(self.back) > KEPT or (len(self.back) > 1 and sum(len(b[1]) for b in self.back) > ROOM):
            self.back.pop(0)
        self.count += 1
        self.turn = self.count

    def go(self, take, put):
        if not take:
            return False
        put.append((self.turn, self.doc.tobytes()))
        self.turn, data = take.pop()
        self.doc = HANDS.mu().open("pdf", data)
        return True


def m():
    return HANDS.mu()


def no(why):
    raise HANDS.No(why)


def whole(file):
    with open(file, "rb") as f:
        return f.read()


def nums(r):
    return [round(float(v), 2) for v in r]


def ink(c, other=None):
    """"#e9a23d" as three numbers."""
    if not c:
        return other
    c = c.lstrip("#")
    return tuple(int(c[i:i + 2], 16) / 255 for i in (0, 2, 4))


def hexed(c):
    return "#" + "".join(f"{round(v * 255):02x}" for v in c) if c and len(c) == 3 else None


def straight(page):
    """A turned page is a headache for everything that is put on it, so its content is turned instead."""
    if page.rotation:
        page.remove_rotation()


# ---- Looking ---------------------------------------------------------------------------

def state(id, changed=None):
    p = OPEN[id]
    return {"id": id, "name": os.path.basename(p.path) if p.path else "New.pdf", "file": p.path, "dirty": p.turn != p.kept, "undo": bool(p.back), "redo": bool(p.forth),
            "lock": bool(p.lock), "changed": changed, "pages": [nums((q.width, q.height)) for q in (page.rect for page in p.doc)]}


def do_open(file, password=""):
    for id, p in OPEN.items():
        if p.path and os.path.exists(file) and os.path.samefile(p.path, file):
            return {**state(id), "again": True}
    end = file.rsplit(".", 1)[-1].lower()
    lock = ""
    try:
        data = whole(file)
    except OSError as e:
        no("It cannot be read: " + (e.strerror or "nobody knows why") + ".")
    if b"%PDF-" in data[:1024]:
        try:
            doc = m().open("pdf", data)
            locked = bool(doc.needs_pass)
        except Exception:
            no("It is damaged, or it is no PDF.")
        if locked and not doc.authenticate(password):
            return {"locked": True, "wrong": bool(password)}
        lock = password if locked else ""
        # Only now: before the password it has none.
        if not doc.page_count:
            no("It is damaged: there are no pages in it.")
        doc = m().open("pdf", doc.tobytes()) if lock else doc
    else:
        # Pictures and books become a new PDF next to them.
        doc, file = HANDS.load(file), os.path.splitext(file)[0] + ".pdf"
        end = "new"
    id = max(OPEN, default=0) + 1
    OPEN[id] = Paper(doc, file if end != "new" else "", lock)
    if end == "new":
        OPEN[id].turn = OPEN[id].count = 1
    toc = [[level, title, max(page - 1, 0)] for level, title, page in doc.get_toc()][:2000]
    return {**state(id), "toc": toc, "form": bool(doc.is_form_pdf), "signed": doc.get_sigflags() == 3, "wish": file if end == "new" else ""}


def do_new(w=595, h=842):
    doc = m().open()
    doc.new_page(width=w, height=h)
    id = max(OPEN, default=0) + 1
    OPEN[id] = Paper(doc, "")
    return {**state(id), "toc": []}


def do_close(id):
    OPEN.pop(id, None)
    return True


def do_page(id, n, scale=1.0):
    page = OPEN[id].page(n)
    # Plans of houses are huge.
    k = min(max(scale, 0.05), 6.0, (24e6 / max(page.rect.width * page.rect.height, 1)) ** 0.5)
    pix = page.get_pixmap(matrix=m().Matrix(k, k), alpha=False)
    photo = len(page.get_images()) and pix.width * pix.height > 1.5e6
    data = pix.tobytes("jpeg", jpg_quality=90) if photo else pix.tobytes("png")
    return f"data:image/{'jpeg' if photo else 'png'};base64,{base64.b64encode(data).decode()}"


def do_words(id, n):
    page = OPEN[id].page(n)
    turn = page.rotation_matrix
    links = [{"rect": nums(l["from"] * turn), "to": l.get("uri") or l.get("page")} for l in page.get_links() if l.get("uri") or l.get("page", -1) is not None]
    return {"words": [[*nums(m().Rect(w[:4]) * turn), w[4], w[5] * 1000 + w[6]] for w in page.get_text("words")], "links": [l for l in links if l["to"] not in (None, -1)]}


def do_find(id, text, start=0, many=25):
    """A few pages at a time, so that the window never waits."""
    p, out = OPEN[id], []
    stop = min(start + many, len(p.doc))
    for n in range(start, stop):
        page = p.doc[n]
        out += [[n, nums(r * page.rotation_matrix)] for r in page.search_for(text)]
    return {"hits": out, "next": stop if stop < len(p.doc) else None}


# ---- The words that are there ----------------------------------------------------------

def pieces(page):
    """The paragraphs of a page with how each word looks, so that they can be written again."""
    out = []
    for b in page.get_text("dict", flags=m().TEXT_PRESERVE_WHITESPACE | m().TEXT_PRESERVE_LIGATURES)["blocks"]:
        lines = [l for l in b.get("lines", []) if abs(l["dir"][0] - 1) < 0.01 and any(s["text"].strip() for s in l["spans"])]
        for group in grouped(lines):
            first = group[0]["spans"][0]
            x0, x1 = min(l["bbox"][0] for l in group), max(l["bbox"][2] for l in group)
            box = m().Rect(x0, min(l["bbox"][1] for l in group), x1, max(l["bbox"][3] for l in group))
            size = statistics.median(s["size"] for l in group for s in l["spans"])
            steps = [b["spans"][0]["origin"][1] - a["spans"][0]["origin"][1] for a, b in zip(group, group[1:])]
            runs = []
            for i, l in enumerate(group):
                for s in l["spans"]:
                    look = {"font": s["font"], "size": round(s["size"], 2), "color": f"#{s['color']:06x}", "bold": bool(s["flags"] & 16), "italic": bool(s["flags"] & 2),
                            "serif": bool(s["flags"] & 4), "mono": bool(s["flags"] & 8)}
                    if runs and runs[-1]["look"] == look:
                        runs[-1]["text"] += s["text"]
                    else:
                        runs.append({"text": s["text"], "look": look})
                if i + 1 < len(group):
                    # Did the line end because it was full?
                    word = group[i + 1]["spans"][0]["text"].split(" ")[0]
                    full = l["bbox"][2] + (len(word) + 1) * size * 0.42 > x1
                    runs[-1]["text"] = runs[-1]["text"].rstrip() + (" " if full else "\n")
            out.append({"rect": nums(box * page.rotation_matrix), "lines": [nums(l["bbox"]) for l in group], "at": nums(first["origin"]), "size": round(size, 2),
                        "step": round(statistics.median(steps) / size, 3) if steps and size else 1.2, "align": aligned(group, x0, x1), "runs": runs})
    return out


def grouped(lines):
    """What stands side by side is a table or columns, and each of it is its own."""
    joined = []
    for l in lines:
        last = joined[-1] if joined else None
        if last and abs(last["spans"][0]["origin"][1] - l["spans"][0]["origin"][1]) < 1 and 0 <= l["bbox"][0] - last["bbox"][2] < l["spans"][0]["size"] * 0.6:
            last = joined[-1] = {**last, "spans": last["spans"] + l["spans"]}
            last["bbox"] = (last["bbox"][0], min(last["bbox"][1], l["bbox"][1]), l["bbox"][2], max(last["bbox"][3], l["bbox"][3]))
        else:
            joined.append(l)
    beside = any(a["spans"][0]["origin"][1] >= b["spans"][0]["origin"][1] - 2 for a, b in zip(joined, joined[1:]))
    return [[l] for l in joined] if beside else [joined] if joined else []


def aligned(group, x0, x1):
    if len(group) < 2:
        return "left"
    near = lambda k: all(abs(a - b) < 2 for a, b in k)
    left = near((l["bbox"][0], x0) for l in group[1:])
    right = near((l["bbox"][2], x1) for l in group[:-1])
    if left:
        return "justify" if right and len(group) > 2 else "left"
    if near((l["bbox"][2], x1) for l in group):
        return "right"
    return "center" if near(((l["bbox"][0] + l["bbox"][2]) / 2, (x0 + x1) / 2) for l in group) else "left"


def do_pieces(id, n):
    page = OPEN[id].page(n)
    if page.rotation:
        # A copy, turned the same way as the page will be when it is changed.
        copy = m().open()
        copy.insert_pdf(page.parent, from_page=n, to_page=n)
        page = copy[0]
        straight(page)
    return pieces(page)


def family(name):
    """"ABCDEF+TimesNewRomanPS-BoldMT" is Times New Roman."""
    name = re.split(r"[-,]", name.split("+")[-1])[0]
    name = re.sub(r"(PSMT|PS|MT|Std|Pro)$", "", name)
    return re.sub(r"(?<=[a-z])(?=[A-Z])", " ", name).strip() or "Sans"


# As wide as the ones that are not free, letter by letter.
SAME = {"helvetica": "Liberation Sans", "arial": "Liberation Sans", "times": "Liberation Serif", "timesnewroman": "Liberation Serif", "courier": "Liberation Mono",
        "couriernew": "Liberation Mono", "calibri": "Carlito", "cambria": "Caladea"}


class Fonts:
    """The font of the file itself if it has all the letters, or the nearest one that is installed."""

    def __init__(self, doc=None, page=None):
        self.doc, self.page, self.archive, self.css, self.known = doc, page, m().Archive(), [], {}

    def own(self, name, text):
        for ref, _, _, base, *_ in (self.page.get_fonts() if self.page else []):
            if base.split("+")[-1] == name.split("+")[-1]:
                try:
                    data = self.doc.extract_font(ref)[3]
                    font = m().Font(fontbuffer=data) if data else None
                    if font and all(font.has_glyph(ord(c)) for c in text if not c.isspace()):
                        return data
                except Exception:
                    pass
        return None

    def use(self, look, text):
        bold, italic, name = look.get("bold"), look.get("italic"), look.get("font") or "Sans"
        key = (name, bool(bold), bool(italic), look.get("as"))
        if key not in self.known:
            data = None if look.get("as") else self.own(name, text)
            if not data:
                ask = look.get("as") or family(name)
                other = "monospace" if look.get("mono") else "serif" if look.get("serif") else "sans-serif"
                ask = SAME.get(ask.lower().replace(" ", ""), ask)
                want = f"{ask},{other}:weight={200 if bold else 80}:slant={100 if italic else 0}"
                file = subprocess.run(["fc-match", "-f", "%{file}", want], capture_output=True, text=True).stdout
                data = whole(file) if file.lower().endswith((".ttf", ".otf")) else None
            face = f"f{len(self.known)}"
            if data:
                self.archive.add(data, face)
                self.css.append(f"@font-face{{font-family:{face};src:url({face})}}")
            self.known[key] = face if data else "sans-serif"
        return self.known[key]


RIGHT = re.compile("[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff]")


def written(runs, fonts, align, step):
    """The words as a page of HTML."""
    every = "".join(r["text"] for r in runs)
    parts = []
    for r in runs:
        look = r["look"]
        same = "".join(q["text"] for q in runs if q["look"].get("font") == look.get("font"))
        face = fonts.use(look, same)
        about = f"font-family:{face};font-size:{float(look['size'])}px;color:{look.get('color') or '#000000'}"
        if look.get("under"):
            about += ";text-decoration:underline"
        text = html.escape(r["text"], quote=False).replace("\n", "<br/>")
        text = re.sub(" (?= )|^ | $", "\u00a0", text) if text.strip() else text
        parts.append(f'<span style="{about}">{text}</span>')
    way = "rtl" if RIGHT.search(every) else "ltr"
    side = "right" if way == "rtl" and align in ("left", "justify") else align
    return f'<p dir="{way}" style="margin:0;text-align:{side};line-height:{step}">{"".join(parts)}</p>'


def put(page, rect, runs, fonts, align="left", step=1.2, at=None):
    """Writes words on the page. `at` is where the first letter of the old ones stood. Gives the height."""
    body, css = written(runs, fonts, align, step), ""
    css = "".join(fonts.css)
    room = m().Rect(rect.x0, 0, rect.x1, max(rect.height, page.rect.height))
    # First on a piece of paper of its own, to see where it lands.
    test = m().open()
    sheet = test.new_page(width=page.rect.width, height=room.height + 10)
    spare, scale = sheet.insert_htmlbox(room, body, css=css, archive=fonts.archive, scale_low=0)
    spans = [s for b in sheet.get_text("dict")["blocks"] for l in b.get("lines", []) for s in l["spans"] if s["text"].strip()]
    if not spans:
        no("There is nothing to write.")
    top = spans[0]["origin"][1]
    dy = at[1] - top if at else rect.y0
    dx = at[0] - spans[0]["origin"][0] if at and align in ("left", "justify") and not RIGHT.search(spans[0]["text"]) else 0
    low = max(s["bbox"][3] for s in spans) + dy
    if low > page.rect.height + 2 and not at:
        dy -= low - page.rect.height
    box = m().Rect(room.x0 + dx, dy, room.x1 + dx, dy + room.height)
    page.insert_htmlbox(box, body, css=css, archive=fonts.archive, scale_low=0)
    return low


def wipe(page, boxes, words=True, pictures=False, lines=False, fill=False):
    """Takes things out of the page for good. Links stay."""
    k = m()
    if any(a.type[0] == k.PDF_ANNOT_REDACT for a in page.annots() or []):
        no("Another program left marks for blackening on this page. Finish that there first.")
    links = [l for l in page.get_links()]
    for r in boxes:
        page.add_redact_annot(r, fill=fill, cross_out=False)
    page.apply_redactions(images=k.PDF_REDACT_IMAGE_PIXELS if pictures else k.PDF_REDACT_IMAGE_NONE,
                          graphics=k.PDF_REDACT_LINE_ART_REMOVE_IF_TOUCHED if lines else k.PDF_REDACT_LINE_ART_NONE,
                          text=k.PDF_REDACT_TEXT_REMOVE if words else k.PDF_REDACT_TEXT_NONE)
    # The page still remembers the old ones.
    page = page.parent.reload_page(page)
    there = [nums(l["from"]) for l in page.get_links()]
    for l in links:
        if nums(l["from"]) not in there and not (fill and any(k.Rect(b).intersects(l["from"]) for b in boxes)):
            l = {a: b for a, b in l.items() if a not in ("xref", "id")}
            try:
                page.insert_link(l)
            except Exception as e:
                print(f"lwkpaper: a link is gone: {e}", file=sys.stderr)
    return page


def do_write(id, n, piece, runs, dx=0, dy=0, wide=0):
    """Writes a paragraph again. Without words it is gone."""
    p = OPEN[id]
    page = p.page(n)
    straight(page)
    fonts = Fonts(p.doc, page)
    runs = [r for r in runs if r["text"]]
    empty = not "".join(r["text"] for r in runs).strip()
    # The fonts have to be looked at before the old words are gone.
    if not empty:
        written(runs, fonts, "left", 1.2)
    # Only the middle of each line: the next one may be very near.
    boxes = []
    for x0, y0, x1, y1 in piece["lines"]:
        h = y1 - y0
        boxes.append(m().Rect(x0, y0 + h * 0.42, x1, y0 + h * 0.62))
    page = wipe(page, boxes)
    if not empty:
        x0, x1 = min(l[0] for l in piece["lines"]), max(l[2] for l in piece["lines"])
        right, align = page.rect.width, piece.get("align", "left")
        if wide:
            x1 = x0 + wide
        elif len(piece["lines"]) == 1:
            # One line may grow up to the edge.
            edge = max(min(x0, right - x1, 40), 8)
            x1 = max(x1 + 2, right - edge)
        else:
            x1 += 1.5
        put(page, m().Rect(x0 + dx, 0, x1 + dx, page.rect.height), runs, fonts, align, piece.get("step", 1.2), (piece["at"][0] + dx, piece["at"][1] + dy))
    return [n]


def do_text(id, n, rect, runs, align="left"):
    """New words in a box."""
    p = OPEN[id]
    page = p.page(n)
    straight(page)
    put(page, m().Rect(rect), [r for r in runs if r["text"]], Fonts(), align, 1.25)
    return [n]


# ---- Pictures --------------------------------------------------------------------------

def tokens(data):
    """The words of a page's own language, with where they begin and end."""
    i, n = 0, len(data)
    space, stop = b" \t\r\n\f\0", b" \t\r\n\f\0()<>[]{}/%"
    while i < n:
        c = data[i:i + 1]
        if c in (b"", b" ", b"\t", b"\r", b"\n", b"\f", b"\0"):
            i += 1
            continue
        a = i
        if c == b"%":
            while i < n and data[i] not in b"\r\n":
                i += 1
            continue
        if c == b"(":
            deep = 0
            while i < n:
                if data[i] == 92:
                    i += 1
                elif data[i] == 40:
                    deep += 1
                elif data[i] == 41:
                    deep -= 1
                    if not deep:
                        break
                i += 1
            i += 1
        elif data[i:i + 2] in (b"<<", b">>"):
            i += 2
        elif c == b"<":
            i = data.find(b">", i) + 1 or n
        elif c in b"[]{})>":
            i += 1
        else:
            i += 1
            while i < n and data[i] not in stop:
                i += 1
        word = data[a:i]
        yield a, i, word
        if word == b"ID":
            # A picture right in the middle of it.
            while i < n:
                i = data.find(b"EI", i)
                if i < 0:
                    return
                if data[i - 1] in space and (i + 2 >= n or data[i + 2] in stop):
                    break
                i += 2


def placed(page):
    """Where each picture of the page is painted: its name, where that is said, and how it lies."""
    k = m()
    own = {i[7]: i[0] for i in page.get_images(full=True) if not i[9]}
    out, held, now, last = [], [], k.Matrix(1, 1), []
    for a, b, w in tokens(page.read_contents()):
        if w == b"q":
            held.append(k.Matrix(now))
        elif w == b"Q":
            now = held.pop() if held else now
        elif w == b"cm" and len(last) >= 6:
            try:
                now = k.Matrix(*(float(v[2]) for v in last[-6:])) * now
            except ValueError:
                pass
        elif w == b"Do" and last:
            name = last[-1][2][1:].decode("latin-1")
            if name in own:
                rect = (k.Rect(0, 0, 1, 1) * now * page.transformation_matrix).normalize()
                out.append({"ref": own[name], "from": last[-1][0], "to": b, "way": now, "rect": rect})
        last = [*last[-6:], (a, b, w)]
    return out


def do_images(id, n):
    page = OPEN[id].page(n)
    return [{"i": i, "rect": nums(p["rect"] * page.rotation_matrix)} for i, p in enumerate(placed(page)) if p["rect"].width > 4 and p["rect"].height > 4]


def rewrite(p, page, data):
    """Other pages may share the old one, so it gets a new one."""
    ref = p.doc.get_new_xref()
    p.doc.update_object(ref, "<<>>")
    p.doc.update_stream(ref, data)
    page.set_contents(ref)


def do_image(id, n, i, rect=None, turn=0, file=None, gone=False):
    """Moves a picture, makes it larger, turns it, puts another one there or takes it away."""
    p, k = OPEN[id], m()
    page = p.page(n)
    straight(page)
    all = placed(page)
    if not 0 <= i < len(all):
        no("This picture cannot be changed.")
    it, data = all[i], page.read_contents()
    if gone or file:
        rewrite(p, page, data[:it["from"]] + data[it["to"]:])
        if file:
            page.insert_image(it["rect"], stream=picture(file))
        return [n]
    c = it["way"]
    back = ~page.transformation_matrix
    a = (it["rect"] * back).normalize()
    b = (k.Rect(rect) * back).normalize() if rect else a
    if a.is_empty or b.is_empty:
        no("It would be too small to see.")
    way = k.Matrix(1, 0, 0, 1, -a.x0, -a.y0) * k.Matrix(b.width / a.width, b.height / a.height) * k.Matrix(1, 0, 0, 1, b.x0, b.y0)
    if turn:
        x, y = (b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2
        way = way * k.Matrix(1, 0, 0, 1, -x, -y) * k.Matrix(0, -1, 1, 0, 0, 0) * k.Matrix(1, 0, 0, 1, x, y)
    inverse = ~c
    if not any(inverse):
        no("This picture cannot be changed.")
    now = c * way * inverse
    said = b"q " + " ".join(f"{v:.6f}" for v in now).encode() + b" cm " + data[it["from"]:it["to"]] + b" Q"
    rewrite(p, page, data[:it["from"]] + said + data[it["to"]:])
    return [n]


def picture(file):
    """The bytes of a picture, as it was held when it was taken."""
    if file.startswith("data:"):
        return base64.b64decode(file.partition(",")[2])
    end = file.rsplit(".", 1)[-1].lower()
    if end == "svg":
        return m().open(file)[0].get_pixmap(dpi=200, alpha=True).tobytes("png")
    made = subprocess.run(["magick", file + "[0]", "-auto-orient", "-quality", "93", "jpg:-" if end in ("jpg", "jpeg", "heic", "heif") else "png:-"], capture_output=True)
    if made.returncode or not made.stdout:
        no("This picture cannot be read.")
    return made.stdout


def do_peek(id, file, signature=False):
    """How a picture looks before it is on the page. Of a signature on paper only the ink stays."""
    how = ["-auto-orient", "-resize", "1000x1000>"]
    if signature:
        how += ["-colorspace", "Gray", "-contrast-stretch", "3%x45%", "(", "+clone", "-negate", ")", "-alpha", "off", "-compose", "CopyOpacity", "-composite",
                "-channel", "RGB", "-fill", "#14110d", "-colorize", "100", "+channel", "-trim", "+repage"]
    made = subprocess.run(["magick", file + "[0]", *how, "png:-"], capture_output=True)
    if made.returncode or not made.stdout:
        no("This picture cannot be read.")
    return "data:image/png;base64," + base64.b64encode(made.stdout).decode()


def do_stamp(id, n, rect, file):
    """A new picture, or a signature."""
    page = OPEN[id].page(n)
    straight(page)
    page.insert_image(m().Rect(rect), stream=picture(file), keep_proportion=True)
    return [n]


# ---- Marks, which can be taken off again -----------------------------------------------

KINDS = {"Highlight": "add_highlight_annot", "Underline": "add_underline_annot", "StrikeOut": "add_strikeout_annot", "Squiggly": "add_squiggly_annot"}


def do_mark(id, n, kind, color="#f4c877", rects=(), points=(), rect=None, width=2, text="", fill=None, opacity=1):
    page = OPEN[id].page(n)
    straight(page)
    k = m()
    if kind in KINDS:
        if not rects:
            no("Draw over some words first.")
        a = getattr(page, KINDS[kind])([k.Rect(r).quad for r in rects])
    elif kind == "Ink":
        a = page.add_ink_annot([[tuple(q) for q in s] if len(s) > 1 else [tuple(s[0]), (s[0][0] + 0.1, s[0][1])] for s in points])
    elif kind in ("Line", "Arrow"):
        a = page.add_line_annot(tuple(points[0]), tuple(points[1]))
        if kind == "Arrow":
            a.set_line_ends(k.PDF_ANNOT_LE_NONE, k.PDF_ANNOT_LE_CLOSED_ARROW)
    elif kind == "Square":
        a = page.add_rect_annot(k.Rect(rect))
    elif kind == "Circle":
        a = page.add_circle_annot(k.Rect(rect))
    elif kind == "Note":
        a = page.add_text_annot(tuple(points[0]), text, icon="Note")
    else:
        no(f"Nobody knows {kind}.")
    paint = {"stroke": ink(color)}
    if fill and kind in ("Square", "Circle"):
        paint["fill"] = ink(fill)
    if kind == "Arrow":
        paint["fill"] = ink(color)
    a.set_colors(paint)
    if kind in ("Ink", "Line", "Arrow", "Square", "Circle"):
        a.set_border(width=width)
    if text:
        a.set_info(content=text)
    a.update(opacity=opacity if opacity < 1 else None)
    return [n]


def found(page, ref):
    return next((a for a in page.annots() or [] if a.xref == ref), None) or no("It is not there any more.")


def do_marks(id, n):
    page = OPEN[id].page(n)
    out = []
    for a in page.annots() or []:
        out.append({"ref": a.xref, "kind": a.type[1], "rect": nums(a.rect * page.rotation_matrix), "color": hexed(a.colors.get("stroke")), "text": a.info.get("content", "")})
    return out


def do_remark(id, n, ref, rect=None, color=None, text=None, gone=False):
    page = OPEN[id].page(n)
    straight(page)
    a = found(page, ref)
    if gone:
        page.delete_annot(a)
        return [n]
    if rect:
        a.set_rect(m().Rect(rect))
    if color:
        a.set_colors({"stroke": ink(color), **({"fill": ink(color)} if a.colors.get("fill") else {})})
    if text is not None:
        a.set_info(content=text)
    a.update()
    return [n]


def do_black(id, n, rects, color="#000000"):
    """Blackens for real: what was under it is not in the file any more."""
    page = OPEN[id].page(n)
    straight(page)
    wipe(page, [m().Rect(r) for r in rects], pictures=True, lines=True, fill=ink(color))
    return [n]


# ---- Forms -----------------------------------------------------------------------------

def do_fields(id, n):
    page = OPEN[id].page(n)
    out = []
    for w in page.widgets() or []:
        on = w.on_state() if w.field_type_string in ("CheckBox", "RadioButton") else None
        out.append({"ref": w.xref, "kind": w.field_type_string, "name": w.field_label or w.field_name, "rect": nums(w.rect * page.rotation_matrix), "on": bool(on) and w.field_value == on,
                    "value": w.field_value if isinstance(w.field_value, str) else "", "choices": [c if isinstance(c, str) else c[1] for c in (w.choice_values or [])],
                    "many": bool((w.field_flags or 0) & 4096), "locked": bool((w.field_flags or 0) & 1), "size": w.text_fontsize or 0, "most": w.text_maxlen or 0})
    return out


def do_fill(id, n, ref, value):
    page = OPEN[id].page(n)
    for w in page.widgets() or []:
        if w.xref == ref:
            w.field_value = value
            w.update()
            return [n]
    no("It is not there any more.")


# ---- Pages -----------------------------------------------------------------------------

def do_order(id, order):
    """The pages in a new order. What is not in it is gone."""
    p = OPEN[id]
    if not order or any(not 0 <= n < len(p.doc) for n in order):
        no("At least one page has to stay.")
    p.doc.select(order)
    return "all"


def do_turn(id, which, by):
    p = OPEN[id]
    for n in which:
        page = p.page(n)
        page.set_rotation((page.rotation + by) % 360)
    return which


def do_twice(id, which):
    p = OPEN[id]
    for n in sorted(which, reverse=True):
        p.doc.fullcopy_page(n, n + 1 if n + 1 < len(p.doc) else -1)
    return "all"


def do_blank(id, at):
    p = OPEN[id]
    r = p.page(max(min(at, len(p.doc)) - 1, 0)).rect
    p.doc.new_page(at if at < len(p.doc) else -1, width=r.width, height=r.height)
    return "all"


def do_insert(id, files, at):
    p = OPEN[id]
    for f in files:
        more = HANDS.load(f)
        p.doc.insert_pdf(more, start_at=at if at < len(p.doc) else -1)
        at += len(more)
    return "all"


def do_crop(id, which, rect=None):
    """Without a place it is whole again."""
    p, k = OPEN[id], m()
    for n in which:
        page = p.page(n)
        straight(page)
        if not rect:
            page.set_cropbox(page.mediabox)
            continue
        x, y = page.cropbox_position
        new = k.Rect(rect) + (x, y, x, y)
        # In here the top is zero, in the file the bottom is.
        new = new & k.Rect(0, 0, page.mediabox.width, page.mediabox.height)
        if new.width < 20 or new.height < 20:
            no("That would be too small to see.")
        page.set_cropbox(new)
    return which


def do_extract(id, which, to):
    out = m().open()
    for n in which:
        out.insert_pdf(OPEN[id].doc, from_page=n, to_page=n)
    HANDS.save(out, to)
    return to


def sheet_font(text, bold=True):
    font = m().Font("hebo" if bold else "helv")
    if all(font.has_glyph(ord(c)) for c in text if not c.isspace()):
        return font
    file = subprocess.run(["fc-match", "-f", "%{file}", "sans-serif:charset=" + " ".join(f"{ord(c):x}" for c in set(text) if not c.isspace())], capture_output=True, text=True).stdout
    return m().Font(fontfile=file) if file.lower().endswith((".ttf", ".otf")) else font


def do_water(id, which, text, color="#8a8a8a", opacity=0.25, slanted=True):
    """Large words across the page."""
    p, k = OPEN[id], m()
    text = text.strip() or no("What should it say?")
    font = sheet_font(text)
    for n in which:
        page = p.page(n)
        straight(page)
        w, h = page.rect.width, page.rect.height
        room = (w * w + h * h) ** 0.5 * 0.62 if slanted else w * 0.8
        size = min(room / max(font.text_length(text, 1), 0.1), h * 0.3)
        long = font.text_length(text, size)
        pen = k.TextWriter(page.rect, opacity=opacity, color=ink(color))
        pen.append((w / 2 - long / 2, h / 2 + size * 0.35), text, font=font, fontsize=size)
        import math

        pen.write_text(page, morph=(k.Point(w / 2, h / 2), k.Matrix(math.degrees(math.atan2(h, w)) if slanted else 0)))
    return which


def do_numbers(id, which, form="{n} / {all}", place="bottom", size=10, color="#555555"):
    """"Page {n} of {all}" on each of them."""
    p, k = OPEN[id], m()
    for i, n in enumerate(which):
        page = p.page(n)
        straight(page)
        text = form.replace("{n}", str(i + 1)).replace("{all}", str(len(which))).replace("{file}", os.path.splitext(os.path.basename(p.path or "New"))[0])
        font = sheet_font(text, False)
        long = font.text_length(text, size)
        w, h = page.rect.width, page.rect.height
        x = 36 if place.endswith("left") else w - 36 - long if place.endswith("right") else w / 2 - long / 2
        y = 28 if place.startswith("top") else h - 22
        pen = k.TextWriter(page.rect, color=ink(color))
        pen.append((x, y), text, font=font, fontsize=size)
        pen.write_text(page)
    return which


# ---- The whole file --------------------------------------------------------------------

def do_read(id, which):
    """Scans: the words in the pictures can be found and copied then."""
    p = OPEN[id]
    for n in which:
        straight(p.page(n))
    if not HANDS.read(p.doc, which):
        no("There was nothing to read: its words can be found already, or there are none.")
    return which


def do_look(id, n, rect):
    """Reads what is in a box, also in a picture."""
    page = OPEN[id].page(n)
    pix = page.get_pixmap(dpi=300, alpha=False, clip=m().Rect(rect))
    there = set(subprocess.run(["tesseract", "--list-langs"], capture_output=True, text=True).stdout.split())
    languages = "+".join(l for l in HANDS.LANGUAGES.split("+") if l in there) or "eng"
    with tempfile.NamedTemporaryFile(suffix=".png") as f:
        f.write(pix.tobytes("png"))
        f.flush()
        said = subprocess.run(["tesseract", f.name, "stdout", "-l", languages, "--psm", "6", "--dpi", "300"], capture_output=True, text=True).stdout
    return said.strip()


def do_bake(id):
    """Marks and filled fields become part of the pages."""
    OPEN[id].doc.bake()
    return "all"


def do_clean(id):
    """Who made it, when and with what, and everything nobody sees."""
    doc = OPEN[id].doc
    doc.scrub(metadata=True, xml_metadata=True, attached_files=True, embedded_files=True, hidden_text=False, javascript=True, thumbnails=True, redactions=True,
              clean_pages=True, remove_links=False, reset_fields=False, reset_responses=False)
    doc.set_metadata({})
    return "all"


def do_lock(id, password):
    """Only kept until it is saved with it."""
    p = OPEN[id]
    p.lock = password
    p.count += 1
    p.turn = p.count
    return True


def do_text_of(id, which):
    """All the words, for asking about them."""
    p = OPEN[id]
    return "\n\n".join(f"[Page {n + 1}]\n{p.page(n).get_text('text', sort=True).strip()}" for n in which)


def written_to(p, to):
    k = m()
    safe = {"encryption": k.PDF_ENCRYPT_AES_256, "user_pw": p.lock, "owner_pw": p.lock} if p.lock else {"encryption": k.PDF_ENCRYPT_NONE}
    p.doc.save(to, garbage=3, deflate=True, use_objstms=1, **safe)


def do_save(id, to=None):
    """First next to it, and only when that is whole it takes its place."""
    p = OPEN[id]
    to = os.path.realpath(to or p.path or no("It needs a name first."))
    temp = os.path.join(os.path.dirname(to), f".{os.path.basename(to)}.{os.getpid()}.part")
    try:
        written_to(p, temp)
        if os.path.exists(to):
            os.chmod(temp, os.stat(to).st_mode & 0o777)
        with open(temp, "rb") as f:
            os.fsync(f.fileno())
        os.replace(temp, to)
    except OSError as e:
        no("It could not be saved: " + (e.strerror or "nobody knows why") + ".")
    except Exception as e:
        no("It could not be saved: " + str(e)[:120])
    finally:
        if os.path.exists(temp):
            os.remove(temp)
    p.path, p.kept = to, p.turn
    return state(id)


def do_copy(id, to):
    """A copy for a printer or another app. The file itself stays as it is."""
    written_to(OPEN[id], to)
    return to


def do_undo(id):
    p = OPEN[id]
    p.go(p.back, p.forth)
    return state(id, "all")


def do_redo(id):
    p = OPEN[id]
    p.go(p.forth, p.back)
    return state(id, "all")


CHANGES = {"write", "text", "image", "stamp", "mark", "remark", "black", "fill", "order", "turn", "twice", "blank", "insert", "crop", "water", "numbers", "read", "bake", "clean"}


def answer(ask):
    what = ask.pop("do", "")
    way = globals().get("do_" + what)
    if not way:
        no(f"Nobody knows {what}.")
    if "id" in ask and ask["id"] not in OPEN:
        no("It is not open any more.")
    if what not in CHANGES:
        return way(**ask)
    p = OPEN[ask["id"]]
    p.before()
    try:
        return state(ask["id"], way(**ask))
    except Exception:
        # Half a change is worse than none.
        p.turn, data = p.back.pop()
        p.doc = m().open("pdf", data)
        raise


def serve(hands):
    global HANDS
    HANDS = hands
    for line in sys.stdin:
        try:
            said = {"ok": answer(json.loads(line))}
        except hands.No as e:
            said = {"no": str(e)}
        except Exception as e:
            print(f"lwkpaper: {type(e).__name__}: {e}", file=sys.stderr, flush=True)
            said = {"no": "That did not work with this file."}
        print(json.dumps(said), flush=True)
    return 0
