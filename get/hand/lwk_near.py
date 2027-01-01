#!/usr/bin/python3 -I
"""Files to and from other devices in the same Wi-Fi, without any server in between.

It speaks the open LocalSend protocol, so every phone and PC with that app can take part.

lwk-near look                         one line of JSON for every device that answers
lwk-near send ADDRESS PORT KIND MARK FILE...   KIND is http or https, MARK its fingerprint or -
lwk-near wait FOLDER                  takes files, and asks for every one
"""
import hashlib
import http.client
import http.server
import json
import mimetypes
import os
import re
import secrets
import shutil
import socket
import ssl
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path
from urllib.parse import parse_qs, urlparse

GROUP = "224.0.0.167"
PORT = int(os.environ.get("LWKGET_NEAR_PORT", "53317"))
API = "/api/localsend/v2/"
HOME = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share") / "lwkget/near"
NOW = Path(os.environ.get("XDG_RUNTIME_DIR") or HOME)
SEEN = NOW / f"lwkget-near-{PORT}.json"
LUMP = 1 << 18


class No(Exception):
    """Something that is said to the person, in words that help."""


def say(**what):
    print(json.dumps(what), flush=True)


def name():
    return os.environ.get("LWKGET_NEAR_NAME") or socket.gethostname() or "LwkOS"


def papers():
    """The certificate of this PC, made here once. Its fingerprint is who we are."""
    HOME.mkdir(parents=True, exist_ok=True)
    key, cert = HOME / "key.pem", HOME / "cert.pem"
    if not (key.is_file() and cert.is_file()):
        was = os.umask(0o077)
        try:
            subprocess.run(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "3650",
                            "-subj", "/CN=LwkGet", "-keyout", str(key), "-out", str(cert)], check=True, capture_output=True)
        finally:
            os.umask(was)
    mark = hashlib.sha256(ssl.PEM_cert_to_DER_cert(cert.read_text())).hexdigest().upper()
    return key, cert, mark


def clean(text):
    """A name for a file that stays in its folder, whatever somebody calls it."""
    text = re.sub(r"[\x00-\x1f\x7f<>:\"|?*]", "", str(text).replace("\\", "/")).rstrip("/").split("/")[-1].strip(" .")
    stem, dot, end = text.rpartition(".")
    return (f"{stem[:150]}{dot}{end[:20]}" if dot and stem else text[:170]) or "File"


def free(folder, called):
    """The same place, or with a number when there is one already."""
    to, n = folder / called, 2
    while to.exists() or to.with_name(to.name + ".part").exists():
        to = folder / f"{Path(called).stem} {n}{Path(called).suffix}"
        n += 1
    return to


def large(n):
    for unit in ("bytes", "KB", "MB", "GB"):
        if n < 1000 or unit == "GB":
            return f"{n:.0f} {unit}" if unit == "bytes" or n >= 100 else f"{n:.1f} {unit}"
        n /= 1000


def card(title, text, seconds, **does):
    """A card in the notch. Gives the name of the button that was pressed."""
    words = ["notify-send", "-a", "LwkGet", "-i", "folder-download", "-t", str(seconds * 1000), title, text]
    for key, word in does.items():
        words += ["-A", f"{key}={word}"]
    try:
        return subprocess.run(words, capture_output=True, text=True, timeout=seconds + 5).stdout.strip()
    except (OSError, subprocess.TimeoutExpired):
        return ""


def ask(who, files):
    """Whether these may come. No answer is a no."""
    many = len(files)
    what = files[0][0] if many == 1 else f"{many} files"
    return card(f"{who} wants to send you {what}", large(sum(f[1] for f in files)), 45, yes="Take it", no="No") == "yes"


def done(who, files):
    if files and card(f"{files[0].name if len(files) == 1 else f'{len(files)} files'} from {who}", "It is in your downloads.", 8, show="Show") == "show":
        subprocess.Popen(["xdg-open", str(files[0].parent)], start_new_session=True)


