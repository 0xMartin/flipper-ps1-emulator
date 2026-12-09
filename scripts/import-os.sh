#!/bin/bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
archive="$root/build/debian-512-sige5-2515.img.zst"
image="$root/build/debian-512-sige5-2515.img"
sha=337737f7ab6d6898a77e88f7d52ee0843c2f4708743d6287afbecaf4f5b9369f
image_sha=d2ad7e593dbf6c5cf96cdb1ab36f3e8c5ce914d682231a0e9259a6f4ba507210
tag=flipper-os-local:latest

if ! docker info >/dev/null 2>&1; then
    echo "Docker is not available; start Docker and try again." >&2
    exit 1
fi
if docker image inspect "$tag" >/dev/null 2>&1; then
    echo "$tag already exists; nothing to import."
    exit 0
fi

checksum() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}
mkdir -p "$root/build"
if [[ -e "$image" ]]; then
    echo "Checking existing disk image; this may take a few minutes..."
    if [[ ! -f "$image" || "$(checksum "$image")" != "$image_sha" ]]; then
        echo "Existing disk image is incomplete or does not match build 2515: $image" >&2
        echo "Move it aside and rerun this script to decompress a verified image." >&2
        exit 1
    fi
    echo "Reusing verified disk image."
else
    command -v zstd >/dev/null || { echo "Install zstd before importing the image." >&2; exit 1; }
    if [[ ! -f "$archive" ]]; then
        curl -fL --retry 3 -o "$archive.part" https://dl-linux-images.flipp.dev/full-img/2515/debian-512-sige5-2515.img.zst
        mv "$archive.part" "$archive"
    fi
    echo "Checking downloaded archive..."
    [[ "$(checksum "$archive")" == "$sha" ]] || { echo "Flipper OS archive checksum mismatch: $archive" >&2; exit 1; }
    temp_image=$(mktemp "$root/build/.flipper-os-image.XXXXXX")
    trap 'rm -f "$temp_image"' EXIT
    zstd -d -f "$archive" -o "$temp_image"
    [[ "$(checksum "$temp_image")" == "$image_sha" ]] || { echo "Decompressed disk image checksum mismatch." >&2; exit 1; }
    if [[ -e "$image" ]]; then
        echo "Disk image appeared during decompression; refusing to overwrite: $image" >&2
        exit 1
    fi
    mv "$temp_image" "$image"
    trap - EXIT
fi

echo "Importing using a privileged, read-only helper; this can take several minutes." >&2
if ! image_id=$(docker run --rm --privileged --mount "type=bind,src=$image,dst=/image.img,readonly" debian:bookworm-slim bash -c '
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
    echo "Copying root filesystem (progress reported approximately every 500 MiB)..." >&2
    tar --checkpoint=50000 --checkpoint-action=echo --numeric-owner --xattrs --acls -C /mnt/root/@Minimal -cf - .
    echo "Filesystem copied; waiting for Docker to finish importing..." >&2
' | docker import --platform linux/arm64 -); then
    echo "Import failed; rerun this script to reuse the verified disk image." >&2
    exit 1
fi
if docker image inspect "$tag" >/dev/null 2>&1; then
    echo "$tag appeared during import; refusing to replace it. Imported image: $image_id" >&2
    exit 1
fi
docker tag "$image_id" "$tag"
echo "Imported $tag"
