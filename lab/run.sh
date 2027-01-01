apt-get update -qq
for p in python3-pymupdf python3-fitz mupdf-tools python3-pikepdf qpdf poppler-utils imagemagick libmagickcore-7.q16-10-extra potrace python3-fonttools python3-brotli python3-yaml libreoffice-writer-nogui libreoffice-calc-nogui libreoffice-impress-nogui pandoc 7zip libarchive-tools tesseract-ocr-urd tesseract-ocr-eng libheif-plugin-x265 quickjs exiftool libimage-exiftool-perl python3-lxml aria2 ffmpeg yt-dlp; do printf '%s ' $p; apt-cache show --no-all-versions $p 2>/dev/null | awk '/^Version|^Installed-Size/{printf "%s ",$2}'; s=$(apt-get install -s --no-install-recommends $p 2>/dev/null | grep -c ^Inst); echo "new: $s"; done
size() { apt-get install --no-install-recommends --assume-no "$@" 2>/dev/null | grep -E "Need to get|disk space|Space needed|Download size"; }
apt-get install -y -qq --no-install-recommends ffmpeg imagemagick python3-pymupdf python3 libheif-plugin-x265 >/dev/null 2>&1
echo office; size libreoffice-writer-nogui libreoffice-calc-nogui libreoffice-impress-nogui; echo pandoc; size pandoc
magick -version | tail -4; magick -list format | grep -iE "^ *(heic|avif|jxl|cr2|dng|webp|svg|psd|ico|pdf|exr) "
python3 -c "import fitz; print(fitz.version, fitz.TOOLS.fitz_config)"
apt-get install -y -qq --no-install-recommends libmagickcore-7.q16-10-extra >/dev/null 2>&1; echo extra; magick -list format | grep -iE "^ *(heic|avif|jxl|cr2|dng|svg|exr) "
ffmpeg -hide_banner -encoders 2>/dev/null | grep -E "libx264|libx265|svtav1|libmp3lame|libopus|flac |libvpx-vp9|aac |vaapi|libwebp"
cd /tmp; apt-get download kwin-dev 2>/dev/null; dpkg -c kwin-dev*.deb | grep -E "seat.h|datadevice|abstract_data_source|wayland_server.h|input.h" ; dpkg -x kwin-dev*.deb k; grep -n "isDrag\|dragSource\|dragStarted\|dragEnded" -r k | head; grep -n "mimeTypes" k/usr/include/kwin/wayland/abstract_data_source.h