class Desk:
    """Hears who is there, and takes what they send."""

    def __init__(self, folder=None, ask=ask, done=done):
        self.folder, self.ask, self.done = folder, ask, done
        self.seen, self.lock = {}, threading.Lock()
        self.session = None
        key, cert, self.mark = papers()
        desk = self

        class Door(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"
            timeout = 60

            def log_message(self, *_):
                pass

            def do_GET(self):
                desk.door(self, "GET")

            def do_POST(self):
                desk.door(self, "POST")

        class House(http.server.ThreadingHTTPServer):
            daemon_threads = True

            def finish_request(self, request, address):
                # Shaking hands here keeps a silent guest from stopping everybody else.
                request.settimeout(20)
                try:
                    safe = self.keys.wrap_socket(request, server_side=True)
                except (ssl.SSLError, OSError):
                    return
                try:
                    super().finish_request(safe, address)
                finally:
                    try:
                        safe.close()
                    except OSError:
                        pass

            def handle_error(self, *_):
                pass

        keys = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        keys.load_cert_chain(cert, key)
        self.house = House(("0.0.0.0", PORT), Door)
        self.house.keys = keys
        threading.Thread(target=self.house.serve_forever, daemon=True).start()
        try:
            self.ear = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            self.ear.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            self.ear.bind(("", 53317))
            self.ear.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP, struct.pack("4s4s", socket.inet_aton(GROUP), b"\0\0\0\0"))
            threading.Thread(target=self.hear, daemon=True).start()
        except OSError:
            # No net right now. Others can still find us by address.
            self.ear = None

    def me(self, **more):
        return {"alias": name(), "version": "2.0", "deviceModel": "LwkOS", "deviceType": "desktop", "fingerprint": self.mark,
                "port": PORT, "protocol": "https", "download": False, **more}

    def call(self, announce=True):
        """Says to everybody that we are here."""
        try:
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as mouth:
                mouth.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 1)
                mouth.sendto(json.dumps(self.me(announce=announce, announcement=announce)).encode(), (GROUP, 53317))
        except OSError:
            pass

    def hear(self):
        while True:
            try:
                text, (address, _) = self.ear.recvfrom(8192)
                who = json.loads(text)
                if self.note(address, who) and (who.get("announce") or who.get("announcement")):
                    threading.Thread(target=self.greet, args=(address, who), daemon=True).start()
            except (ValueError, AttributeError):
                continue
            except OSError:
                return

    def greet(self, address, who):
        """Somebody asked who is there."""
        try:
            door = knock(address, int(who.get("port") or 53317), who.get("protocol", "https"), None, 4)
            door.request("POST", API + "register", json.dumps(self.me()), {"Content-Type": "application/json"})
            door.getresponse().read()
            door.close()
        except (OSError, No, ValueError, http.client.HTTPException):
            self.call(False)

    def note(self, address, who):
        if not isinstance(who, dict) or not who.get("fingerprint") or who["fingerprint"] == self.mark:
            return False
        kind = "http" if who.get("protocol") == "http" else "https"
        try:
            port = int(who.get("port") or 53317)
        except (TypeError, ValueError):
            return False
        with self.lock:
            self.seen[str(who["fingerprint"])] = {
                "name": str(who.get("alias") or address)[:60], "what": str(who.get("deviceModel") or "")[:40], "kind": str(who.get("deviceType") or "")[:12],
                "address": address, "port": port, "safe": kind, "mark": str(who["fingerprint"])[:128], "at": time.time()}
            try:
                part = SEEN.with_suffix(".part")
                part.write_text(json.dumps({"pid": os.getpid(), "seen": list(self.seen.values())}))
                part.replace(SEEN)
            except OSError:
                pass
        return True

    # ---- What others ask -----------------------------------------------------------------
    def door(self, guest, how):
        url = urlparse(guest.path)
        what = url.path.rstrip("/").split("/")[-1]
        q = {k: v[0] for k, v in parse_qs(url.query).items()}

        def reply(code, body=None):
            text = b"" if body is None else json.dumps(body).encode()
            guest.send_response(code)
            guest.send_header("Content-Type", "application/json")
            guest.send_header("Content-Length", str(len(text)))
            if code >= 400:
                guest.send_header("Connection", "close")
                guest.close_connection = True
            guest.end_headers()
            guest.wfile.write(text)

        if not url.path.startswith("/api/localsend/"):
            return reply(404)
        if how == "GET":
            return reply(200, self.me()) if what == "info" else reply(404)
        try:
            size = int(guest.headers.get("Content-Length") or 0)
        except ValueError:
            return reply(400)
        address = guest.client_address[0]
        if what == "upload":
            return self.take(guest, address, q, size, reply)
        if not 0 <= size <= 4 << 20:
            return reply(413)
        try:
            body = json.loads(guest.rfile.read(size) or b"{}")
        except ValueError:
            return reply(400)
        if what == "register":
            self.note(address, body)
            return reply(200, self.me())
        if what == "cancel":
            with self.lock:
                if self.session and self.session["id"] == q.get("sessionId") and self.session["from"] == address:
                    self.session["over"] = True
                    self.session = None
            return reply(200)
        if what == "prepare-upload":
            return self.prepare(address, body, reply)
        return reply(404)

    def prepare(self, address, body, reply):
        if self.folder is None:
            return reply(403, {"message": "This PC takes nothing right now"})
        try:
            who = str(body["info"].get("alias") or address)[:60]
            files = {str(k): (clean(f["fileName"]), max(0, int(f["size"])), f.get("sha256")) for k, f in body["files"].items()}
        except (KeyError, TypeError, ValueError, AttributeError):
            return reply(400)
        if not files:
            return reply(204)
        session = {"id": secrets.token_urlsafe(18), "from": address, "who": who, "files": {}, "came": [], "over": False, "at": time.time()}
        with self.lock:
            # One after the other. Somebody who went away without a word does not block it for ever.
            if self.session and time.time() - self.session["at"] < 120:
                return reply(409, {"message": "Somebody else is sending"})
            self.session = session
        self.folder.mkdir(parents=True, exist_ok=True)
        fine = sum(f[1] for f in files.values()) < shutil.disk_usage(self.folder).free - (200 << 20)
        if not fine or not self.ask(who, [f[:2] for f in files.values()]):
            with self.lock:
                if self.session is session:
                    self.session = None
            return reply(403, {"message": "No" if fine else "There is no room for it"})
        session["at"] = time.time()
        session["files"] = {k: {"name": n, "size": s, "sum": h, "token": secrets.token_urlsafe(18), "here": False} for k, (n, s, h) in files.items()}
        reply(200, {"sessionId": session["id"], "files": {k: f["token"] for k, f in session["files"].items()}})

    def take(self, guest, address, q, size, reply):
        s = self.session
        f = s["files"].get(q.get("fileId")) if s and s["id"] == q.get("sessionId") and s["from"] == address else None
        chunked = "chunked" in (guest.headers.get("Transfer-Encoding") or "").lower()

        def refuse(code):
            # Who still talks when the door closes never hears why, so a little is listened to.
            if not chunked:
                for _ in lumps(guest.rfile, min(size, 1 << 20), False):
                    pass
            return reply(code)

        if not f or f["here"] or not secrets.compare_digest(f["token"].encode(), q.get("token", "").encode()):
            return refuse(403)
        if not chunked and size != f["size"]:
            return refuse(400)
        f["here"] = True
        with self.lock:
            to = free(self.folder, f["name"])
            part = to.with_name(to.name + ".part")
            part.touch()
        have, check = 0, hashlib.sha256()
        try:
            with open(part, "wb") as out:
                for lump in lumps(guest.rfile, size, chunked):
                    have += len(lump)
                    if have > f["size"] or s["over"]:
                        raise No("It is more than was said")
                    out.write(lump)
                    check.update(lump)
                    s["at"] = time.time()
            if have != f["size"] or (f["sum"] and check.hexdigest() != str(f["sum"]).lower()):
                raise No("It did not come whole")
            part.replace(to)
        except (OSError, No, ValueError):
            part.unlink(missing_ok=True)
            return reply(500)
        reply(200)
        with self.lock:
            s["came"].append(to)
            over = len(s["came"]) == len(s["files"])
            if over and self.session is s:
                self.session = None
        if over:
            threading.Thread(target=self.done, args=(s["who"], s["came"]), daemon=True).start()


