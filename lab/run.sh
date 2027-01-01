set -u
sh scripts/packages.sh --deps shell > /tmp/shell.log 2>&1; echo "shell: $?"
grep -E "^(error|warning)(\[|:)|panicked|FAILED" -A14 /tmp/shell.log | head -150; grep -E "^test result|^test touch" /tmp/shell.log
