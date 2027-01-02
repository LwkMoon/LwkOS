#!/bin/sh
# Builds LwkShell, LwkGlass and the Lwk apps, and packs them as .deb files into out/.
# Runs inside Debian 13.
#
# packages.sh [--deps] [shell] [glass] [buddy] [monitor] [store] [settings] [files] [ask] [vault] [get] [turn] [paper] [play]
#
# --deps installs what is needed first. Without a name it builds all.
set -eu
cd "$(dirname "$0")/.."
export DEBIAN_FRONTEND=noninteractive
version=$(sed -n 's/^version = "\(.*\)"/\1/p' shell/Cargo.toml | head -1)
mkdir -p out

deps= shell= glass= buddy= monitor= store= settings= files= ask= vault= get= turn= paper= play=
for word in "$@"; do
    case $word in
        --deps) deps=1 ;;
        shell) shell=1 ;;
        glass) glass=1 ;;
        buddy) buddy=1 ;;
        monitor) monitor=1 ;;
        store) store=1 ;;
        settings) settings=1 ;;
        vault) vault=1 ;;
        get) get=1 ;;
        turn) turn=1 ;;
        paper) paper=1 ;;
        play) play=1 ;;
        files) files=1 ;;
        ask) ask=1 ;;
        *) echo "unknown: $word" >&2; exit 2 ;;
    esac
done
[ -n "$shell$glass$buddy$monitor$store$settings$files$ask$vault$get$turn$paper$play" ] || shell=1 glass=1 buddy=1 monitor=1 store=1 settings=1 files=1 ask=1 vault=1 get=1 turn=1 paper=1 play=1

