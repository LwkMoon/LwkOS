"""Tests of the helper that need nothing but Python."""
import importlib.machinery
import importlib.util
import json
import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
loader = importlib.machinery.SourceFileLoader("paper", os.path.join(HERE, "..", "hand", "lwk-paper"))
p = importlib.util.module_from_spec(importlib.util.spec_from_loader("paper", loader))
loader.exec_module(p)


class Words(unittest.TestCase):
    def setUp(self):
        self.box = tempfile.TemporaryDirectory()

    def tearDown(self):
        self.box.cleanup()

    def at(self, name, text=None):
        path = os.path.join(self.box.name, name)
        if text is not None:
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
        return path

    def turned(self, name, text, to, how):
        how(self.at(name, text), self.at(to))
        with open(self.at(to), encoding="utf-8", newline="") as f:
            return f.read().replace("\r\n", "\n")

    def test_markdown(self):
        out = p.mark("# Moon *and* star\n\nhello **you** `a*b*c` [x](https://a.b) <b>\n- one\n- two\n  - three\n\n1. a\n\n| a | b |\n|--|--|\n| 1 | 2 |\n\n> wow\n\n```\nx<y\n```\n- [x] done\n")
        for part in ("<h1>Moon <i>and</i> star</h1>", "<b>you</b> <code>a*b*c</code> <a href=\"https://a.b\">x</a> &lt;b&gt;", "<li>two\n<ul>\n<li>three\n</li></ul>",
                     "<tr><td>1</td><td>2</td></tr>", "<blockquote><p>wow</p></blockquote>", "<pre>x&lt;y</pre>", "<li>☑ done"):
            self.assertIn(part, out)
        self.assertEqual(out.count("<ul>"), out.count("</ul>"))
        self.assertEqual(out.count("<li>"), out.count("</li>"))
        self.assertNotIn("javascript", p.mark("[x](javascript:alert(1))").split("href")[-1] if "href" in p.mark("[x](javascript:alert(1))") else "")

    def test_lists_come_back_as_they_were(self):
        it = {"name": "Moon", "n": [1, 2], "in": {"a b": True, "deep": {"x": 1.5}}, "list": [{"a": 1, "b": "x\"y"}, {"a": 2}]}
        ways = ["toml"]
        try:
            import yaml  # noqa: F401

            ways.append("yaml")
        except ImportError:
            pass
        for end in ways:
            self.turned("a.json", json.dumps(it), f"a.{end}", p.data)
            p.data(self.at(f"a.{end}"), self.at("b.json"))
            with open(self.at("b.json"), encoding="utf-8") as f:
                self.assertEqual(json.load(f), it, end)
        out = self.turned("a.json", json.dumps({"all": {"@id": 3, "one": ["a", "b"]}}), "a.xml", p.data)
        self.assertIn('<all id="3">', out)
        p.data(self.at("a.xml"), self.at("b.json"))
        with open(self.at("b.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f), {"all": {"@id": "3", "one": ["a", "b"]}})

    def test_csv(self):
        self.assertEqual(self.turned("l.json", '{"all":[{"a":1,"b":"x,y"},{"a":2,"c":[1]}]}', "l.csv", p.data), 'a,b,c\n1,"x,y",\n2,,[1]\n')
        with self.assertRaises(p.No):
            p.data(self.at("n.json", "[1]"), self.at("n.csv"))
        with self.assertRaises(p.No):
            p.data(self.at("bad.json", "{"), self.at("n.yaml"))
        with self.assertRaises(p.No):
            p.data(self.at("bomb.xml", '<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>'), self.at("n.json"))

    def test_subtitles(self):
        srt = "1\n00:00:01,000 --> 00:00:02,000\n<i>Hi</i>\n\n2\n00:00:02,000 --> 00:00:03,000\nyou &amp; me\n"
        self.assertEqual(self.turned("s.srt", srt, "s.txt", p.words), "Hi\nyou & me\n")
        ass = "[Events]\nFormat: a\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\b1}Hi, you\\Nthere\n"
        self.assertEqual(self.turned("s.ass", ass, "t.txt", p.words), "Hi, you there\n")

    def test_pages(self):
        self.assertEqual(p.pages(range(9), "1-3,7"), [0, 1, 2, 6])
        self.assertEqual(p.pages(range(4), "3-"), [2, 3])
        self.assertEqual(p.pages(range(3), "3-1"), [2, 1, 0])
        self.assertEqual(p.pages(range(2), ""), [0, 1])
        for bad in ("9", "x"):
            with self.assertRaises(p.No):
                p.pages(range(3), bad)


if __name__ == "__main__":
    unittest.main()
