#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")" && pwd)"
tools="$root/build/flipctl-tools"
mkdir -p "$tools"

fetch() {
    local name=$1 url=$2 sha=$3
    if [[ ! -f "$tools/$name" ]] || ! echo "$sha  $tools/$name" | shasum -a 256 -c --status; then
        curl -fL --retry 3 -o "$tools/$name.part" "$url"
        echo "$sha  $tools/$name.part" | shasum -a 256 -c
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

docker build -t flipper-ps1-build:local -f "$root/packaging/flipctl/Dockerfile" "$root/packaging/flipctl"
docker run --rm --platform linux/arm64 --mount "type=bind,src=$root,dst=/src" \
    --tmpfs /tmp:rw,exec,nosuid,nodev,size=1g -w /src flipper-ps1-build:local bash -c '
        set -euo pipefail
        cmake -S . -B build/linux-arm64 -G Ninja -DCMAKE_BUILD_TYPE=Release
        cmake --build build/linux-arm64 --parallel
        ctest --test-dir build/linux-arm64 --output-on-failure
        stage=build/flipctl-appdir
        mkdir -p "$stage"
        cp packaging/flipctl/AppRun packaging/flipctl/app.toml packaging/flipctl/ps1.desktop packaging/flipctl/ps1.svg "$stage/"
        cp build/linux-arm64/flipperone-ps1-emulator "$stage/"
        chmod +x "$stage/AppRun" "$stage/flipperone-ps1-emulator"
        ARCH=aarch64 APPIMAGE_EXTRACT_AND_RUN=1 build/flipctl-tools/appimagetool-aarch64.AppImage -n \
            --runtime-file build/flipctl-tools/runtime-aarch64 \
            "$stage" /tmp/ps1-aarch64.fap.AppImage
        cp /tmp/ps1-aarch64.fap.AppImage build/ps1-aarch64.fap.AppImage
    '
echo "Built $root/build/ps1-aarch64.fap.AppImage"
