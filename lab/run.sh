set -u
apt-get update -qq
sh scripts/packages.sh --deps shell > /tmp/b.log 2>&1; echo "shell: $?"
grep -E "^(error|warning)(\[|:)|error:|panicked|FAILED|^not ok|✖" -A14 /tmp/b.log | head -170; grep -q "packages: done" /tmp/b.log || tail -25 /tmp/b.log; grep -E "^test result|^test .*FAILED" /tmp/b.log
