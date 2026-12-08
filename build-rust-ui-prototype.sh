#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")" && pwd)"
tools="$root/build/flipctl-tools"
if [[ ! -x "$tools/appimagetool-aarch64.AppImage" || ! -f "$tools/runtime-aarch64" ]]; then
    echo "Missing AppImage tools; run ./build-flipctl-app.sh first." >&2
    exit 1
fi
mkdir -p "$root/build/rust-cargo" "$root/build/rust-ui"
docker build --platform linux/arm64 -t flipper-ps1-rust-build:local \
    -f "$root/rust/flipctl-ui/Dockerfile" "$root/rust/flipctl-ui"
docker run --rm --platform linux/arm64 \
    --mount "type=bind,src=$root,dst=/src" \
    --tmpfs /tmp:rw,exec,nosuid,nodev,size=1g \
    -e CARGO_HOME=/src/build/rust-cargo -e CARGO_TARGET_DIR=/src/build/rust-ui \
    -w /src/rust/flipctl-ui flipper-ps1-rust-build:local \
    sh -ec '
        cargo test --locked --release
        cargo build --locked --release
        stage=/src/build/flipctl-ui-prototype-appdir
        mkdir -p "$stage"
        cp AppRun app.toml "$stage/"
        cp /src/packaging/flipctl/ps1.desktop /src/packaging/flipctl/ps1.svg "$stage/"
        cp /src/build/rust-ui/release/flipctl-ps1-ui-prototype "$stage/"
        chmod +x "$stage/AppRun" "$stage/flipctl-ps1-ui-prototype"
        ARCH=aarch64 APPIMAGE_EXTRACT_AND_RUN=1 /src/build/flipctl-tools/appimagetool-aarch64.AppImage -n \
            --runtime-file /src/build/flipctl-tools/runtime-aarch64 \
            "$stage" /tmp/ps1-ui-prototype-aarch64.fap.AppImage
        cp /tmp/ps1-ui-prototype-aarch64.fap.AppImage /src/build/
    '
echo "Built $root/build/ps1-ui-prototype-aarch64.fap.AppImage"
