set -eu
apt-get update -qq; apt-get install -y -qq --no-install-recommends g++ cmake ninja-build git curl ca-certificates python3-pip python3-numpy espeak-ng util-linux time >/dev/null
pip install -q --break-system-packages onnxruntime 2>/dev/null
curl -fsSL https://sh.rustup.rs | sh -s -- -q -y --profile minimal --default-toolchain 1.92.0 >/dev/null 2>&1; export PATH="$HOME/.cargo/bin:$PATH"
git init -q w; git -C w fetch -q --depth 1 https://github.com/ggml-org/whisper.cpp 4979e04f5dcaccb36057e059bbaed8a2f5288315; git -C w checkout -q FETCH_HEAD
git init -q lab/tinyasr; git -C lab/tinyasr remote add origin https://github.com/dkaraush/tinyasr; git -C lab/tinyasr sparse-checkout set --no-cone /src/ /include/ /Cargo.toml /README.md; git -C lab/tinyasr fetch -q --depth 1 --filter=blob:none origin caecfc07cc1ebc5cc13337642ae7641c56455a6d; git -C lab/tinyasr checkout -q FETCH_HEAD
sed -i 's#^tinyasr = .*#tinyasr = { path = "../tinyasr" }#' lab/ears/Cargo.toml
( cmake -S w -B w/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DGGML_NATIVE=OFF -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON -DGGML_OPENMP=OFF -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_SERVER=OFF >/dev/null; cmake --build w/build --target whisper-cli 2>&1 | tail -1 ) &
( cd lab/ears; cargo build --release 2>&1 | tail -3 ) &
H=https://huggingface.co
( curl -fsSL -o swift.bin $H/rohitag13/whisper-hindi2hinglish-swift-GGUF/resolve/main/ggml-hinglish-swift-q5_1.bin
  for m in hi-mr-ur en-ru-uk; do curl -fsSL $H/TelegramMessenger/TinyASR/resolve/main/models/$m.tzf.gz | gunzip > $m.tzf; done
  curl -fsSL $H/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz | gunzip > silero_vad.onnx
  curl -fsSL $H/Hithere07/vani-tinyasr-en-hi-te-roman/resolve/main/vani-en-hi-te-roman.tzf.gz > v.gz; sha256sum v.gz; gunzip -c v.gz > vani.tzf ) &
for l in hi_in ur_pk en_us; do ( mkdir -p f/$l; curl -fsSL -o f/$l.tsv $H/datasets/google/fleurs/resolve/main/data/$l/test.tsv; curl -fsSL $H/datasets/google/fleurs/resolve/main/data/$l/audio/test.tar.gz | tar xz -C f/$l ) & done
wait
python3 lab/ears.py
