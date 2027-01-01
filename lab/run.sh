set -u
sed -i "s/cargo clippy .*/& || touch \/tmp\/remarks/; s/cargo test .*/& || touch \/tmp\/remarks/" scripts/packages.sh
sh scripts/packages.sh --deps turn > /tmp/build.log 2>&1 || { grep -nE "^(error|warning: unused)|panicked|FAILED|^test .*FAILED|not ok|^(FAIL|ERROR|AssertionError)" -A14 /tmp/build.log | head -260; tail -5 /tmp/build.log; exit 1; }
grep -E "^error(\[|:)|panicked" -A12 /tmp/build.log | head -120
grep -E "^test result|^ℹ (pass|fail)|^Ran" /tmp/build.log
apt-get install -y -qq ./out/lwkturn_*.deb curl procps poppler-utils file >/tmp/i.log 2>&1 || tail /tmp/i.log; dpkg -s lwkturn | grep Status
useradd -m moon; export LANG=C.UTF-8; W=/home/moon/w; mkdir -p $W out/lab; cd $W
magick -size 900x600 gradient:gold-navy -font IBM-Plex-Sans -pointsize 60 -annotate +60+300 "Lowkey until it ships" a.png 2>/dev/null || magick -size 900x600 gradient:gold-navy a.png
magick a.png -resize 50% b.jpg; magick a.png c.heic; printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4" fill="gold"/></svg>' > d.svg
ffmpeg -loglevel error -f lavfi -i testsrc2=s=1280x720:d=4 -f lavfi -i sine=440:d=4 -c:v libx264 -c:a aac -shortest v.mp4; ffmpeg -loglevel error -f lavfi -i sine=300:d=3 s.wav
printf '# Moon\n\nSome **bold** words and a list\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n' > m.md; printf 'hello\n  there\n' > t.txt; printf '1\n00:00:01,000 --> 00:00:02,000\nHi\n' > q.srt; echo '[{"a":1,"b":"x"},{"a":2,"b":"y"}]' > l.json
cp /usr/share/fonts/truetype/ibm-plex/IBMPlexSans-Regular.ttf f.ttf 2>/dev/null || cp "$(find /usr/share/fonts -name '*Plex*Sans-Regular*' | head -1)" f.otf
tar czf z.tar.gz a.png t.txt; chown -R moon: $W
me() { su moon -c "cd $W; HOME=/home/moon timeout 100 $*" 2>&1; }
t() { a=$(date +%s%N); out=$(me lwkturn to "$@"); r=$?; echo "$1 <- $2: $(( ($(date +%s%N)-a)/1000000 )) ms, $(echo "$out" | tail -1 | xargs -d '\n' -r sh -c 'if [ -e "$0" ]; then echo "$(basename "$0") $(stat -c %s "$0") $(file -b "$0" | cut -c1-70)"; else echo "! $0"; fi')"; }
ls
for g in jpg webp pdf small clean avif ico gif heic jxl tiff bmp svg txt; do t $g a.png; done
for g in jpg png pdf; do t $g c.heic; done; for g in png jpg webp pdf ico; do t $g d.svg; done
for g in small mp3 gif hevc webm mkv clean mov av1 avi m4a wav flac jpg srt; do t $g v.mp4; done
for g in mp3 m4a flac opus ogg loud aac aiff m4r; do t $g s.wav; done
t pdf m.md; t html m.md; t pdf t.txt; t vtt q.srt; t ass q.srt; t txt q.srt; t csv l.json; t yaml l.json; t toml l.json; t xml l.json
for g in otf ttf woff2 woff; do t $g f.*; done
t open z.tar.gz; t zip z.tar.gz; t 7z a.png b.jpg; t one a.png b.jpg c.heic d.svg m.pdf
for g in jpg png docx txt small split clean html flat; do t $g m.pdf; done; t search "'m flat.pdf'"; pdftotext "m flat search.pdf" - | head; pdftotext m.pdf - | head -12; pdfinfo "a and 4 more.pdf" | grep Pages
t docx "'a and 4 more.pdf'"; t pdf docx.docx; t mp3 a.png; t jpg nothing.png; printf 'x' > bad.pdf; t jpg bad.pdf; t docx t.txt
t small v.mp4 --part 0:01-0:02 --mute; t jpg a.png --quality 30 --side 300 --grey --turn 90; me lwkturn kinds a.png v.mp4; me lwkturn to jpg a.png --what
pdftoppm -r 60 -png m.pdf /tmp/m; cp /tmp/m*.png "$OLDPWD/out/lab/" 2>/dev/null; cp *.docx "$OLDPWD/out/lab/" 2>/dev/null; ls -a | grep lwkturn-
