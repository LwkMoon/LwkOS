#!/bin/sh
# Builds the ISO from the packages in out/. Runs as root inside Debian 13.
set -eu
cd "$(dirname "$0")/.."
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends live-build ca-certificates curl debootstrap xz-utils \
    squashfs-tools xorriso mtools dosfstools isolinux syslinux-common cpio librsvg2-bin >/dev/null

work=/tmp/lwkos
rm -rf "$work"
cp -r iso "$work"
mkdir -p "$work/config/packages.chroot"
cp out/*.deb "$work/config/packages.chroot/"
chmod +x "$work"/auto/* "$work"/config/hooks/normal/* "$work"/config/includes.chroot/usr/bin/*
# The start menu of the stick: live-build's own, with ours on top.
cp -a /usr/share/live/build/bootloaders "$work/config/bootloaders"
cp -r iso/boot/* "$work/config/bootloaders/"
rm -rf "$work/boot"
# The store opens with a list of apps that is here already, and with the pictures of its first pages.
shelf="$work/config/includes.chroot/usr/share/lwkos/store"
from=https://dl.flathub.org/repo/appstream/x86_64
mkdir -p "$shelf/icons"
curl -fsSLR --proto '=https' --retry 5 -o "$shelf/appstream.xml.gz" $from/appstream.xml.gz
gzip -t "$shelf/appstream.xml.gz"
for id in $(grep -oE "'[A-Za-z][A-Za-z0-9_-]*(\.[A-Za-z0-9_-]+){2,}'" store/ui/lists.js | tr -d "'" | grep -v '^lwk\.' | sort -u); do
    curl -fsSL --proto '=https' --retry 3 -o "$shelf/icons/$id.png" "$from/icons/128x128/$id.png" ||
        curl -fsSL --proto '=https' --retry 3 -o "$shelf/icons/$id.png" "$from/icons/64x64/$id.png" || echo "no picture of $id"
done
ls "$shelf/icons" | wc -l
here=$PWD
cd "$work"
lb config
lb build
mv live-image-amd64.hybrid.iso "$here/out/lwkos-step0-amd64.iso"
cd "$here/out"
sha256sum lwkos-step0-amd64.iso > SHA256SUMS
ls -lh lwkos-step0-amd64.iso
