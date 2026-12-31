#!/bin/sh
# Builds LwkShell and LwkGlass, and packs them as .deb files into out/.
# Runs inside Debian 13.
set -eu
cd "$(dirname "$0")/.."
export DEBIAN_FRONTEND=noninteractive
version=$(sed -n 's/^version = "\(.*\)"/\1/p' shell/Cargo.toml | head -1)
mkdir -p out

if [ "${1:-}" = --deps ]; then
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends \
        build-essential ca-certificates cargo clang cmake extra-cmake-modules fonts-ibm-plex \
        kwin-dev libdrm-dev libepoxy-dev libkdecorations3-dev libkf6config-dev libkf6coreaddons-dev \
        libkf6windowsystem-dev libwayland-dev libxkbcommon-dev ninja-build pkg-config \
        qt6-base-dev qt6-base-private-dev rust-clippy rustc >/dev/null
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
rm -rf out/pack

(
    cd shell
    cargo clippy --release --locked -- -D warnings
    cargo test --release --locked
    cargo build --release --locked
)
install -Dm755 shell/target/release/lwkshell out/pack/lwkshell/usr/bin/lwkshell
ln -s lwkshell out/pack/lwkshell/usr/bin/lwk
pack lwkshell x11 "libc6, dbus-bin, libkf6config-bin, fonts-ibm-plex" "The desktop of LwkOS" LICENSE

cmake -S glass -B glass/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
cmake --build glass/build
DESTDIR="$PWD/out/pack/lwkglass" cmake --install glass/build
# A KWin plugin only fits the KWin it was built for.
kwin=$(dpkg-query -W -f '${Version}' kwin-dev)
pack lwkglass kde "kwin-wayland (= $kwin)" "Glass for KWin that bends what is behind it" glass/COPYING
find out/pack -name '*.so' -exec ls -l {} +
