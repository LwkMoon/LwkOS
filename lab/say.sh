set -eu
apt-get update -qq; apt-get install -y -qq --no-install-recommends g++ pkg-config libonnxruntime-dev curl ca-certificates python3-numpy espeak-ng lame >/dev/null
g++ -O2 -std=c++20 -Wall -Wextra buddy/voice/voice.cpp $(pkg-config --cflags --libs libonnxruntime) -o lwk-voice
sed 's/0\.022 \//0.045 \//; s/calm(3200, 6)/calm(3200, 3)/' buddy/voice/voice.cpp > clear.cpp; cmp -s clear.cpp buddy/voice/voice.cpp && exit 1
g++ -O2 -std=c++20 clear.cpp $(pkg-config --cflags --libs libonnxruntime) -o lwk-clear
python3 lab/say.py
