set -eu
apt-get update -qq; apt-get install -y -qq --no-install-recommends g++ git cmake ninja-build curl ca-certificates python3 >/dev/null
git init -q l; git -C l fetch -q --depth 1 https://github.com/ggml-org/llama.cpp "$2"; git -C l checkout -q FETCH_HEAD
cmake -S l -B l/b -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON -DGGML_NATIVE=OFF -DGGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=ON -DGGML_OPENMP=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_UI=OFF -DLLAMA_BUILD_WEBUI=OFF >c.log 2>&1 || { tail -30 c.log; exit 1; }
cmake --build l/b --target llama-server ggml-cpu 2>&1 | tail -2; cmake --build l/b 2>&1 | tail -1
find l/b/bin -name "*.so*" ! -type l -o -name llama-server | xargs strip; du -shc $(find l/b/bin \( -name "*.so*" -o -name llama-server \) ! -type l) | tail -20
grep -m1 "model name" /proc/cpuinfo
curl -fsSL -o m.gguf "https://huggingface.co/$1"; sha256sum m.gguf; stat -c %s m.gguf
l/b/bin/llama-server -m m.gguf -t 2 -c 4096 -np 1 --jinja --reasoning-budget 0 --host 127.0.0.1 --port 8099 > s.log 2>&1 &
python3 lab/mind.py || { tail -40 s.log; exit 1; }
