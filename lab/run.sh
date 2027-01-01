set -u
mkdir -p out/lab; apt-get update -qq
sh scripts/packages.sh --deps buddy monitor play > /tmp/b.log 2>&1; echo "built: $?"
grep -E "^(error|warning)(\[|:)|panicked|FAILED" -A12 /tmp/b.log | head -60; grep -E "^test result" /tmp/b.log
ls out/*.deb out/*/*.deb 2>/dev/null
apt-get install -y -qq --no-install-recommends kwin-wayland kwin-wayland-backend-virtual libgl1-mesa-dri libgbm1 dbus-daemon python3 procps pipewire pipewire-pulse wireplumber fonts-ibm-plex libgtk-layer-shell0 libwebkit2gtk-4.1-0 > /tmp/i.log 2>&1 || apt-get install -y -qq --no-install-recommends kwin-wayland libgl1-mesa-dri dbus-daemon python3 procps pipewire wireplumber fonts-ibm-plex libgtk-layer-shell0 libwebkit2gtk-4.1-0 > /tmp/i.log 2>&1; echo "installed: $?"; tail -2 /tmp/i.log
for p in lwkbuddy lwkmonitor lwkplay; do cp -a out/pack/$p/. / ; done
useradd -m moon; mkdir -p -m700 /tmp/r; chown moon /tmp/r
su moon -c 'mkdir -p -m700 ~/.lwkbuddy; echo "{\"met\":true,\"stay\":true,\"tourAsked\":\"tourAsk\",\"askedBrain\":true,\"brief\":false}" > ~/.lwkbuddy/settings.json'
cat > /tmp/go.sh <<'X'
export XDG_RUNTIME_DIR=/tmp/r XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=KDE
kwin_wayland --virtual --width 1366 --height 768 --no-lockscreen --socket wayland-9 > /tmp/kwin.log 2>&1 &
sleep 6; export WAYLAND_DISPLAY=wayland-9 GDK_BACKEND=wayland
grep -iE "opengl|software|llvm|egl|render" /tmp/kwin.log | head
run() { # name, variables..., -- program
  name=$1; shift; v=; while [ "$1" != -- ]; do v="$v $1"; shift; done; shift
  env $v "$@" > /tmp/$name.log 2>&1 & p=$!
  sleep ${WAIT:-35}; echo "== $name"; touch /tmp/r/measure; while [ -e /tmp/r/measure ]; do sleep 0.3; done
  kill $p; sleep 2; pkill -f "^/usr/lib.*WebKit"; sleep 1; head -3 /tmp/$name.log
}
run buddy-as-is -- lwkbuddy call
run buddy-plain WEBKIT_DISABLE_COMPOSITING_MODE=1 -- lwkbuddy call
run buddy-shm WEBKIT_DISABLE_DMABUF_RENDERER=1 -- lwkbuddy call
WAIT=10
run monitor-as-is -- lwkmonitor
run monitor-plain WEBKIT_DISABLE_COMPOSITING_MODE=1 -- lwkmonitor
run play-as-is -- lwkplay
run play-plain WEBKIT_DISABLE_COMPOSITING_MODE=1 -- lwkplay
touch /tmp/r/over
X
(while [ ! -e /tmp/r/over ]; do if [ -e /tmp/r/measure ]; then python3 scripts/light.py rest 20 | head -4; rm /tmp/r/measure; fi; sleep 0.3; done) &
timeout 900 su moon -c "dbus-run-session -- bash /tmp/go.sh"; nproc