if [ -n "$deps" ]; then
    # The font is in contrib.
    sed -i 's/^Components: main$/Components: main contrib/' /etc/apt/sources.list.d/debian.sources
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends ca-certificates fonts-ibm-plex >/dev/null
    [ -z "$shell" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo libxkbcommon-dev pkg-config rust-clippy rustc unicode-cldr-core unicode-data xkb-data >/dev/null
    [ -z "$glass" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cmake extra-cmake-modules kwin-dev libdrm-dev libepoxy-dev libkdecorations3-dev \
        libwayland-dev ninja-build pkg-config qt6-base-private-dev >/dev/null
    [ -z "$buddy" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo cmake curl git libgtk-layer-shell-dev libonnxruntime-dev libwebkit2gtk-4.1-dev ninja-build nodejs pkg-config rust-clippy rustc >/dev/null
    [ -z "$monitor$store$settings$play" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo libwebkit2gtk-4.1-dev nodejs pkg-config rust-clippy rustc >/dev/null
    [ -z "$get" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo libcurl4-openssl-dev libssl-dev libwebkit2gtk-4.1-dev nodejs openssl pkg-config python3 rust-clippy rustc >/dev/null
    # The papers are tested with the real programs.
    [ -z "$turn" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo libwebkit2gtk-4.1-dev nodejs pkg-config python3-fonttools python3-pymupdf python3-yaml rust-clippy rustc >/dev/null
    [ -z "$paper" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo fontconfig fonts-crosextra-carlito fonts-liberation fonts-noto-core imagemagick libwebkit2gtk-4.1-dev nodejs pkg-config python3-pymupdf \
        rust-clippy rustc tesseract-ocr tesseract-ocr-eng >/dev/null
    # The vault is tested with the real KeePassXC.
    [ -z "$vault" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo keepassxc-minimal libwebkit2gtk-4.1-dev nodejs pkg-config rust-clippy rustc >/dev/null
    [ -z "$ask" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo libgtk-3-dev libgtk-layer-shell-dev pkg-config rust-clippy rustc >/dev/null
    # LwkExplorer needs a newer Rust, which Debian has for browsers. It takes the place of the other one.
    [ -z "$files" ] || apt-get install -y -qq --no-install-recommends \
        build-essential cargo-web libwayland-dev libxkbcommon-dev pkg-config rust-web-clippy rustc-web \
        libarchive-tools shared-mime-info xdg-utils >/dev/null
fi

pack() { # name, section, depends, description
    root=out/pack/$1
    mkdir -p "$root/DEBIAN" "$root/usr/share/doc/$1"
    cp "$5" "$root/usr/share/doc/$1/copyright"
    cat > "$root/DEBIAN/control" <<END
Package: $1
Version: $version
Section: $2
Priority: optional
Architecture: amd64
Maintainer: LwkMoon <300192895+LwkMoon@users.noreply.github.com>
Depends: $3
Homepage: https://github.com/LwkMoon/LwkOS
Description: $4
END
    dpkg-deb --root-owner-group --build "$root" "out/$1_${version}_amd64.deb"
}
# The terms of the libraries inside a program have to come with it.
parts() { # its folder, its package
    mkdir -p "out/pack/$2/usr/share/doc/$2"
    crates=${CARGO_HOME:-$HOME/.cargo}/registry/src
    (cd "$1" && cargo tree --locked -e normal --prefix none -f '{p}|{l}|{r}') | sed 's/ (\*)$//' | sort -u | while IFS='|' read -r name terms home; do
        case $name in *"("*) continue ;; esac
        printf '%s\n%s, for %s\n%s\n%s\n\n' "----------------------------------------" "$name" "$2" "${terms:-See its page}" "$home"
        for text in "$crates"/*/"${name% v*}-${name#* v}"/[Ll][Ii][Cc][Ee][Nn][CcSs][Ee]*; do [ -f "$text" ] && cat "$text" && echo; done
        :
    done > "out/pack/$2/usr/share/doc/$2/parts.txt"
    [ -s "out/pack/$2/usr/share/doc/$2/parts.txt" ] || { echo "no parts of $2" >&2; exit 1; }
}
rm -rf out/pack

if [ -n "$shell" ]; then
    find /usr/share/fonts -name 'IBMPlexSans-Medium.*'
    (
        cd shell
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        # The stand-in for apps, which only the tests need.
        cargo build --release --locked --bins --examples
    )
    install -Dm755 shell/target/release/lwkshell out/pack/lwkshell/usr/bin/lwkshell
    ln -s lwkshell out/pack/lwkshell/usr/bin/lwk
    install -Dm644 shell/data/lwkshell.desktop out/pack/lwkshell/usr/share/applications/lwkshell.desktop
    install -Dm644 shell/data/lwkphone.desktop out/pack/lwkshell/usr/share/applications/lwkphone.desktop
    install -Dm644 shell/data/lwk.portal out/pack/lwkshell/usr/share/xdg-desktop-portal/portals/lwk.portal
    install -Dm644 shell/data/lwkos-portals.conf out/pack/lwkshell/usr/share/xdg-desktop-portal/lwkos-portals.conf
    install -Dm644 shell/data/org.freedesktop.impl.portal.desktop.lwk.service out/pack/lwkshell/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.lwk.service
    for keys in launcher keys; do
        install -Dm644 shell/data/lwk-$keys.desktop out/pack/lwkshell/usr/share/kglobalaccel/lwk-$keys.desktop
    done
    install -Dm755 shell/target/release/examples/player out/test/player
    # Unicode's names and search words for the emoji picker.
    mkdir -p out/pack/lwkshell/usr/share/lwkos
    LC_ALL=C awk -f scripts/emoji.awk /usr/share/unicode/cldr/common/annotations/en.xml /usr/share/unicode/emoji/emoji-test.txt \
        > out/pack/lwkshell/usr/share/lwkos/emoji.txt
    chmod 644 out/pack/lwkshell/usr/share/lwkos/emoji.txt
    grep -c . out/pack/lwkshell/usr/share/lwkos/emoji.txt
    grep -m3 -E 'tears of joy|Pakistan|red heart' out/pack/lwkshell/usr/share/lwkos/emoji.txt
    parts shell lwkshell
    pack lwkshell x11 "libc6, libxkbcommon0, dbus-bin, libkf6config-bin, fonts-ibm-plex, wl-clipboard, curl, xdg-utils, fonts-noto-color-emoji, ffmpegthumbnailer, pipewire-bin, wireplumber, libkscreen-bin, espeak-ng, qt6-wayland, tesseract-ocr, gstreamer1.0-tools, gstreamer1.0-pipewire, gstreamer1.0-plugins-good, gstreamer1.0-plugins-ugly, gstreamer1.0-libav" "The desktop of LwkOS" LICENSE
fi

if [ -n "$glass" ]; then
    cmake -S glass -B glass/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
    cmake --build glass/build -- -k 0
    DESTDIR="$PWD/out/pack/lwkglass" cmake --install glass/build
    # All windows at a glance.
    mkdir -p out/pack/lwkglass/usr/share/kwin/effects
    cp -r views out/pack/lwkglass/usr/share/kwin/effects/lwkviews
    # Picture in picture.
    mkdir -p out/pack/lwkglass/usr/share/kwin/scripts
    cp -r windows out/pack/lwkglass/usr/share/kwin/scripts/lwkwindows
    # Command and Tab.
    # KWin looks here first. The other place needs a plugin that Debian ships elsewhere.
    install -Dm644 switcher/WindowSwitcher.qml \
        out/pack/lwkglass/usr/share/plasma/look-and-feel/lwkswitcher/contents/windowswitcher/WindowSwitcher.qml
    # What the lock screen looks like.
    mkdir -p out/pack/lwkglass/usr/share/plasma/shells
    cp -r lock out/pack/lwkglass/usr/share/plasma/shells/org.lwkmoon.lock
    # A KWin plugin only fits the KWin it was built for.
    kwin=$(dpkg-query -W -f '${Version}' kwin-dev)
    pack lwkglass kde "kwin-wayland (= $kwin), qml6-module-qtquick, qml6-module-qtquick-window, qml6-module-qtcore, layer-shell-qt, libkscreenlocker6, plasma-desktoptheme, qt6-wayland" "Glass for KWin that bends what is behind it" glass/COPYING
fi
if [ -n "$buddy" ]; then
    (
        cd buddy
        node --test tests/*.test.js
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 buddy/target/release/lwkbuddy out/pack/lwkbuddy/usr/bin/lwkbuddy
    # His ears: whisper.cpp 1.8.2, exactly this one. It picks the fastest way for each processor.
    git init -q out/whisper
    git -C out/whisper fetch -q --depth 1 https://github.com/ggml-org/whisper.cpp 4979e04f5dcaccb36057e059bbaed8a2f5288315
    git -C out/whisper checkout -q FETCH_HEAD
    cmake -S out/whisper -B out/whisper/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON \
        -DGGML_NATIVE=OFF -DGGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=ON -DGGML_OPENMP=OFF \
        -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_SERVER=OFF -DCMAKE_BUILD_WITH_INSTALL_RPATH=ON -DCMAKE_INSTALL_RPATH='$ORIGIN' >/dev/null
    cmake --build out/whisper/build --target whisper-cli ggml-cpu 2>&1 | tail -3
    cmake --build out/whisper/build 2>&1 | tail -1
    ears=out/pack/lwkbuddy/usr/lib/lwkbuddy
    mkdir -p "$ears"
    cp out/whisper/build/bin/whisper-cli "$ears/"
    find out/whisper/build \( -name 'libwhisper.so*' -o -name 'libggml.so*' -o -name 'libggml-base.so*' -o -name 'libggml-cpu*.so' \) ! -type l -exec cp {} "$ears/" \;
    # The small brain that works without the internet: llama.cpp 1.3.0, exactly this one. It has a
    # folder of its own, because its libraries have the same names as those of his ears.
    git init -q out/llama
    git -C out/llama fetch -q --depth 1 https://github.com/ggml-org/llama.cpp f1abd29bce8675f9c57a8d970e8a520b37f87b2a
    git -C out/llama checkout -q FETCH_HEAD
    cmake -S out/llama -B out/llama/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON \
        -DGGML_NATIVE=OFF -DGGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=ON -DGGML_OPENMP=OFF \
        -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_UI=OFF \
        -DLLAMA_BUILD_WEBUI=OFF -DCMAKE_BUILD_WITH_INSTALL_RPATH=ON -DCMAKE_INSTALL_RPATH='$ORIGIN' >/dev/null
    cmake --build out/llama/build --target llama-server ggml-cpu 2>&1 | tail -3
    cmake --build out/llama/build 2>&1 | tail -1
    small=$ears/small
    mkdir -p "$small"
    cp out/llama/build/bin/llama-server "$small/"
    find out/llama/build/bin -name 'lib*.so*' ! -type l -exec cp {} "$small/" \;
    install -Dm644 out/llama/LICENSE out/pack/lwkbuddy/usr/share/doc/lwkbuddy/llama.LICENSE
    # His voice, and how he tells yours from others.
    # shellcheck disable=SC2046
    g++ -O2 -std=c++20 -Wall -Wextra buddy/voice/voice.cpp -o "$ears/lwk-voice" $(pkg-config --cflags --libs libonnxruntime)
    onnx=$(dpkg -S "$(readlink -f "$(ldd "$ears/lwk-voice" | awk '/onnxruntime/ {print $3}')")" | cut -d: -f1)
    # His quick ears: TinyASR, exactly this one, without the 40 languages that lie beside it. It needs a
    # newer Rust than Debian has, which is used for nothing else.
    git init -q out/tinyasr
    git -C out/tinyasr remote add origin https://github.com/dkaraush/tinyasr
    git -C out/tinyasr sparse-checkout set --no-cone /src/ /include/ /Cargo.toml /README.md /LICENSE
    git -C out/tinyasr fetch -q --depth 1 --filter=blob:none origin caecfc07cc1ebc5cc13337642ae7641c56455a6d
    git -C out/tinyasr checkout -q FETCH_HEAD
    fetch() { curl -fsSL --proto '=https' --retry 3 -o "$2" "$1" && echo "$3  $2" | sha256sum -c --quiet; }
    fetch https://static.rust-lang.org/rustup/archive/1.28.2/x86_64-unknown-linux-gnu/rustup-init out/rustup-init \
        20a06e644b0d9bd2fbdbfd52d42540bdde820ea7df86e92e533c073da0cdd43c
    chmod +x out/rustup-init
    (
        export RUSTUP_HOME="$PWD/out/rust" CARGO_HOME="$PWD/out/cargo" RUSTUP_INIT_SKIP_PATH_CHECK=yes
        ./out/rustup-init -q -y --no-modify-path --profile minimal --default-toolchain 1.92.0 >out/rustup.log 2>&1 || { cat out/rustup.log; exit 1; }
        cd buddy/quick
        "$CARGO_HOME/bin/cargo" test --release --locked --offline >test.log 2>&1 || { tail -40 test.log; exit 1; }
        grep "test result" test.log
        "$CARGO_HOME/bin/cargo" build --release --locked --offline 2>&1 | tail -5
    )
    install -Dm755 buddy/quick/target/release/lwk-quick "$ears/lwk-quick"
    hear=out/pack/lwkbuddy/usr/share/lwkbuddy/ears models=https://huggingface.co/TelegramMessenger/TinyASR/resolve/e536ec4abc61625b162a37275b9bdb6b23c1cc5d/models
    mkdir -p "$hear"
    fetch $models/en-ru-uk.tzf.gz out/en.gz 5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53
    fetch $models/silero_vad.onnx.gz out/voices.gz 4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13
    gunzip -c out/en.gz >"$hear/en.tzf"
    gunzip -c out/voices.gz >"$hear/voices.onnx"
    install -Dm644 out/tinyasr/LICENSE out/pack/lwkbuddy/usr/share/doc/lwkbuddy/tinyasr.LICENSE
    # Half a second of nothing has no words in it.
    { printf '\0\0\0\0\200\076\0\0'; head -c 16000 /dev/zero; } | "$ears/lwk-quick" "$hear/en.tzf" "$hear/voices.onnx" | od -c | head -2
    # The programs look for the short names.
    for lib in "$ears"/lib*.so.* "$small"/lib*.so.*; do
        name=$(objdump -p "$lib" | awk '/SONAME/ {print $2}')
        [ "$(basename "$lib")" = "$name" ] || mv "$lib" "$(dirname "$lib")/$name"
    done
    find "$ears" -type f -exec strip --strip-unneeded {} +
    install -Dm644 out/whisper/LICENSE out/pack/lwkbuddy/usr/share/doc/lwkbuddy/whisper.LICENSE
    ls -l "$ears"
    ldd "$ears/whisper-cli" | grep -v 'not found' | grep -c "$ears"
    "$ears/whisper-cli" --help 2>&1 | grep -m2 -E 'usage|audio-ctx'
    du -sh "$small"
    ! ldd "$small/llama-server" | grep 'not found'
    "$small/llama-server" --help 2>&1 | grep -m3 -E -- '--no-slots|--reasoning-budget |--jinja'
    # KWin only lets him look at the screen because this file asks for it.
    install -Dm644 buddy/data/lwkbuddy.desktop out/pack/lwkbuddy/usr/share/applications/lwkbuddy.desktop
    install -Dm644 buddy/data/lwkguide.desktop out/pack/lwkbuddy/usr/share/applications/lwkguide.desktop
    # The letters of the large lines in the welcome. Debian does not have them.
    from=https://raw.githubusercontent.com/google/fonts/f2b2c93db528b83e98aba39a5d17ca0decd5ca63/ofl/bricolagegrotesque
    curl -fsSL --proto '=https' --retry 5 -o out/bricolage.ttf "$from/BricolageGrotesque%5Bopsz%2Cwdth%2Cwght%5D.ttf"
    curl -fsSL --proto '=https' --retry 5 -o out/bricolage.txt "$from/OFL.txt"
    echo "413e7357809ddd12fd80a96a8a396de0e401638d4acd3cb3e37532f0472ac682  out/bricolage.ttf" | sha256sum -c
    install -Dm644 out/bricolage.ttf out/pack/lwkbuddy/usr/share/fonts/truetype/lwk/BricolageGrotesque.ttf
    install -Dm644 out/bricolage.txt out/pack/lwkbuddy/usr/share/doc/lwkbuddy/bricolage.LICENSE
    parts buddy lwkbuddy
    pack lwkbuddy x11 "at-spi2-core, espeak-ng, $onnx, libc6, libstdc++6, network-manager, libwebkit2gtk-4.1-0, libgtk-3-0t64, libgtk-layer-shell0, fonts-ibm-plex, fonts-noto-color-emoji, curl, foot, gstreamer1.0-plugins-good, libglib2.0-bin, lwkglass, lwkshell, pipewire-bin, unzip, wireplumber, wl-clipboard, xdg-utils" "Lwk, the buddy who lives on the desktop" LICENSE
fi
if [ -n "$monitor" ]; then
    (
        cd monitor
        node --test tests/*.test.js
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 monitor/target/release/lwkmonitor out/pack/lwkmonitor/usr/bin/lwkmonitor
    install -Dm644 monitor/data/lwkmonitor.desktop out/pack/lwkmonitor/usr/share/applications/lwkmonitor.desktop
    parts monitor lwkmonitor
    pack lwkmonitor x11 "libc6, libwebkit2gtk-4.1-0, libgtk-3-0t64, fonts-ibm-plex, xdg-utils" "The task manager of LwkOS" LICENSE
fi
if [ -n "$store" ]; then
    (
        cd store
        sh -n data/lwk-maker
        node --test tests/*.test.js
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 store/target/release/lwkstore out/pack/lwkstore/usr/bin/lwkstore
    install -Dm644 store/data/lwkstore.desktop out/pack/lwkstore/usr/share/applications/lwkstore.desktop
    install -Dm755 store/data/lwk-maker out/pack/lwkstore/usr/libexec/lwk-maker
    install -Dm644 store/data/io.github.lwkmoon.LwkStore.policy out/pack/lwkstore/usr/share/polkit-1/actions/io.github.lwkmoon.LwkStore.policy
    parts store lwkstore
    pack lwkstore x11 "libc6, libwebkit2gtk-4.1-0, libgtk-3-0t64, curl, flatpak, fonts-ibm-plex, gpg, gzip, pkexec, polkitd, xdg-utils" "The app store of LwkOS" LICENSE
fi
if [ -n "$settings" ]; then
    (
        cd settings
        for file in lwk-update lwk-news lwk-backup lwk-history lwk-charge lwk-speed lwk-sleep lwk-repair lwk-clock lwk-together lwk-apps lwk-grub-names 42_lwk_older 44_lwk_repair 06_lwk_started; do sh -n data/$file; done
        node --test tests/*.test.js
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 settings/target/release/lwksettings out/pack/lwksettings/usr/bin/lwksettings
    install -Dm644 settings/data/lwksettings.desktop out/pack/lwksettings/usr/share/applications/lwksettings.desktop
    install -Dm644 settings/data/49-lwk-time.rules out/pack/lwksettings/usr/share/polkit-1/rules.d/49-lwk-time.rules
    for file in lwk-update lwk-news lwk-backup lwk-history lwk-charge lwk-speed lwk-repair lwk-clock lwk-grub-names; do install -Dm755 settings/data/$file out/pack/lwksettings/usr/libexec/$file; done
    mkdir -p out/pack/lwksettings/usr/libexec
    cc -O2 -Wall -Wextra -Werror -shared -fPIC -o out/pack/lwksettings/usr/libexec/lwk-install-light.so settings/data/lwk-install-light.c -ldl
    install -Dm755 settings/data/lwk-together out/pack/lwksettings/usr/bin/lwk-together
    install -Dm755 settings/data/lwk-opera out/pack/lwksettings/usr/bin/lwk-opera
    install -Dm755 settings/data/lwk-apps out/pack/lwksettings/usr/bin/lwk-apps
    install -Dm755 settings/data/lwk-sleep out/pack/lwksettings/usr/lib/systemd/system-sleep/lwk-sleep
    for file in 06_lwk_started 42_lwk_older 44_lwk_repair; do install -Dm755 settings/data/$file out/pack/lwksettings/etc/grub.d/$file; done
    for file in lwk-update@.service lwk-update.service lwk-update.timer lwk-started.service lwk-history.service lwk-history.timer lwk-charge.service lwk-speed@.service lwk-repair.target lwk-repair.service lwk-clock-note.service lwk-clock.path lwk-clock.service; do install -Dm644 settings/data/$file out/pack/lwksettings/usr/lib/systemd/system/$file; done
    install -Dm644 settings/data/72-lwk-keys.rules out/pack/lwksettings/usr/lib/udev/rules.d/72-lwk-keys.rules
    for file in lwk-news.path lwk-news.service lwk-backup.service lwk-backup.timer lwk-drive.service; do install -Dm644 settings/data/$file out/pack/lwksettings/usr/lib/systemd/user/$file; done
    install -Dm644 settings/data/49-lwk-update.rules out/pack/lwksettings/usr/share/polkit-1/rules.d/49-lwk-update.rules
    parts settings lwksettings
    pack lwksettings x11 "libc6, libwebkit2gtk-4.1-0, libgtk-3-0t64, fonts-ibm-plex, libkf6config-bin, libnotify-bin, fuse3, lwkshell, pciutils, polkitd, rclone, restic, systemd, udisks2, whiptail, xdg-utils, xkb-data" "Everything in LwkOS that can be changed" LICENSE
fi
if [ -n "$get" ]; then
    (
        cd get
        node --test tests/*.test.js
        python3 -I tests/near.test.py
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 get/target/release/lwkget out/pack/lwkget/usr/bin/lwkget
    install -Dm755 get/hand/lwk_near.py out/pack/lwkget/usr/libexec/lwk-near
    install -Dm644 get/data/lwkget.desktop out/pack/lwkget/usr/share/applications/lwkget.desktop
    install -Dm644 get/data/lwkget-wake.desktop out/pack/lwkget/etc/xdg/autostart/lwkget-wake.desktop
    # The button for browsers, which LwkGet hands out.
    for file in get/data/button/*; do install -Dm644 "$file" "out/pack/lwkget/usr/share/lwkget/button/${file##*/}"; done
    parts get lwkget
    pack lwkget x11 "aria2, ffmpeg, fonts-ibm-plex, libc6, libcurl4t64, libglib2.0-bin, libgtk-3-0t64, libnotify-bin, libssl3t64, libwebkit2gtk-4.1-0, openssl, python3, quickjs, xdg-utils" "Gets files, videos, songs and torrents" LICENSE
fi
if [ -n "$turn" ]; then
    (
        cd turn
        node --test tests/*.test.js
        for file in tests/*.test.py; do python3 -I "$file"; done
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 turn/target/release/lwkturn out/pack/lwkturn/usr/bin/lwkturn
    install -Dm755 turn/hand/lwk-paper out/pack/lwkturn/usr/libexec/lwk-paper
    install -Dm755 turn/data/lwk-office out/pack/lwkturn/usr/libexec/lwk-office
    install -Dm644 turn/data/lwkturn.desktop out/pack/lwkturn/usr/share/applications/lwkturn.desktop
    install -Dm644 turn/data/lwkturn.svg out/pack/lwkturn/usr/share/icons/hicolor/scalable/apps/lwkturn.svg
    install -Dm644 turn/data/lwk-turn-watch.service out/pack/lwkturn/usr/lib/systemd/user/lwk-turn-watch.service
    parts turn lwkturn
    pack lwkturn x11 "ffmpeg, fonts-ibm-plex, imagemagick, libarchive-tools, libc6, libgtk-3-0t64, libheif-plugin-aomenc, libheif-plugin-x265, libnotify-bin, librsvg2-bin, libwebkit2gtk-4.1-0, pkexec, potrace, python3-brotli, python3-fonttools, python3-pymupdf, python3-yaml, tesseract-ocr, tesseract-ocr-eng, tesseract-ocr-urd, xdg-utils" "Turns files into other files" LICENSE
fi
if [ -n "$paper" ]; then
    (
        cd paper
        node --test tests/*.test.js
        python3 -I tests/desk.test.py
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 paper/target/release/lwkpaper out/pack/lwkpaper/usr/bin/lwkpaper
    install -Dm644 paper/hand/desk.py out/pack/lwkpaper/usr/libexec/lwkpaper/desk.py
    install -Dm644 paper/data/lwkpaper.desktop out/pack/lwkpaper/usr/share/applications/lwkpaper.desktop
    install -Dm644 paper/data/lwkpaper.svg out/pack/lwkpaper/usr/share/icons/hicolor/scalable/apps/lwkpaper.svg
    # The helper for papers comes with LwkTurn.
    parts paper lwkpaper
    pack lwkpaper x11 "cups-client, fontconfig, fonts-crosextra-caladea, fonts-crosextra-carlito, fonts-dancingscript, fonts-ibm-plex, fonts-liberation, imagemagick, libc6, libgtk-3-0t64, libwebkit2gtk-4.1-0, lwkturn, python3-pymupdf, tesseract-ocr, xdg-utils" "Reads, marks, edits, fills in and signs PDFs" LICENSE
fi
if [ -n "$play" ]; then
    (
        cd play
        node --test tests/*.test.js
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 play/target/release/lwkplay out/pack/lwkplay/usr/bin/lwkplay
    install -Dm644 play/data/lwkplay.desktop out/pack/lwkplay/usr/share/applications/lwkplay.desktop
    parts play lwkplay
    pack lwkplay x11 "fonts-ibm-plex, libc6, libgtk-3-0t64, libgtk-3-bin, libnotify-bin, libwebkit2gtk-4.1-0, xdg-utils" "All games on one shelf" LICENSE
fi
if [ -n "$vault" ]; then
    (
        cd vault
        node --test tests/*.test.js
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 vault/target/release/lwkvault out/pack/lwkvault/usr/bin/lwkvault
    install -Dm644 vault/data/lwkvault.desktop out/pack/lwkvault/usr/share/applications/lwkvault.desktop
    parts vault lwkvault
    pack lwkvault x11 "libc6, libwebkit2gtk-4.1-0, libgtk-3-0t64, fonts-ibm-plex, fonts-jetbrains-mono, keepassxc-minimal" "Your passwords and codes in one encrypted file" LICENSE
fi
if [ -n "$files" ]; then
    (
        cd files
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 files/target/release/LwkExplorer out/pack/lwkexplorer/usr/bin/lwkexplorer
    install -Dm644 files/data/lwkexplorer.desktop out/pack/lwkexplorer/usr/share/applications/lwkexplorer.desktop
    install -Dm644 files/assets/logo.svg out/pack/lwkexplorer/usr/share/icons/hicolor/scalable/apps/lwkexplorer.svg
    parts files lwkexplorer
    pack lwkexplorer x11 "libc6, libwayland-client0, libwayland-egl1, libxkbcommon0, libegl1, libgl1, ffmpegthumbnailer, fonts-ibm-plex, fonts-material-design-icons-iconfont, libarchive-tools, libglib2.0-bin, libnotify-bin, librsvg2-bin, poppler-utils, shared-mime-info, udisks2, unzip, xdg-utils" "The file explorer of LwkOS" files/LICENSE
fi
if [ -n "$ask" ]; then
    (
        cd ask
        cargo clippy --release --locked --all-targets -- -D warnings
        cargo test --release --locked
        cargo build --release --locked
    )
    install -Dm755 ask/target/release/lwkask out/pack/lwkask/usr/bin/lwkask
    install -Dm755 ask/data/lwk-android out/pack/lwkask/usr/libexec/lwk-android
    install -Dm644 ask/data/lwk-open.desktop out/pack/lwkask/usr/share/applications/lwk-open.desktop
    parts ask lwkask
    pack lwkask x11 "libc6, flatpak, libfuse2t64, libgtk-3-0t64, libgtk-layer-shell0, fonts-ibm-plex, pkexec, polkitd, unzip" "Asks for the password, and before a program from somewhere is opened" LICENSE
fi
find out/pack -type f -exec ls -l {} +
