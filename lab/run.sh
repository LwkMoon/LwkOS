apt-get update -qq; apt-get install -y -qq curl ca-certificates python3 > /dev/null 2>&1
curl -fsSL -o /tmp/f.apk https://f-droid.org/repo/org.fdroid.fdroid_2000053.apk; ls -l /tmp/f.apk; sha256sum /tmp/f.apk
curl -fsSL https://f-droid.org/repo/index-v2.json -o /tmp/i.json
python3 - <<'PY'
import json
for v in json.load(open('/tmp/i.json'))['packages']['org.fdroid.fdroid']['versions'].values():
    if v['manifest']['versionCode']==2000053: print(v['file'], v['manifest']['versionName'])
PY
