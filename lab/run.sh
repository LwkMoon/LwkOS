set -u
apt-get update -qq; sh scripts/packages.sh --deps shell > /tmp/shell.log 2>&1 &
wait; echo "shell: $?"
for p in play settings store ask; do sh scripts/packages.sh --deps $p > /tmp/$p.log 2>&1; echo "$p: $?"; cp -r out/pack/*/usr/share/doc /tmp/docs-$p 2>/dev/null; done
curl -fsSL https://f-droid.org/repo/org.fdroid.fdroid_2000053.apk | sha256sum
for l in shell play settings store ask; do grep -E "^(error|warning)(\[|:)|panicked|FAILED|^no parts" -A12 /tmp/$l.log | head -60; grep -E "^test result|^ℹ (pass|fail)" /tmp/$l.log; done
f=/tmp/docs-play/lwkplay/parts.txt; [ -f $f ] || f=$(find /tmp/docs-play -name parts.txt | head -1); ls -la /tmp/docs-*/*/parts.txt /tmp/docs-*/parts.txt 2>/dev/null; head -24 $f; grep -c "^----" $f
