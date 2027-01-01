#!/bin/sh
# Builds the ISO from the packages in out/. Runs as root inside Debian 13.
set -eu
cd "$(dirname "$0")/.."
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends live-build ca-certificates debootstrap xz-utils \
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
here=$PWD
cd "$work"
lb config
lb build
mv live-image-amd64.hybrid.iso "$here/out/lwkos-step0-amd64.iso"
cd "$here/out"
sha256sum lwkos-step0-amd64.iso > SHA256SUMS
ls -lh lwkos-step0-amd64.iso
