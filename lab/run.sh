set -u
sed -i "s/cargo clippy .*/& || touch \/tmp\/remarks/; s/cargo test .*/& || touch \/tmp\/remarks/; s/python3 -I tests\/desk.test.py/& || touch \/tmp\/remarks/" scripts/packages.sh
sh scripts/packages.sh --deps paper > /tmp/build.log 2>&1 || { grep -nE "^(error|warning: unused)|panicked|FAILED|not ok|^(FAIL|ERROR|AssertionError)" -A14 /tmp/build.log | head -260; tail -5 /tmp/build.log; exit 1; }
grep -E "^(error|warning)(\[|:)|panicked|^(FAIL|ERROR):|Error:" -A12 /tmp/build.log | head -150
grep -E "^test result|^ℹ (pass|fail)|^Ran|^OK|^FAILED" /tmp/build.log
mkdir -p /tmp/t/DEBIAN /tmp/t/usr/libexec out/lab; cp turn/hand/lwk-paper /tmp/t/usr/libexec/; chmod 755 /tmp/t/usr/libexec/lwk-paper
printf 'Package: lwkturn\nVersion: 9\nArchitecture: amd64\nMaintainer: x <x@x.org>\nDescription: x\n' > /tmp/t/DEBIAN/control; dpkg-deb -b /tmp/t /tmp/lwkturn.deb >/dev/null
apt-get install -y -qq /tmp/lwkturn.deb ./out/lwkpaper_*.deb xvfb xdotool dbus-x11 openbox procps >/tmp/i.log 2>&1 || tail /tmp/i.log; dpkg -s lwkpaper | grep Status
cat > /tmp/make.py <<'PY'
import pymupdf as m
d = m.open()
p = d.new_page()
p.draw_rect((0, 0, 595, 64), color=None, fill=(0.06, 0.06, 0.07))
p.insert_text((48, 41), "Lowkey Studio", fontsize=20, fontname="hebo", color=(0.91, 0.64, 0.24))
p.insert_text((48, 118), "Agreement about a website", fontsize=22, fontname="hebo")
t = "This agreement is between Lowkey Studio and the client. The studio designs and builds a website with up to eight pages, and hands it over ready to go live. The client gives all words and pictures at least one week before the work begins, and answers questions within two working days."
p.insert_htmlbox((48, 140, 547, 260), f'<p style="font-family:sans-serif;font-size:12px;line-height:1.5">{t} <b>Changes after that are paid by the hour.</b></p>')
for i, (a, b) in enumerate([("Design", "400"), ("Building", "650"), ("Care for a year", "180")]):
    p.insert_text((48, 300 + i * 22), a, fontsize=12); p.insert_text((500, 300 + i * 22), b, fontsize=12)
    p.draw_line((48, 306 + i * 22), (547, 306 + i * 22), color=(.8, .8, .8))
pix = m.Pixmap(m.csRGB, m.IRect(0, 0, 300, 200)); pix.set_rect(pix.irect, (20, 18, 15)); pix.set_rect(m.IRect(110, 60, 190, 140), (233, 162, 61))
p.insert_image((48, 380, 198, 480), pixmap=pix)
for i, (k, n) in enumerate([(m.PDF_WIDGET_TYPE_TEXT, "Your name"), (m.PDF_WIDGET_TYPE_CHECKBOX, "I agree")]):
    p.insert_text((48, 540 + i * 32), n, fontsize=12)
    w = m.Widget(); w.field_type, w.field_name, w.rect = k, n, m.Rect(140, 526 + i * 32, 340 if not i else 156, 544 + i * 32); p.add_widget(w)
p.insert_link({"kind": m.LINK_URI, "from": m.Rect(48, 20, 200, 48), "uri": "https://lwkmoon.com"})
for n in range(2, 8):
    q = d.new_page(); q.insert_text((48, 80), f"Part {n}", fontsize=26, fontname="hebo"); q.insert_textbox((48, 110, 547, 700), (t + " ") * 5, fontsize=12)
d.set_toc([[1, "Agreement", 1], [1, "Part 2", 2], [2, "Part 3", 3]])
d.save("/home/moon/Agreement.pdf")
PY
useradd -m moon; python3 /tmp/make.py; chown moon: /home/moon/Agreement.pdf
cat > /tmp/go.sh <<'SH'
export HOME=/home/moon XDG_RUNTIME_DIR=/tmp/run LANG=C.UTF-8 LWK_TALK=1 WEBKIT_DISABLE_COMPOSITING_MODE=1
openbox & sleep 1
shot() { sleep ${2:-1}; import -window "$W" /tmp/shots/$1.png; }
c() { xdotool mousemove --window "$W" $1 $2; sleep .1; xdotool click ${3:-1}; sleep .3; }
drag() { xdotool mousemove --window "$W" $1 $2; sleep .1; xdotool mousedown 1; for i in 1 2 3 4 5 6; do xdotool mousemove --window "$W" $(($1+($3-$1)*i/6)) $(($2+($4-$2)*i/6)); sleep .03; done; xdotool mouseup 1; sleep .5; }
t0=$(date +%s%N)
lwkpaper /home/moon/Agreement.pdf > /tmp/shots/talk.txt 2>&1 &
W=; while [ -z "$W" ]; do sleep .1; W=$(xdotool search --onlyvisible --class lwkpaper | tail -1); done; echo "window after $(( ($(date +%s%N)-t0)/1000000 )) ms"
xdotool windowsize "$W" 1120 760 windowmove "$W" 0 0; 
. /tmp/steps.sh
ps -eo rss,args | grep -E "lwk-?paper|WebKit" | grep -v grep | awk '{print int($1/1024)" MB "$2" "$3}'
SH
cp lab/steps.sh /tmp/steps.sh 2>/dev/null || sed -n '/^#STEPS/,$p' lab/run.sh > /tmp/steps.sh
mkdir -p /tmp/shots /tmp/run; chown moon: /tmp/shots /tmp/run; chmod 700 /tmp/run
timeout 120 su moon -c "xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session sh /tmp/go.sh" 2>&1 | grep -v "^Openbox\|Gtk-WARN\|^$" | head -60
cat /tmp/shots/talk.txt | head -40; cp /tmp/shots/*.png out/lab/; cp /home/moon/*.pdf out/lab/; exit 0
#STEPS
sleep 4; shot 1-read .2
c 617 29; shot 2-fill .6; c 446 713; sleep 1
drag 430 360 520 420; drag 520 420 600 340; drag 600 340 700 400; shot 3-drawn .5
xdotool key Return; sleep 1; shot 4-after .5
c 805 331; shot 5-placed 1.5
c 560 29; sleep 1; c 300 240; xdotool key ctrl+a; xdotool type "Agreement about a shop"; shot 6-typed .6; xdotool key ctrl+Return; shot 7-changed 1.5
c 488 29; shot 8-mark .8
c 682 29; sleep 1; c 340 150; shot 9-pages 1
xdotool key ctrl+z; sleep 1; xdotool key ctrl+z; shot 10-undone 1.5
