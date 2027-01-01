set -u
( sh scripts/packages.sh --deps get > /tmp/get.log 2>&1; echo "get: $?" )
grep -nE "^(error|warning: unused)|panicked|FAILED|not ok" -A14 /tmp/get.log | head -120; grep -E "^test result|^ℹ (pass|fail)|^Ran|^OK" /tmp/get.log
apt-get install -y -qq ./out/lwkget_*.deb curl procps iproute2 >/dev/null 2>&1
# A second machine, with a wire in between. The notch is played by a small script that says yes.
ip netns add two; ip link add name wa type veth peer name wb; ip link set wb netns two
ip addr add 10.9.0.1/24 dev wa; ip link set dev wa up; ip route add 224.0.0.0/4 dev wa
ip netns exec two sh -c "ip addr add 10.9.0.2/24 dev wb; ip link set dev wb up; ip link set dev lo up; ip route add 224.0.0.0/4 dev wb"
mkdir -p /tmp/bin /tmp/r1 /tmp/r2 /tmp/h1 /tmp/h2; printf '#!/bin/sh\necho "$@" >> /tmp/asked\necho yes\n' > /tmp/bin/notify-send; chmod +x /tmp/bin/notify-send
export PATH=/tmp/bin:$PATH LANG=C.UTF-8
one() { HOME=/tmp/h1 XDG_RUNTIME_DIR=/tmp/r1 LWKGET_NEAR_NAME=Laptop "$@"; }
two() { ip netns exec two env HOME=/tmp/h2 XDG_RUNTIME_DIR=/tmp/r2 LWKGET_NEAR_NAME=Phone "$@"; }
tell() { python3 - "$1" <<'PY'
import socket, json, glob, stat, os, sys
p = [x for x in glob.glob('/tmp/r2/*') if stat.S_ISSOCK(os.stat(x).st_mode)]
s = socket.socket(socket.AF_UNIX); s.connect(p[0])
s.sendall(json.dumps({"name": "set", "args": {"key": "near", "value": sys.argv[1] == "on"}}).encode() + b"\n"); print(p, s.recv(999))
PY
}
echo "== the worker takes files when the switch is on"
two lwkget list; sleep 1; tell on; sleep 3; ls /tmp/r2; ps -eo args | grep "[l]wk-near"
echo "== who is there"; one timeout 20 /usr/libexec/lwk-near look | tee /tmp/there; echo "from the other side, where the door is open"; two timeout 20 /usr/libexec/lwk-near look
echo "== send"; head -c 300000000 /dev/urandom > "/tmp/h1/a large film.mkv"; echo hi > /tmp/h1/b.txt
mark=$(sed 's/.*"mark": "\([0-9A-F]*\)".*/\1/' /tmp/there | head -1)
a=$(date +%s%N); one /usr/libexec/lwk-near send 10.9.0.2 53317 https $mark "/tmp/h1/a large film.mkv" /tmp/h1/b.txt | tail -2; echo "took $(( ($(date +%s%N) - a) / 1000000 )) ms"
sleep 1; ls -la /tmp/h2/Downloads; cmp "/tmp/h1/a large film.mkv" "/tmp/h2/Downloads/a large film.mkv" && echo same; cat /tmp/asked
echo "== off again"; tell off; sleep 1; ps -eo args | grep "[l]wk-near" || echo closed; one /usr/libexec/lwk-near send 10.9.0.2 53317 https $mark /tmp/h1/b.txt

echo "== inside of torrents"; mkdir -p /tmp/r3 /tmp/h3; three() { HOME=/tmp/h3 XDG_RUNTIME_DIR=/tmp/r3 timeout 60 "$@"; }
I=$(curl -s https://cdimage.debian.org/debian-cd/current/amd64/bt-cd/ | grep -oE 'debian-[0-9.]*-amd64-netinst.iso.torrent' | head -1)
three lwkget look https://cdimage.debian.org/debian-cd/current/amd64/bt-cd/$I | head -20
three lwkget look https://webtorrent.io/torrents/sintel.torrent | head -70; three lwkget look https://webtorrent.io/torrents/nothing-here.torrent
