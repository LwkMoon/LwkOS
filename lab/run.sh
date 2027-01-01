set -u
apt-get update -qq
sh scripts/packages.sh --deps buddy shell > /tmp/b.log 2>&1; echo "buddy shell: $?"
grep -E "^(error|warning)(\[|:)|panicked|FAILED" -A14 /tmp/b.log | head -150; grep -E "^test result|^test hello" /tmp/b.log
