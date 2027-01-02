set -u
apt-get update -qq
# the clock helper, with a pretend PC
apt-get install -y -qq tzdata > /dev/null 2>&1
mkdir -p /tmp/bin; printf '#!/bin/sh\necho "SET $*"\n' > /tmp/bin/timedatectl; chmod +x /tmp/bin/timedatectl
ln -sf /usr/share/zoneinfo/Etc/UTC /etc/localtime
for off in 18000 18123 17900 -18000 19800 20700 3600 0 19000 7 -12600 43200 90000; do
  began=$(($(date +%s) - $(cut -d. -f1 /proc/uptime) + off)); echo $began > /run/lwk-clock
  printf '%s: ' "$off"; PATH=/tmp/bin:$PATH sh settings/data/lwk-clock fit | tr '\n' ' '; echo
done
sh settings/data/lwk-clock note; cat /run/lwk-clock
sh scripts/packages.sh --deps buddy > /tmp/b.log 2>&1; echo "buddy: $?"
grep -E "^(error|warning)(\[|:)|error:|panicked|FAILED|^not ok|✖" -A14 /tmp/b.log | head -170; grep -q "packages: done" /tmp/b.log || tail -25 /tmp/b.log; grep -E "^test result|^test hello" /tmp/b.log
