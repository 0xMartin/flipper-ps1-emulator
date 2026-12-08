#!/bin/bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
archive="$root/build/debian-512-sige5-2515.img.zst"
image="$root/build/debian-512-sige5-2515.img"
sha=337737f7ab6d6898a77e88f7d52ee0843c2f4708743d6287afbecaf4f5b9369f

if docker image inspect flipper-os-local:latest >/dev/null 2>&1; then
    echo "flipper-os-local:latest already exists; refusing to replace it." >&2
    exit 1
fi
command -v zstd >/dev/null || { echo "Install zstd before importing the image." >&2; exit 1; }
mkdir -p "$root/build"
if [[ ! -f "$archive" ]]; then
    curl -fL --retry 3 -o "$archive.part" https://dl-linux-images.flipp.dev/full-img/2515/debian-512-sige5-2515.img.zst
    mv "$archive.part" "$archive"
fi
if command -v sha256sum >/dev/null; then actual=$(sha256sum "$archive"); else actual=$(shasum -a 256 "$archive"); fi
[[ "${actual%% *}" == "$sha" ]] || { echo "Flipper OS archive checksum mismatch: $archive" >&2; exit 1; }
if [[ -e "$image" ]]; then
    echo "Refusing to overwrite existing image: $image" >&2
    exit 1
fi
zstd -d "$archive" -o "$image"
echo "Importing official image using a privileged, read-only helper container." >&2
docker run --rm --privileged --mount "type=bind,src=$image,dst=/image.img,readonly" debian:bookworm-slim bash -c '
    set -euo pipefail
    loop=$(losetup --find --show --read-only --offset 67108864 /image.img)
    cleanup() {
        status=$?
        trap - EXIT
        if mountpoint -q /mnt/root; then umount /mnt/root || status=1; fi
        losetup -d "$loop" || status=1
        exit "$status"
    }
    trap cleanup EXIT
    mkdir -p /mnt/root
    mount -t btrfs -o ro,nologreplay,subvolid=5 "$loop" /mnt/root
    test -f /mnt/root/@Minimal/usr/bin/flipctl
    tar --numeric-owner --xattrs --acls -C /mnt/root/@Minimal -cf - .
' | docker import - flipper-os-local:latest
