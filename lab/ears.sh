set -eu
apt-get update -qq; apt-get install -y -qq --no-install-recommends g++ cmake ninja-build git cargo curl ca-certificates python3-pip python3-numpy espeak-ng flac util-linux time >/dev/null
pip install -q --break-system-packages onnxruntime
curl -fsSL https://sh.rustup.rs | sh -s -- -q -y --profile minimal --default-toolchain 1.92.0 >/dev/null 2>&1; export PATH="$HOME/.cargo/bin:$PATH"
rustc --version; grep -m1 "model name" /proc/cpuinfo; grep -om1 -E "avx512f|avx2" /proc/cpuinfo | sort -u
git init -q w; git -C w fetch -q --depth 1 https://github.com/ggml-org/whisper.cpp 4979e04f5dcaccb36057e059bbaed8a2f5288315; git -C w checkout -q FETCH_HEAD
# Only what the laptop has: AVX2, nothing newer
( cmake -S w -B w/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DGGML_NATIVE=OFF -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON -DGGML_OPENMP=OFF -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_SERVER=OFF >/dev/null; cmake --build w/build --target whisper-cli 2>&1 | tail -1 ) &
( cd lab/ears; cargo build --release 2>&1 | tail -25 ) &
H=https://huggingface.co
( curl -fsSL -o base.bin $H/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin; curl -fsSL -o small.bin $H/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin
  for m in en-es-it-pt en-ru-uk silero_vad.onnx; do f=$m.tzf; [ $m = silero_vad.onnx ] && f=$m; curl -fsSL $H/TelegramMessenger/TinyASR/resolve/main/models/$f.gz | gunzip > $f; done; ls -l *.bin *.tzf *.onnx ) &
( curl -fsSL https://www.openslr.org/resources/12/dev-clean.tar.gz | tar xz ) &
wait
python3 lab/ears.py
