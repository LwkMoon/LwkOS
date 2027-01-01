set -u
apt-get update -qq
sh scripts/packages.sh --deps ask store > /tmp/store.log 2>&1; echo "ask store: $?"
grep -E "^(error|warning)(\[|:)|panicked|FAILED" -A12 /tmp/store.log | head -80; grep -E "^test result|^ℹ (pass|fail)" /tmp/store.log