def lumps(file, size, chunked):
    """What comes over the line, in pieces."""
    if not chunked:
        while size > 0:
            lump = file.read(min(size, LUMP))
            if not lump:
                return
            size -= len(lump)
            yield lump
        return
    while True:
        left = int(file.readline(64).split(b";")[0].strip() or b"0", 16)
        if left == 0:
            file.readline(64)
            return
        while left > 0:
            lump = file.read(min(left, LUMP))
            if not lump:
                raise No("It broke off")
            left -= len(lump)
            yield lump
        file.readline(8)


# ---- What we ask --------------------------------------------------------------------------
def knock(address, port, kind, mark, patience):
    """A line to somebody. With a mark it has to be exactly the device that said hello."""
    if kind == "http":
        door = http.client.HTTPConnection(address, port, timeout=patience)
        door.connect()
        return door
    keys = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    # Nobody signs the certificate of a phone. Its fingerprint is what counts.
    keys.check_hostname, keys.verify_mode = False, ssl.CERT_NONE
    door = http.client.HTTPSConnection(address, port, timeout=patience, context=keys)
    door.connect()
    if mark and hashlib.sha256(door.sock.getpeercert(True)).hexdigest().upper() != mark.upper():
        door.close()
        raise No("That is not the device that said hello. Look again.")
    return door


