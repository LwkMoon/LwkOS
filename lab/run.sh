# Who is faster, on three lines. Medians, each one in turn, always into a fresh file.
set -u
sh scripts/packages.sh --deps get > /tmp/get.log 2>&1; echo "get: $?"; grep -E "^(error|warning)(\[|:)|panicked|FAILED" -A9 /tmp/get.log | head -50; grep -E "^test result" /tmp/get.log
apt-get install -y -qq ./out/lwkget_*.deb curl aria2 nginx-light iproute2 procps > /dev/null 2>&1
useradd -m moon; mkdir -p /tmp/r; chown moon: /tmp/r; chmod 700 /tmp/r
cat > /tmp/race.py <<'PY'
import os, subprocess, sys, time, statistics, shutil
ns, turns, url, size = sys.argv[1], int(sys.argv[2]), sys.argv[3], int(sys.argv[4])
pre = [] if ns == "-" else ["ip", "netns", "exec", ns]
me = pre + ["setpriv", "--reuid=moon", "--regid=moon", "--init-groups", "env", "HOME=/home/moon", "XDG_RUNTIME_DIR=/tmp/r"]
d = "/home/moon/race"
runs = {"curl": ["curl", "-sSfL", "-o", d + "/f", url], "aria2, 16 connections": ["aria2c", "-q", "--no-conf", "-x16", "-s16", "-k1M", "--file-allocation=none", "-d", d, "-o", "f", url],
        "LwkGet": ["lwkget", "get", url, "--to", d, "--name", "f", "--wait"]}
took = {k: [] for k in runs}
for i in range(turns):
    for k, c in runs.items():
        shutil.rmtree(d, ignore_errors=True); os.makedirs(d); shutil.chown(d, "moon", "moon")
        t = time.time(); r = subprocess.run(me + c, capture_output=True, text=True, timeout=170); took[k].append(time.time() - t)
        n = os.path.getsize(d + "/f") if os.path.exists(d + "/f") else 0
        if r.returncode or n != size: print("  !!", k, r.returncode, n, (r.stderr + r.stdout)[-200:])
for k, t in took.items(): print(f"  {k:24} {statistics.median(t):7.2f} s   {size/1e6/statistics.median(t):7.1f} MB/s   {' '.join(f'{x:.2f}' for x in t)}")
PY
B=https://deb.debian.org/debian/pool/main/l/linux/$(curl -s https://deb.debian.org/debian/pool/main/l/linux/ | grep -oE 'linux_6[^"]*orig.tar.xz' | head -1)
N=$(curl -sIL $B | tr -d '\r' | awk 'tolower($1)=="content-length:"{n=$2} END{print n}')
echo "== a very fast line: $N bytes"; python3 /tmp/race.py - 5 $B $N
# A server of our own, in a network of its own.
ip netns add home; ip link add name wa type veth peer name wb; ip link set wb netns home; ip addr add 10.8.0.1/24 dev wa; ip link set dev wa up
ip netns exec home sh -c 'ip addr add 10.8.0.2/24 dev wb; ip link set dev wb up; ip link set dev lo up'
mkdir -p /srv/f; head -c 40000000 /dev/urandom > /srv/f/big; chmod -R a+rX /srv
cat > /etc/nginx/nginx.conf <<'N'
worker_processes 2; events { worker_connections 512; }
http { access_log off; sendfile on; server { listen 8080; root /srv/f; location /slow/ { alias /srv/f/; limit_rate 2m; } } }
N
nginx; echo "== a server that gives 2 MB a second to each connection"; python3 /tmp/race.py home 1 http://10.8.0.1:8080/slow/big 40000000
if tc qdisc add dev wa root netem rate 50mbit delay 40ms loss 0.5% limit 2000 && ip netns exec home tc qdisc add dev wb root netem delay 40ms; then
echo "== like at home: 50 Mbit, far away (80 ms), 1 of 200 packets is lost"; python3 /tmp/race.py home 1 http://10.8.0.1:8080/big 40000000; fi
echo "== same file"; sha256sum /srv/f/big /home/moon/race/f | cut -c1-64 | uniq -c
