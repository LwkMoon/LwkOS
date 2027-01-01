set -eu
apt-get update -qq; apt-get install -y -qq --no-install-recommends g++ pkg-config libonnxruntime-dev curl ca-certificates python3-numpy flac >/dev/null
apt-cache policy libonnxruntime-dev | head -3; apt-cache show libonnxruntime1.21 2>/dev/null | grep -E "Installed-Size|^Depends" || true
g++ -O2 -std=c++20 -Wall -Wextra buddy/voice/voice.cpp $(pkg-config --cflags --libs libonnxruntime) -o lwk-voice
curl -fsSL -o model.onnx "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/$1.onnx"
sha256sum model.onnx; ls -l model.onnx
curl -fsSL https://www.openslr.org/resources/12/dev-clean.tar.gz | tar xz
python3 lab/who.py