def waits():
    """The one that takes files, if it runs."""
    try:
        now = json.loads(SEEN.read_text())
        os.kill(now["pid"], 0)
        return now if now["pid"] != os.getpid() else None
    except (OSError, ValueError, KeyError, TypeError):
        return None


def look(seconds=2.4):
    if waits():
        # It hears the answers, and holds the door they come through.
        begun = time.time()
        os.kill(waits()["pid"], 10)
        time.sleep(seconds)
        return [d for d in (waits() or {"seen": []})["seen"] if d["at"] >= begun - 1]
    try:
        desk = Desk()
    except OSError as e:
        raise No("Something else uses the door for this. Perhaps LocalSend is open.") from e
    for part in (0.8, 0.8, seconds - 1.6):
        desk.call()
        time.sleep(part)
    SEEN.unlink(missing_ok=True)
    return list(desk.seen.values())


def sends(address, port, kind, mark, files, tell=say):
    files = [Path(f) for f in files]
    for f in files:
        if not f.is_file():
            raise No(f"{f.name} is a folder. Make an archive of it first." if f.is_dir() else f"{f.name} is not there any more.")
    list_ = {str(n): {"id": str(n), "fileName": f.name, "size": f.stat().st_size, "fileType": mimetypes.guess_type(f.name)[0] or "application/octet-stream"}
             for n, f in enumerate(files)}
    *_, mine = papers()
    me = {"alias": name(), "version": "2.0", "deviceModel": "LwkOS", "deviceType": "desktop", "fingerprint": mine, "port": PORT, "protocol": "https", "download": False}
    try:
        door = knock(address, port, kind, mark, 8)
        tell(state="asks")
        # They have to say yes first, and may look for their phone.
        door.sock.settimeout(120)
        door.request("POST", API + "prepare-upload", json.dumps({"info": me, "files": list_}), {"Content-Type": "application/json"})
        r = door.getresponse()
        text = r.read()
        door.close()
    except (OSError, http.client.HTTPException) as e:
        raise No("It does not answer. Is LocalSend open over there, and in the same Wi-Fi?") from e
    if r.status == 204:
        return
    if r.status != 200:
        raise No({401: "It wants a PIN. Turn that off over there.", 403: "They said no.", 409: "It is busy with another file. Try again in a moment."}.get(r.status, "It did not work over there."))
    said = json.loads(text)
    whole = sum(f["size"] for f in list_.values()) or 1
    sent, last = 0, 0.0
    for n, token in said["files"].items():
        if n not in list_:
            continue
        try:
            door = knock(address, port, kind, mark, 60)
            door.putrequest("POST", f"{API}upload?sessionId={said['sessionId']}&fileId={n}&token={token}")
            door.putheader("Content-Type", list_[n]["fileType"])
            door.putheader("Content-Length", str(list_[n]["size"]))
            door.endheaders()
            with open(files[int(n)], "rb") as f:
                left = list_[n]["size"]
                while left > 0 and (lump := f.read(min(LUMP, left))):
                    door.sock.sendall(lump)
                    left -= len(lump)
                    sent += len(lump)
                    if time.time() - last > 0.2:
                        last = time.time()
                        tell(state="sends", percent=round(sent / whole * 100, 1))
            good = door.getresponse().status == 200
            door.close()
        except (OSError, http.client.HTTPException) as e:
            raise No("It broke off. Stay close, and keep the screen over there on.") from e
        if not good:
            raise No("It did not work over there.")
    tell(state="done", percent=100)


def main(words):
    what = words[0] if words else ""
    if what == "look":
        for one in look():
            say(**one)
    elif what == "send" and len(words) >= 6:
        address, port, kind, mark = words[1:5]
        sends(address, int(port), kind, None if mark == "-" else mark, words[5:])
    elif what == "wait" and len(words) == 2:
        import signal
        SEEN.unlink(missing_ok=True)
        desk = Desk(Path(words[1]))
        SEEN.write_text(json.dumps({"pid": os.getpid(), "seen": []}))
        again = threading.Event()
        signal.signal(signal.SIGUSR1, lambda *_: again.set())
        signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
        try:
            while True:
                desk.call()
                # Now and then, for who came home later.
                for _ in range(60):
                    if again.wait(5):
                        break
                again.clear()
        finally:
            SEEN.unlink(missing_ok=True)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except No as e:
        say(state="failed", why=str(e))
        sys.exit(1)
