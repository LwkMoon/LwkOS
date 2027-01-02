set -u
apt-get update -qq; apt-get install -y -qq --no-install-recommends kdeconnect dbus dbus-daemon python3 python3-dbus python3-gi openssl procps iproute2 dbus-bin > /tmp/apt.txt 2>&1 || tail -3 /tmp/apt.txt
mkdir -p /tmp/phone /tmp/run; cd /tmp/phone; export XDG_RUNTIME_DIR=/tmp/run QT_QPA_PLATFORM=offscreen QT_LOGGING_RULES='kdeconnect.*=true;kf.kio.*=true' HOME=/root
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 3650 -subj '/O=KDE/OU=KDE Connect/CN=1b2c3d4e5f60718293a4b5c6d7e8f901' -keyout key.pem -out cert.pem 2>/dev/null
touch yes; S=$GITHUB_WORKSPACE/scripts; [ -d "$S" ] || S=$OLDPWD/scripts
cat > /tmp/jobs.py <<'P'
import dbus,dbus.service,dbus.mainloop.glib,time,sys
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True); bus=dbus.SessionBus(); t0=time.time(); n=[0]
def say(*a): print(f"{time.time()-t0:7.2f}",*a,flush=True)
class V(dbus.service.Object):
    I='org.kde.JobViewV2'
    @dbus.service.method(I,'s','')
    def terminate(s,e): say(s.p,'terminate',repr(str(e)))
    @dbus.service.method(I,'b','')
    def setSuspended(s,x): say(s.p,'suspended',x)
    @dbus.service.method(I,'ts','')
    def setTotalAmount(s,a,u): say(s.p,'total',a,u)
    @dbus.service.method(I,'ts','')
    def setProcessedAmount(s,a,u): say(s.p,'done',a,u)
    @dbus.service.method(I,'u','')
    def setPercent(s,a): say(s.p,'percent',a)
    @dbus.service.method(I,'t','')
    def setSpeed(s,a): say(s.p,'speed',a)
    @dbus.service.method(I,'s','')
    def setInfoMessage(s,a): say(s.p,'info',a)
    @dbus.service.method(I,'uss','b')
    def setDescriptionField(s,a,b,c): say(s.p,'field',a,b,c); return True
    @dbus.service.method(I,'u','')
    def clearDescriptionField(s,a): say(s.p,'clear',a)
    @dbus.service.method(I,'v','')
    def setDestUrl(s,a): say(s.p,'dest',a)
    @dbus.service.method(I,'u','')
    def setError(s,a): say(s.p,'error',a)
class W(dbus.service.Object):
    I='org.kde.JobViewV3'
    @dbus.service.method(I,'usa{sv}','')
    def terminate(s,c,e,h): say(s.p,'terminate',int(c),repr(str(e)),dict(h))
    @dbus.service.method(I,'a{sv}','')
    def update(s,h): say(s.p,'update',{str(k):str(v) for k,v in h.items()})
def view(C):
    n[0]+=1; p=f'/JobViewServer/JobView_{n[0]}'; v=C(bus,p); v.p=p; return dbus.ObjectPath(p)
class S(dbus.service.Object):
    @dbus.service.method('org.kde.kuiserver','','b')
    def requiresJobTracker(s): say('requires?'); return False
class S1(S):
    @dbus.service.method('org.kde.JobViewServer','ssi','o')
    def requestView(s,a,i,c): say('view 1',a,i,c); return view(V)
class S2(S1):
    @dbus.service.method('org.kde.JobViewServerV2','sia{sv}','o',)
    def requestView(s,a,c,h): say('view 2',a,c,dict(h)); return view(W)
name=[dbus.service.BusName(x,bus) for x in ('org.kde.kuiserver','org.kde.JobViewServer')]
o=(S1 if sys.argv[1]=='1' else S2)(bus,'/JobViewServer'); GLib.MainLoop().run()
P
cat > /tmp/go.sh <<P
python3 /tmp/jobs.py \$1 > /tmp/jobs\$1.txt 2>&1 &
J=\$!
if [ "\$1" = 1 ]; then python3 $S/pretend-phone.py /tmp/phone & fi
d=\$(ls /usr/lib/*/libexec/kdeconnectd /usr/libexec/kdeconnectd /usr/lib/*/kdeconnectd /usr/bin/kdeconnectd 2>/dev/null | head -1); echo "daemon \$d"
\$d > /tmp/kc\$1.txt 2>&1 &
K=\$!
ID=1b2c3d4e5f60718293a4b5c6d7e8f901
for i in \$(seq 30); do sleep 1; kdeconnect-cli -l 2>/dev/null | grep -q "Moon.*reachable" && break; done
kdeconnect-cli -l
[ "\$1" = 1 ] && kdeconnect-cli -d \$ID --pair; sleep 4; kdeconnect-cli -l
head -c 400000 /dev/urandom > /tmp/a.bin; cp /tmp/a.bin /tmp/b.bin
rm -f /tmp/phone/refuse
for how in good plain tls; do
  [ \$how = good ] || echo \$how > /tmp/phone/refuse
  echo "--- \$how" >> /tmp/jobs\$1.txt; kdeconnect-cli -d \$ID --share /tmp/a.bin; sleep 5
done
echo "--- two at once" >> /tmp/jobs\$1.txt; kdeconnect-cli -d \$ID --share /tmp/a.bin --share /tmp/b.bin; sleep 5
kill \$K \$J; sleep 1
echo "===== views \$1"; cat /tmp/jobs\$1.txt | cut -c1-260; echo; grep -iE "job|error" /tmp/kc\$1.txt | tail -12
P
dbus-run-session -- sh -c 'sh /tmp/go.sh 1; sh /tmp/go.sh 2'; grep -iE "refused|^file" /tmp/phone/heard
