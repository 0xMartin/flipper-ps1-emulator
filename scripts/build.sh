#!/bin/bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
tools="$root/build/flipctl-tools"
mkdir -p "$tools" "$root/build/rust-cargo" "$root/build/rust-ui"

checksum() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}
fetch() {
    local name=$1 url=$2 sha=$3
    if [[ ! -f "$tools/$name" || "$(checksum "$tools/$name")" != "$sha" ]]; then
        curl -fL --retry 3 -o "$tools/$name.part" "$url"
        [[ "$(checksum "$tools/$name.part")" == "$sha" ]] || { echo "Checksum mismatch: $name" >&2; exit 1; }
        mv "$tools/$name.part" "$tools/$name"
    fi
}
fetch appimagetool-aarch64.AppImage \
    https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-aarch64.AppImage \
    f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
fetch runtime-aarch64 \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-aarch64 \
    00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
chmod +x "$tools/appimagetool-aarch64.AppImage"

docker build --platform linux/arm64 -t flipper-ps1-rust-build:local -f "$root/scripts/Dockerfile" "$root/scripts"
docker run --rm --platform linux/arm64 \
    --mount "type=bind,src=$root,dst=/src" \
    --tmpfs /tmp:rw,exec,nosuid,nodev,size=1g \
    -e CARGO_HOME=/src/build/rust-cargo -e CARGO_TARGET_DIR=/src/build/rust-ui \
    -w /src flipper-ps1-rust-build:local sh -ec '
        cargo test --locked --release
        cargo build --locked --release
        stage=/src/build/flipper-ps1-appdir
        mkdir -p "$stage"
        cp packaging/flipctl/AppRun packaging/flipctl/app.toml \
            packaging/flipctl/ps1.desktop packaging/flipctl/ps1.svg \
            packaging/flipctl/ps1.png "$stage/"
        cp build/rust-ui/release/flipper-ps1 "$stage/"
        chmod +x "$stage/AppRun" "$stage/flipper-ps1"
        ARCH=aarch64 APPIMAGE_EXTRACT_AND_RUN=1 build/flipctl-tools/appimagetool-aarch64.AppImage -n \
            --runtime-file build/flipctl-tools/runtime-aarch64 \
            "$stage" /tmp/flipper-ps1-aarch64.fap.AppImage
        cp /tmp/flipper-ps1-aarch64.fap.AppImage build/flipper-ps1-aarch64.fap.AppImage
    '
echo "Built $root/build/flipper-ps1-aarch64.fap.AppImage"
