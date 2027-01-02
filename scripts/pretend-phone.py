#!/usr/bin/env python3
"""A phone that is not there, for the tests: it speaks the language of KDE Connect.

pretend-phone.py <folder>

The folder has cert.pem and key.pem. What is added to `say` there, one packet on
a line, goes to the PC. What the PC says is in `heard`. If there is a file `yes`,
the phone agrees to be linked. Files go out with {"type": "file", "path": ...}.
With a file `refuse` it opens the door to a file and goes away again, like some
real phones do: before it is safe if that says "plain", or right after.
"""
import json, os, pathlib, socket, ssl, sys, threading, time

home = pathlib.Path(sys.argv[1])
ME = "1b2c3d4e5f60718293a4b5c6d7e8f901"
PORT = 1750
# KDE Connect does not listen to 127.0.0.1, so it calls from the address in the network.
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
    s.connect(("10.255.255.255", 1))
    HERE = s.getsockname()[0]

def packet(kind, body, **more):
    return (json.dumps({"id": int(time.time() * 1000), "type": kind, "body": body, **more}) + "\n").encode()

def identity():
    return packet("kdeconnect.identity", {
        "deviceId": ME, "deviceName": "Moon Phone", "deviceType": "phone", "protocolVersion": 8, "tcpPort": PORT,
        "incomingCapabilities": ["kdeconnect.findmyphone.request", "kdeconnect.notification.reply", "kdeconnect.notification.request", "kdeconnect.notification.action",
                                 "kdeconnect.clipboard", "kdeconnect.clipboard.connect", "kdeconnect.share.request", "kdeconnect.ping"],
        "outgoingCapabilities": ["kdeconnect.battery", "kdeconnect.notification", "kdeconnect.clipboard", "kdeconnect.clipboard.connect", "kdeconnect.share.request",
                                 "kdeconnect.telephony", "kdeconnect.ping", "kdeconnect.mousepad.request"],
    })

def note(text):
    with open(home / "heard", "a") as f:
        f.write(text + "\n")

def secure(server):
    how = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER if server else ssl.PROTOCOL_TLS_CLIENT)
    if not server:
        how.check_hostname = False
        how.verify_mode = ssl.CERT_NONE
    how.load_cert_chain(home / "cert.pem", home / "key.pem")
    return how

def take(port, size, name):
    """The PC offers a file there."""
    got = b""
    if (home / "refuse").exists():
        how = (home / "refuse").read_text().strip()
        with socket.create_connection((HERE, port), 10) as plain:
            if how != "plain":
                secure(False).wrap_socket(plain).close()
        return note(f"refused {name} {how}")
    with secure(False).wrap_socket(socket.create_connection((HERE, port), 10)) as s:
        while len(got) < size and (part := s.recv(65536)):
            got += part
    (home / "got").mkdir(exist_ok=True)
    (home / "got" / os.path.basename(name)).write_bytes(got)
    note(f"file {name} {len(got)}")

def offer(send, path):
    data = pathlib.Path(path).read_bytes()
    door = socket.create_server(("", 1755))
    send(packet("kdeconnect.share.request", {"filename": os.path.basename(path)}, payloadSize=len(data), payloadTransferInfo={"port": 1755}))
    plain, _ = door.accept()
    with secure(True).wrap_socket(plain, server_side=True) as s:
        s.sendall(data)
        # A phone says goodbye and hangs up. The PC only closes its side after that.
        s.settimeout(1)
        try:
            s.unwrap()
        except OSError:
            pass
    door.close()

def talk(plain):
    plain.settimeout(None)
    first = b""
    while not first.endswith(b"\n"):
        first += plain.recv(1)
    note("plain " + first.decode().strip())
    line = secure(False).wrap_socket(plain)
    lock = threading.Lock()
    def send(data):
        with lock:
            line.sendall(data)
    def heard_lines():
        # With a time limit, because some versions of Python let nobody send while somebody waits to hear.
        rest = b""
        while True:
            try:
                part = line.recv(65536)
            except TimeoutError:
                continue
            if not part:
                return
            *whole, rest = (rest + part).split(b"\n")
            yield from (w.decode() for w in whole)
    # Since version 8 both say who they are once more, where nobody can listen.
    send(identity())
    line.settimeout(0.2)
    note("linked up")
    def speak():
        done = 0
        while True:
            lines = (home / "say").read_text().splitlines() if (home / "say").exists() else []
            for text in lines[done:]:
                try:
                    what = json.loads(text)
                    offer(send, what["path"]) if what["type"] == "file" else send(packet(what["type"], what["body"]))
                except Exception as e:
                    note(f"could not say {text}: {e}")
            done = len(lines)
            time.sleep(0.2)
    threading.Thread(target=speak, daemon=True).start()
    for text in heard_lines():
        note(text.strip())
        heard = json.loads(text)
        body = heard.get("body", {})
        if heard["type"] == "kdeconnect.pair" and body.get("pair"):
            while not (home / "yes").exists():
                time.sleep(0.2)
            send(packet("kdeconnect.pair", {"pair": True}))
        elif heard["type"] == "kdeconnect.share.request" and "payloadTransferInfo" in heard:
            threading.Thread(target=take, args=(heard["payloadTransferInfo"]["port"], heard["payloadSize"], body.get("filename", "file")), daemon=True).start()
    note("the PC hung up")

door = socket.create_server(("", PORT))
door.settimeout(3)
shout = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
shout.bind((HERE, 0))
while True:
    shout.sendto(identity(), (HERE, 1716))
    try:
        plain, _ = door.accept()
    except TimeoutError:
        continue
    try:
        talk(plain)
    except Exception as e:
        note(f"trouble: {e!r}")
    time.sleep(1)
