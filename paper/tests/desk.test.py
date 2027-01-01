"""The desk with real papers. Needs PyMuPDF."""
import importlib.machinery
import importlib.util
import io
import os
import shutil
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))


def module(name, path):
    spec = importlib.util.spec_from_loader(name, importlib.machinery.SourceFileLoader(name, path))
    it = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(it)
    return it


sys.dont_write_bytecode = True
hands = module("hands", os.path.join(HERE, "../../turn/hand/lwk-paper"))
desk = module("desk", os.path.join(HERE, "../hand/desk.py"))
desk.HANDS = hands
mu = hands.mu()
LONG = ("The moon rose over the roofs of the old town and nobody saw it, because everybody was looking at a screen. "
        "It did not mind. It had time, and it came back every evening to look whether somebody would look up.")
RED = mu.Pixmap(mu.csRGB, mu.IRect(0, 0, 40, 20))
RED.set_rect(RED.irect, (255, 0, 0))


def do(what, **more):
    return desk.answer({"do": what, **more})


class Desk(unittest.TestCase):
    def setUp(self):
        self.at = tempfile.mkdtemp()
        doc = mu.open()
        page = doc.new_page()
        page.insert_text((72, 80), "Invoice number 4711", fontsize=18, fontname="hebo")
        page.insert_textbox((72, 120, 400, 260), LONG, fontsize=11, fontname="tiro", color=(0, 0, 0.6))
        page.insert_text((72, 300), "Apples", fontsize=11)
        page.insert_text((300, 300), "12.50", fontsize=11)
        page.insert_image((72, 400, 172, 450), pixmap=RED)
        page.insert_link({"kind": mu.LINK_URI, "from": mu.Rect(72, 110, 200, 135), "uri": "https://example.org"})
        doc.new_page().insert_text((72, 80), "Second page")
        doc.new_page().insert_text((72, 80), "Third page")
        self.file = os.path.join(self.at, "a.pdf")
        doc.save(self.file)
        self.id = do("open", file=self.file)["id"]

    def tearDown(self):
        do("close", id=self.id)
        shutil.rmtree(self.at)

    def words(self, n=0):
        return " ".join(w[4] for w in do("words", id=self.id, n=n)["words"])

    def color(self, x, y, n=0):
        pix = desk.OPEN[self.id].doc[n].get_pixmap(alpha=False)
        return pix.pixel(int(x), int(y))

    def piece(self, word, n=0):
        return next(p for p in do("pieces", id=self.id, n=n) if word in "".join(r["text"] for r in p["runs"]))

    def write(self, piece, old, new, **more):
        runs = [{**r, "text": r["text"].replace(old, new)} for r in piece["runs"]]
        return do("write", id=self.id, n=0, piece=piece, runs=runs, **more)

    def test_shows(self):
        self.assertTrue(do("page", id=self.id, n=0, scale=1).startswith("data:image/png;base64,"))
        self.assertEqual(do("find", id=self.id, text="page", start=0)["hits"][0][0], 1)
        links = do("words", id=self.id, n=0)["links"]
        self.assertEqual(links[0]["to"], "https://example.org")
        with self.assertRaises(hands.No):
            do("page", id=self.id, n=9)

    def test_writes_a_word_again_where_it_was(self):
        p = self.piece("Invoice")
        s = self.write(p, "4711", "1234")
        self.assertEqual((s["changed"], s["undo"], s["dirty"]), ([0], True, True))
        self.assertIn("Invoice number 1234", self.words())
        self.assertNotIn("4711", self.words())
        q = self.piece("Invoice")
        self.assertAlmostEqual(q["at"][0], p["at"][0], delta=0.6)
        self.assertAlmostEqual(q["at"][1], p["at"][1], delta=0.6)
        self.assertAlmostEqual(q["size"], 18, delta=0.3)
        self.assertTrue(q["runs"][0]["look"]["bold"])
        # Everything else is as it was.
        self.assertIn("The moon rose", self.words())
        self.assertIn("Apples", self.words())

    def test_keeps_a_paragraph_one(self):
        p = self.piece("moon")
        self.assertGreater(len(p["lines"]), 2)
        self.assertNotIn("\n", "".join(r["text"] for r in p["runs"]).strip())
        self.assertEqual(" ".join("".join(r["text"] for r in p["runs"]).split()), LONG)
        self.write(p, "nobody saw it", "everybody saw it")
        self.assertIn("everybody saw it", self.words())
        q = self.piece("everybody saw")
        self.assertAlmostEqual(q["rect"][0], p["rect"][0], delta=1)
        self.assertLess(abs(q["rect"][2] - p["rect"][2]), 30)
        self.assertAlmostEqual(q["step"], p["step"], delta=0.06)
        self.assertEqual(q["runs"][0]["look"]["color"], p["runs"][0]["look"]["color"])
        self.assertEqual(len(do("words", id=self.id, n=0)["links"]), 1)

    def test_one_word_can_be_bold(self):
        p = self.piece("moon")
        look = p["runs"][0]["look"]
        do("write", id=self.id, n=0, piece=p, runs=[{"text": "The ", "look": look}, {"text": "moon", "look": {**look, "bold": True}}, {"text": " rose.", "look": look}])
        runs = self.piece("moon")["runs"]
        self.assertEqual([(r["text"].strip(), r["look"]["bold"]) for r in runs if r["text"].strip()], [("The", False), ("moon", True), ("rose.", False)])

    def test_tables_stay_apart_and_words_can_move_and_go(self):
        p = self.piece("Apples")
        self.assertEqual("".join(r["text"] for r in p["runs"]).strip(), "Apples")
        self.write(p, "", "", dx=50, dy=20)
        q = self.piece("Apples")
        self.assertAlmostEqual(q["at"][0], 122, delta=1)
        self.assertAlmostEqual(q["at"][1], 320, delta=1)
        do("write", id=self.id, n=0, piece=q, runs=[])
        self.assertNotIn("Apples", self.words())
        self.assertIn("12.50", self.words())

    def test_writes_urdu(self):
        look = {"size": 16, "color": "#000000"}
        do("text", id=self.id, n=1, rect=[72, 200, 400, 260], runs=[{"text": "چاند رات", "look": look}])
        self.assertTrue(any("\u0600" <= c <= "\u06ff" or "\ufb50" <= c <= "\ufeff" for c in self.words(1)))

    def test_back_and_forth(self):
        do("write", id=self.id, n=0, piece=self.piece("Invoice"), runs=[])
        self.assertNotIn("Invoice", self.words())
        s = do("undo", id=self.id)
        self.assertEqual((s["dirty"], s["undo"], s["redo"]), (False, False, True))
        self.assertIn("Invoice", self.words())
        self.assertTrue(do("redo", id=self.id)["dirty"])
        self.assertNotIn("Invoice", self.words())

    def test_pictures_move_grow_turn_change_and_go(self):
        self.assertEqual(do("images", id=self.id, n=0), [{"i": 0, "rect": [72, 400, 172, 450]}])
        do("image", id=self.id, n=0, i=0, rect=[200, 500, 400, 600])
        self.assertEqual(do("images", id=self.id, n=0)[0]["rect"], [200, 500, 400, 600])
        self.assertEqual((self.color(300, 550), self.color(100, 420)), ((255, 0, 0), (255, 255, 255)))
        do("image", id=self.id, n=0, i=0, turn=90)
        self.assertEqual(do("images", id=self.id, n=0)[0]["rect"], [250, 450, 350, 650])
        self.assertEqual(self.color(300, 460), (255, 0, 0))
        blue = mu.Pixmap(mu.csRGB, mu.IRect(0, 0, 20, 40))
        blue.set_rect(blue.irect, (0, 0, 255))
        import base64

        do("image", id=self.id, n=0, i=0, file="data:image/png;base64," + base64.b64encode(blue.tobytes("png")).decode())
        self.assertEqual(self.color(300, 550), (0, 0, 255))
        do("image", id=self.id, n=0, i=len(do("images", id=self.id, n=0)) - 1, gone=True)
        self.assertEqual(self.color(300, 550), (255, 255, 255))
        self.assertIn("Invoice", self.words())

    def test_reads_the_language_of_a_page(self):
        data = b"q 1 0 0 1 5 5 cm (a \\) Do ( b) ) Tj /Im1 Do BI /W 1 ID \x00 Do EIx EI Q [<41>] << /A 1 >> % Do\n/X Do"
        self.assertEqual([t[2] for t in desk.tokens(data) if t[2] == b"Do"], [b"Do", b"Do"])

    def test_marks(self):
        r = do("find", id=self.id, text="Invoice")["hits"][0][1]
        do("mark", id=self.id, n=0, kind="Highlight", rects=[r], text="look")
        do("mark", id=self.id, n=0, kind="Ink", points=[[[10, 10], [60, 60], [90, 20]]], color="#ff0000", width=4)
        do("mark", id=self.id, n=0, kind="Arrow", points=[[10, 700], [90, 700]])
        do("mark", id=self.id, n=0, kind="Square", rect=[400, 700, 500, 760], fill="#00ff00")
        do("mark", id=self.id, n=0, kind="Note", points=[[500, 50]], text="hi")
        all = do("marks", id=self.id, n=0)
        self.assertEqual([a["kind"] for a in all], ["Highlight", "Ink", "Line", "Square", "Text"])
        self.assertEqual((all[0]["text"], all[4]["text"]), ("look", "hi"))
        self.assertEqual(self.color(450, 730), (0, 255, 0))
        do("remark", id=self.id, n=0, ref=all[3]["ref"], rect=[300, 700, 350, 760])
        self.assertEqual((self.color(450, 730), self.color(325, 730)), ((255, 255, 255), (0, 255, 0)))
        do("remark", id=self.id, n=0, ref=all[1]["ref"], gone=True)
        self.assertEqual(len(do("marks", id=self.id, n=0)), 4)
        do("bake", id=self.id)
        self.assertEqual(do("marks", id=self.id, n=0), [])
        self.assertEqual(self.color(325, 730), (0, 255, 0))

    def test_black_is_gone_for_real(self):
        r = do("find", id=self.id, text="4711")["hits"][0][1]
        do("black", id=self.id, n=0, rects=[r])
        self.assertNotIn("4711", self.words())
        self.assertEqual(self.color((r[0] + r[2]) / 2, (r[1] + r[3]) / 2), (0, 0, 0))
        do("save", id=self.id)
        self.assertNotIn("4711", mu.open(self.file)[0].get_text())

    def test_forms(self):
        doc = mu.open()
        page = doc.new_page()
        for i, (kind, more) in enumerate([(mu.PDF_WIDGET_TYPE_TEXT, {}), (mu.PDF_WIDGET_TYPE_CHECKBOX, {}), (mu.PDF_WIDGET_TYPE_COMBOBOX, {"choice_values": ["Lahore", "Karachi"]})]):
            w = mu.Widget()
            w.field_type, w.field_name, w.rect = kind, f"f{i}", mu.Rect(72, 72 + i * 40, 272 if i != 1 else 92, 92 + i * 40)
            for k, v in more.items():
                setattr(w, k, v)
            page.add_widget(w)
        file = os.path.join(self.at, "form.pdf")
        doc.save(file)
        s = do("open", file=file)
        self.assertTrue(s["form"])
        f = do("fields", id=s["id"], n=0)
        self.assertEqual([x["kind"] for x in f], ["Text", "CheckBox", "ComboBox"])
        do("fill", id=s["id"], n=0, ref=f[0]["ref"], value="Moon")
        do("fill", id=s["id"], n=0, ref=do("fields", id=s["id"], n=0)[1]["ref"], value=True)
        do("fill", id=s["id"], n=0, ref=do("fields", id=s["id"], n=0)[2]["ref"], value="Karachi")
        f = do("fields", id=s["id"], n=0)
        self.assertEqual((f[0]["value"], f[1]["on"], f[2]["value"], f[2]["choices"]), ("Moon", True, "Karachi", ["Lahore", "Karachi"]))
        do("save", id=s["id"])
        self.assertEqual([w.field_value for w in mu.open(file)[0].widgets()][0], "Moon")
        do("close", id=s["id"])

    def test_pages(self):
        said = lambda: [self.words(n).split()[0] if self.words(n) else "" for n in range(len(desk.OPEN[self.id].doc))]
        do("order", id=self.id, order=[2, 0, 1])
        self.assertEqual(said(), ["Third", "Invoice", "Second"])
        do("twice", id=self.id, which=[0])
        self.assertEqual(said(), ["Third", "Third", "Invoice", "Second"])
        do("blank", id=self.id, at=4)
        do("order", id=self.id, order=[0, 2, 4])
        self.assertEqual(said(), ["Third", "Invoice", ""])
        do("insert", id=self.id, files=[self.file], at=1)
        self.assertEqual(said(), ["Third", "Invoice", "Second", "Third", "Invoice", ""])
        with self.assertRaises(hands.No):
            do("order", id=self.id, order=[])
        self.assertEqual(do("extract", id=self.id, which=[1, 2], to=os.path.join(self.at, "b.pdf")), os.path.join(self.at, "b.pdf"))
        self.assertEqual(len(mu.open(os.path.join(self.at, "b.pdf"))), 2)

    def test_turned_pages_can_be_written_on(self):
        s = do("turn", id=self.id, which=[0], by=90)
        self.assertEqual(s["pages"][0], [842, 595])
        r = do("find", id=self.id, text="Invoice")["hits"][0][1]
        self.assertGreater(r[0], 700)
        do("mark", id=self.id, n=0, kind="Square", rect=[100, 100, 200, 150], fill="#00ff00")
        self.assertEqual(self.color(150, 125), (0, 255, 0))
        do("text", id=self.id, n=0, rect=[100, 300, 400, 340], runs=[{"text": "upright", "look": {"size": 20, "color": "#000000"}}])
        r = do("find", id=self.id, text="upright")["hits"][0][1]
        self.assertGreater(r[2] - r[0], r[3] - r[1])
        self.assertAlmostEqual(r[0], 100, delta=4)
        # The old ones stand on their side now, and those are not offered.
        self.assertEqual([("".join(q["text"] for q in p["runs"])).strip() for p in do("pieces", id=self.id, n=0)], ["upright"])

    def test_words_on_a_page_that_lies_on_its_side(self):
        # Like a scanner makes them: written sideways, and shown upright.
        doc = mu.open()
        page = doc.new_page(width=842, height=595)
        page.insert_text((100, 500), "Sideways 12", fontsize=20, rotate=90)
        page.set_rotation(90)
        file = os.path.join(self.at, "side.pdf")
        doc.save(file)
        id = do("open", file=file)["id"]
        p = do("pieces", id=id, n=0)[0]
        r = do("find", id=id, text="Sideways")["hits"][0][1]
        self.assertAlmostEqual(p["rect"][0], r[0], delta=1.5)
        do("write", id=id, n=0, piece=p, runs=[{**p["runs"][0], "text": "Sideways 34"}])
        q = do("find", id=id, text="Sideways 34")["hits"][0][1]
        self.assertAlmostEqual(q[0], r[0], delta=1.5)
        self.assertAlmostEqual(q[1], r[1], delta=4)
        do("close", id=id)

    @unittest.skipUnless(shutil.which("magick"), "no magick")
    def test_signature_from_a_photo(self):
        pix = mu.Pixmap(mu.csRGB, mu.IRect(0, 0, 300, 200))
        pix.set_rect(pix.irect, (225, 220, 210))
        pix.set_rect(mu.IRect(50, 90, 250, 100), (30, 30, 60))
        file = os.path.join(self.at, "ink.png")
        pix.save(file)
        import base64

        got = mu.Pixmap(base64.b64decode(do("peek", id=self.id, file=file, signature=True).split(",")[1]))
        self.assertEqual(got.alpha, 1)
        self.assertLess(got.width, 230)
        do("stamp", id=self.id, n=1, rect=[100, 300, 300, 310], file=file)
        self.assertNotEqual(self.color(200, 305, 1), (255, 255, 255))

    def test_crop_and_back(self):
        s = do("crop", id=self.id, which=[0], rect=[50, 50, 350, 200])
        self.assertEqual(s["pages"][0], [300, 150])
        r = do("find", id=self.id, text="Invoice")["hits"][0][1]
        self.assertAlmostEqual(r[0], 22, delta=1)
        do("mark", id=self.id, n=0, kind="Square", rect=[200, 100, 250, 140], fill="#00ff00")
        self.assertEqual(self.color(225, 120), (0, 255, 0))
        self.assertEqual(do("crop", id=self.id, which=[0])["pages"][0], [595, 842])

    def test_water_and_numbers(self):
        do("water", id=self.id, which=[0, 1], text="DRAFT")
        do("numbers", id=self.id, which=[0, 1, 2], form="Page {n} of {all}", place="bottom right")
        self.assertIn("DRAFT", self.words(1).replace(" ", ""))
        self.assertIn("Page 3 of 3", self.words(2))

    def test_saves_whole_and_locks(self):
        do("write", id=self.id, n=0, piece=self.piece("Invoice"), runs=[])
        os.chmod(self.file, 0o600)
        s = do("save", id=self.id)
        self.assertFalse(s["dirty"])
        self.assertEqual((os.listdir(self.at), os.stat(self.file).st_mode & 0o777), (["a.pdf"], 0o600))
        do("lock", id=self.id, password="moon")
        do("save", id=self.id)
        do("close", id=self.id)
        self.assertEqual(do("open", file=self.file), {"locked": True, "wrong": False})
        self.assertEqual(do("open", file=self.file, password="sun"), {"locked": True, "wrong": True})
        s = do("open", file=self.file, password="moon")
        self.id = s["id"]
        self.assertEqual((s["lock"], s["dirty"], len(s["pages"])), (True, False, 3))
        self.assertEqual(do("open", file=self.file)["again"], True)
        with self.assertRaises(hands.No):
            do("save", id=self.id, to="/nowhere/at/all.pdf")

    def test_half_a_change_is_none(self):
        with self.assertRaises(Exception):
            do("image", id=self.id, n=0, i=7)
        self.assertEqual((do("words", id=self.id, n=0)["words"][0][4], desk.OPEN[self.id].back), ("Invoice", []))

    def test_broken_files_say_so(self):
        for data in (b"", b"hello", b"%PDF-1.7 and then nothing"):
            file = os.path.join(self.at, "x.pdf")
            with open(file, "wb") as f:
                f.write(data)
            with self.assertRaises(hands.No):
                do("open", file=file)

    @unittest.skipUnless(shutil.which("tesseract"), "no tesseract")
    def test_reads_scans(self):
        do("read", id=self.id, which=[1]) if False else None
        flat = mu.open()
        pix = desk.OPEN[self.id].doc[0].get_pixmap(dpi=200)
        flat.new_page().insert_image((0, 0, 595, 842), pixmap=pix)
        file = os.path.join(self.at, "scan.pdf")
        flat.save(file)
        s = do("open", file=file)
        self.assertIn("Invoice", do("look", id=s["id"], n=0, rect=[60, 50, 400, 100]))
        do("read", id=s["id"], which=[0])
        r = do("find", id=s["id"], text="Invoice")["hits"][0][1]
        self.assertAlmostEqual(r[0], 72, delta=5)
        self.assertAlmostEqual(r[1], 65, delta=9)
        do("close", id=s["id"])

    def test_speaks_line_by_line(self):
        old = sys.stdin, sys.stdout
        sys.stdin, sys.stdout = io.StringIO('{"do":"nothing"}\nrubbish\n{"do":"words","id":99,"n":0}\n'), io.StringIO()
        try:
            desk.serve(hands)
            said = sys.stdout.getvalue().splitlines()
        finally:
            sys.stdin, sys.stdout = old
        self.assertEqual(len(said), 3)
        self.assertTrue(all('"no"' in s for s in said))


if __name__ == "__main__":
    unittest.main()
