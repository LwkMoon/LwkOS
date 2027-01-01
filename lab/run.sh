set -u
apt-get update -qq; apt-get install -y -qq --no-install-recommends python3-pymupdf tesseract-ocr tesseract-ocr-eng imagemagick fonts-liberation fonts-noto-core fonts-crosextra-carlito fontconfig >/tmp/i.log 2>&1 || tail /tmp/i.log
mkdir -p out/lab; python3 -I paper/tests/desk.test.py 2>&1 | grep -v "ResourceWarning\|^  \(head\|doc\|data\) = " | tail -90
