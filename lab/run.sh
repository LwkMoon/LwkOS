apt-get update -qq; apt-get install -y -qq --no-install-recommends kdeconnect dbus-daemon python3 openssl iproute2 libglib2.0-bin >/dev/null 2>&1
useradd -m moon; H=/tmp/phone; mkdir -p $H
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 3650 -subj "/O=KDE/OU=KDE Connect/CN=1b2c3d4e5f60718293a4b5c6d7e8f901" -keyout $H/key.pem -out $H/cert.pem 2>/dev/null
cp scripts/pretend-phone.py $H; chmod 644 $H/*; chown -R moon $H
cat > /tmp/go.sh <<'X'
export QT_QPA_PLATFORM=offscreen QT_LOGGING_RULES="kdeconnect.*=true" XDG_RUNTIME_DIR=/tmp/r; mkdir -p -m700 /tmp/r
K=$(ls /usr/bin/kdeconnectd /usr/lib/*/libexec/kdeconnectd 2>/dev/null | head -1); $K > /tmp/phone/kde.log 2>&1 &
sleep 3; ss -Hlnptu | grep -i kde; python3 /tmp/phone/pretend-phone.py /tmp/phone > /tmp/phone/py.log 2>&1 &
for i in $(seq 12); do sleep 3; D=$(gdbus call --session -d org.kde.kdeconnect -o /modules/kdeconnect -m org.kde.kdeconnect.daemon.devices false false); echo "$D"; case "$D" in *1b2c*) break;; esac; done
I=/modules/kdeconnect/devices/1b2c3d4e5f60718293a4b5c6d7e8f901
gdbus call --session -d org.kde.kdeconnect -o $I -m org.kde.kdeconnect.device.requestPairing; sleep 2; touch /tmp/phone/yes; sleep 3
gdbus call --session -d org.kde.kdeconnect -o $I -m org.freedesktop.DBus.Properties.Get org.kde.kdeconnect.device isPaired
echo '{"type":"kdeconnect.battery","body":{"currentCharge":81,"isCharging":true,"thresholdEvent":0}}' >> /tmp/phone/say; sleep 2
gdbus call --session -d org.kde.kdeconnect -o $I/battery -m org.freedesktop.DBus.Properties.GetAll org.kde.kdeconnect.device.battery
seq 20000 > /tmp/r/numbers.txt; gdbus call --session -d org.kde.kdeconnect -o $I/share -m org.kde.kdeconnect.device.share.shareUrl file:///tmp/r/numbers.txt; sleep 3; cmp /tmp/r/numbers.txt /tmp/phone/got/numbers.txt && echo arrived
seq 30000 > /tmp/phone/holiday.txt; echo '{"type":"file","path":"/tmp/phone/holiday.txt"}' >> /tmp/phone/say; sleep 4; find /home/moon -name "holiday*" | xargs -r ls -la
echo ---; cut -c1-300 /tmp/phone/heard | head -20; echo ---; cut -c1-220 /tmp/phone/kde.log | tail -30; cat /tmp/phone/py.log
kill %1 %2
X
su moon -c "dbus-run-session -- bash /tmp/go.sh"
