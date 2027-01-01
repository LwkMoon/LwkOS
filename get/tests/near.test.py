import json
import os
import sys
import tempfile
import threading
import unittest
from pathlib import Path

ROOM = tempfile.TemporaryDirectory()
os.environ.update(XDG_DATA_HOME=ROOM.name, XDG_RUNTIME_DIR=ROOM.name, LWKGET_NEAR_PORT="53391", LWKGET_NEAR_NAME="Moon")
sys.path.insert(0, str(Path(__file__).parent.parent / "hand"))
import lwk_near as near  # noqa: E402


class Near(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.to = Path(ROOM.name) / "Downloads"
        cls.asked, cls.yes, cls.over = [], True, threading.Event()

        def ask(who, files):
            cls.asked.append((who, files))
            return cls.yes

        cls.desk = near.Desk(cls.to, ask, lambda who, files: cls.over.set())

    @classmethod
    def tearDownClass(cls):
        cls.desk.house.shutdown()
        cls.desk.house.server_close()
        ROOM.cleanup()

    def send(self, *files, mark=None):
        said = []
        near.sends("127.0.0.1", 53391, "https", mark or self.desk.mark, files, lambda **w: said.append(w))
        return said

    def test_names_stay_in_their_folder(self):
        for bad, good in {"../../etc/passwd": "passwd", "C:\\x\\a.txt": "a.txt", "..": "File", "": "File", "a\x00b\n.txt": "ab.txt", "x" * 400 + ".jpg": "x" * 150 + ".jpg", ".bashrc": "bashrc"}.items():
            self.assertEqual(near.clean(bad), good)

    def test_files_arrive_whole_and_replace_nothing(self):
        type(self).yes = True
        a, b = Path(ROOM.name) / "a song.mp3", Path(ROOM.name) / "empty.txt"
        a.write_bytes(os.urandom(3_000_000))
        b.write_bytes(b"")
        for turn in (1, 2):
            self.over.clear()
            said = self.send(a, b)
            self.assertEqual((said[0]["state"], said[-1]), ("asks", {"state": "done", "percent": 100}))
            self.assertTrue(self.over.wait(5))
        self.assertEqual(sorted(p.name for p in self.to.iterdir()), ["a song 2.mp3", "a song.mp3", "empty 2.txt", "empty.txt"])
        self.assertEqual((self.to / "a song 2.mp3").read_bytes(), a.read_bytes())
        self.assertEqual(self.asked[-1], ("Moon", [("a song.mp3", 3_000_000), ("empty.txt", 0)]))

    def test_a_no_is_a_no(self):
        type(self).yes = False
        f = Path(ROOM.name) / "no.txt"
        f.write_text("x")
        with self.assertRaisesRegex(near.No, "said no"):
            self.send(f)
        self.assertFalse((self.to / "no.txt").exists())
        type(self).yes = True

    def test_only_who_was_allowed_can_write(self):
        door = near.knock("127.0.0.1", 53391, "https", self.desk.mark, 5)
        door.request("POST", near.API + "upload?sessionId=x&fileId=0&token=y", b"evil")
        self.assertEqual(door.getresponse().status, 403)
        door.close()
        with self.assertRaisesRegex(near.No, "not the device"):
            near.knock("127.0.0.1", 53391, "https", "AB" * 32, 5)
        for path, body, code in ((near.API + "prepare-upload", b"{}", 400), (near.API + "prepare-upload", b"[", 400), ("/etc/passwd", b"", 404)):
            door = near.knock("127.0.0.1", 53391, "https", None, 5)
            door.request("POST", path, body)
            self.assertEqual(door.getresponse().status, code, path)
            door.close()

    def test_more_than_was_said_is_refused(self):
        door = near.knock("127.0.0.1", 53391, "https", None, 5)
        door.request("POST", near.API + "prepare-upload", json.dumps({"info": {"alias": "P"}, "files": {"q": {"fileName": "big.bin", "size": 5}}}))
        said = json.loads(door.getresponse().read())
        door.request("POST", near.API + f"upload?sessionId={said['sessionId']}&fileId=q&token={said['files']['q']}", b"x" * 50)
        self.assertEqual(door.getresponse().status, 400)
        door.close()
        door = near.knock("127.0.0.1", 53391, "https", None, 5)
        door.request("POST", near.API + f"cancel?sessionId={said['sessionId']}", b"")
        self.assertEqual(door.getresponse().status, 200)
        door.close()

    def test_who_is_there(self):
        self.assertTrue(self.desk.note("10.0.0.5", {"alias": "Phone", "fingerprint": "F", "port": 53317, "protocol": "http", "deviceType": "mobile"}))
        self.assertFalse(self.desk.note("10.0.0.6", {"alias": "Me", "fingerprint": self.desk.mark}))
        self.assertFalse(self.desk.note("10.0.0.6", ["odd"]))
        self.assertEqual(self.desk.seen["F"]["safe"], "http")


if __name__ == "__main__":
    unittest.main()
