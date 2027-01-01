set -eu
apt-get update -qq; apt-get install -y -qq --no-install-recommends g++ pkg-config libonnxruntime-dev curl ca-certificates python3-numpy espeak-ng lame >/dev/null
g++ -O2 -std=c++20 -Wall -Wextra buddy/voice/voice.cpp $(pkg-config --cflags --libs libonnxruntime) -o lwk-voice
python3 lab/say.py
