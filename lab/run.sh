set -u
apt-get update -qq
sh scripts/packages.sh --deps files monitor store > /tmp/b.log 2>&1; echo "rest: $?"
grep -E "^(error|warning)(\[|:)|error:|panicked|FAILED|^not ok|✖" -A14 /tmp/b.log | head -170; grep -q "packages: done" /tmp/b.log || tail -25 /tmp/b.log; grep -E "^test result" /tmp/b.log
