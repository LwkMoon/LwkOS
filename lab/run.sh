set -u
sh scripts/packages.sh --deps get > /tmp/build.log 2>&1 || { grep -nE "^(error|warning: unused)|panicked|FAILED|^test .*FAILED|not ok" -A14 /tmp/build.log | head -230; exit 1; }
grep -E "^test result|^ℹ (pass|fail)" /tmp/build.log
apt-get install -y -qq ./out/lwkget_*.deb curl procps >/dev/null 2>&1; dpkg -s lwkget | grep Status
useradd -m moon; export LANG=C.UTF-8
me() { su moon -c "XDG_RUNTIME_DIR=/tmp/run HOME=/home/moon timeout $T $*" 2>&1; }
mkdir -p /tmp/run; chown moon /tmp/run
T=100
echo "== a large file"; B=https://deb.debian.org/debian/pool/main/l/linux/$(curl -s https://deb.debian.org/debian/pool/main/l/linux/ | grep -oE 'linux_6[^"]*orig.tar.xz' | head -1); echo $B
t() { a=$(date +%s%N); "$@"; echo "took $(( ($(date +%s%N) - a) / 1000000 )) ms"; }
t me lwkget get $B --wait; ls -la /home/moon/Downloads; t curl -s -o /tmp/one $B; cmp /tmp/one /home/moon/Downloads/linux* && echo same
echo "== the whole list"; me lwkget list
for u in "https://www.youtube.com/watch?v=aqz-KE-bpKQ" "https://www.dailymotion.com/video/x8hkcnk" "https://www.tiktok.com/@scout2015/video/6718335390845095173" "https://www.reddit.com/r/videos/comments/6rrwyj/that_small_heart_attack/" "https://soundcloud.com/ethmusic/lostin-powers-she-so-heavy" "https://www.ted.com/talks/candace_parker_how_to_break_down_barriers_and_not_accept_limits" "https://www.instagram.com/p/aye83DjauH/" "https://streamable.com/dnd1" "https://www.twitch.tv/videos/6528877" "https://rumble.com/vdmum1-moose-the-dog-helps-girls-dig-a-snow-fort.html"; do (me lwkget look "'$u'" > /tmp/$(echo $u | tr -dc a-z0-9) ) & done; wait
for f in /tmp/https*; do echo "-- ${f#/tmp/}"; cut -c1-160 $f | head -5; done
echo "== torrent"; I=$(curl -s https://cdimage.debian.org/debian-cd/current/amd64/bt-cd/ | grep -oE 'debian-[0-9.]*-amd64-netinst.iso.torrent' | head -1); me lwkget get https://cdimage.debian.org/debian-cd/current/amd64/bt-cd/$I --wait; me lwkget list | tail -1
echo "== limit, pause, resume"; me lwkget limit 2000; me lwkget get $B --name again.xz; sleep 5; me lwkget list | tail -1; me lwkget pause all; sleep 1; me lwkget list | tail -2; me lwkget limit 0; me lwkget resume all; sleep 9; me lwkget list | tail -2; cmp /tmp/one /home/moon/Downloads/again.xz && echo same
echo "== gone"; me lwkget get https://deb.debian.org/nothing.zip --wait
ls -la /home/moon/Downloads
