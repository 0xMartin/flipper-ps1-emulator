#!/bin/bash
set -euo pipefail

if [[ $# != 2 ]]; then
    echo "Usage: $0 F1EMULATOR_DIR PS1_DATA_DIR" >&2
    exit 1
fi

root="$(cd "$(dirname "$0")" && pwd)"
f1="$(cd "$1" && pwd)"
data="$(cd "$2" && pwd)"
app="$root/build/ps1-ui-prototype-aarch64.fap.AppImage"
saves="$root/saves/rust-preview"
name=f1-rust-ps1-preview

for file in "$app" "$f1/runtime/entrypoint.sh" \
    "$data/cores/pcsx_rearmed_libretro.so"; do
    if [[ ! -f "$file" ]]; then
        echo "Missing file: $file" >&2
        exit 1
    fi
done
for directory in "$data/system" "$data/roms"; do
    if [[ ! -d "$directory" ]]; then
        echo "Missing directory: $directory" >&2
        exit 1
    fi
done
if ! find "$data/roms" -type f \( -iname '*.cue' -o -iname '*.chd' \
    -o -iname '*.pbp' -o -iname '*.iso' \) -print -quit | grep -q .; then
    echo "No supported PlayStation images found in: $data/roms" >&2
    exit 1
fi
if docker container inspect "$name" >/dev/null 2>&1; then
    echo "Container $name already exists; refusing to replace it." >&2
    exit 1
fi
mkdir -p "$saves"

docker run -d --rm --name "$name" \
    --label org.f1emulator.runtime=3 \
    --read-only --user 1000:1000 --cap-drop ALL --security-opt no-new-privileges \
    --tmpfs /tmp:rw,exec,nosuid,nodev,mode=1777,size=512m \
    --tmpfs /run:rw,nosuid,nodev,mode=755,size=16m \
    --tmpfs /home/user:rw,exec,nosuid,nodev,uid=1000,gid=1000,mode=755,size=64m \
    --mount "type=bind,src=$app,dst=/opt/ps1-ui-prototype.fap.AppImage,readonly" \
    --mount "type=bind,src=$f1/runtime/entrypoint.sh,dst=/opt/f1emulator-entrypoint.sh,readonly" \
    --mount "type=bind,src=$data/cores,dst=/inputs/cores,readonly" \
    --mount "type=bind,src=$data/roms,dst=/inputs/roms,readonly" \
    --mount "type=bind,src=$data/system,dst=/inputs/system,readonly" \
    --mount "type=bind,src=$saves,dst=/saves" \
    -e HOME=/home/user -e XDG_RUNTIME_DIR=/tmp/flipctl-run \
    -e PULSE_SERVER=unix:/tmp/flipctl-run/pulse/native \
    -e APPIMAGE_EXTRACT_AND_RUN=1 -e PS1_EXPERIMENTAL_PREVIEW=1 \
    -e PS1_CORE=/inputs/cores/pcsx_rearmed_libretro.so \
    -e PS1_ROMS_DIR=/inputs/roms \
    -e PS1_SYSTEM_DIR=/inputs/system -e PS1_SAVE_DIR=/saves \
    -p 127.0.0.1:18899:8899 flipper-os-local:latest /bin/sh -c '
        mkdir -p "$HOME/Apps/Games" "$XDG_RUNTIME_DIR"
        cp /opt/ps1-ui-prototype.fap.AppImage "$HOME/Apps/Games/ps1-ui-prototype.fap.AppImage"
        exec dbus-run-session -- /bin/sh /opt/f1emulator-entrypoint.sh
    ' >/dev/null

for ((i = 0; i < 30; i++)); do
    if curl --silent --fail --max-time 2 http://127.0.0.1:18899/ >/dev/null; then
        if docker exec "$name" sh -c '
            bus=$(tr "\000" "\n" < /proc/$(pidof flipctl)/environ | grep "^DBUS_SESSION_BUS_ADDRESS=")
            exec env "$bus" flipctl open /home/user/Apps/Games/ps1-ui-prototype.fap.AppImage
        '; then
            echo "Rust preview: http://localhost:18899/ (saves: $saves)"
            exit 0
        fi
        break
    fi
    if [[ "$(docker container inspect --format '{{.State.Running}}' "$name" 2>/dev/null)" != "true" ]]; then
        break
    fi
    sleep 1
done

echo "Rust preview failed to start; container logs follow:" >&2
docker logs "$name" >&2 || true
docker stop "$name" >/dev/null 2>&1 || true
exit 1
