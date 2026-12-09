#!/bin/bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
name=${FLIPPER_CONTAINER:-flipper-ps1}
port=${FLIPPER_PORT:-18899}
core=${PS1_CORE:-"$root/build/cores/pcsx_rearmed_libretro.so"}
roms=${PS1_ROMS_DIR:-"$root/roms"}
system=${PS1_SYSTEM_DIR:-"$root/system"}
saves=${PS1_SAVE_DIR:-"$root/saves/flipper-ps1"}
app="$root/build/flipper-ps1-aarch64.fap.AppImage"
mode=${1:---deploy}
if [[ $# -gt 1 || ( "$mode" != --deploy && "$mode" != --ui-only ) ]]; then
    echo "Usage: $0 [--deploy|--ui-only]" >&2
    exit 1
fi
if ! docker image inspect flipper-os-local:latest >/dev/null 2>&1; then
    echo "Missing flipper-os-local:latest; run scripts/import-os.sh first." >&2
    exit 1
fi
if docker container inspect "$name" >/dev/null 2>&1; then
    echo "Container $name already exists; save and close the game before stopping it manually." >&2
    exit 1
fi
args=()
if [[ "$mode" == --deploy ]]; then
    for file in "$app" "$core"; do [[ -f "$file" ]] || { echo "Missing file: $file" >&2; exit 1; }; done
    for dir in "$roms" "$system"; do [[ -d "$dir" ]] || { echo "Missing directory: $dir" >&2; exit 1; }; done
    mkdir -p "$saves"
    args+=(--mount "type=bind,src=$app,dst=/opt/flipper-ps1.fap.AppImage,readonly"
        --mount "type=bind,src=$core,dst=/inputs/core.so,readonly"
        --mount "type=bind,src=$roms,dst=/inputs/roms,readonly"
        --mount "type=bind,src=$system,dst=/inputs/system,readonly"
        --mount "type=bind,src=$saves,dst=/saves"
        -e PS1_CORE=/inputs/core.so -e PS1_ROMS_DIR=/inputs/roms
        -e PS1_SYSTEM_DIR=/inputs/system -e PS1_SAVE_DIR=/saves)
fi
docker run -d --rm --name "$name" --label org.flipper-ps1.runtime=1 \
    --label "org.flipper-workflow.session=${FLIPPER_SESSION_ID:-}" \
    --read-only --user 1000:1000 --cap-drop ALL --security-opt no-new-privileges \
    --tmpfs /tmp:rw,exec,nosuid,nodev,mode=1777,size=512m \
    --tmpfs /run:rw,nosuid,nodev,mode=755,size=16m \
    --tmpfs /home/user:rw,exec,nosuid,nodev,uid=1000,gid=1000,mode=755,size=64m \
    --mount "type=bind,src=$root/scripts/entrypoint.sh,dst=/opt/entrypoint.sh,readonly" \
    "${args[@]}" -e HOME=/home/user -e XDG_RUNTIME_DIR=/tmp/flipctl-run \
    -e PULSE_SERVER=unix:/tmp/flipctl-run/pulse/native -e APPIMAGE_EXTRACT_AND_RUN=1 \
    -p "127.0.0.1:$port:8899" flipper-os-local:latest /bin/sh -c '
        mkdir -p "$HOME/Apps/Games" "$XDG_RUNTIME_DIR"
        if [ -f /opt/flipper-ps1.fap.AppImage ]; then
            cp /opt/flipper-ps1.fap.AppImage "$HOME/Apps/Games/flipper-ps1.fap.AppImage"
        fi
        exec dbus-run-session -- /bin/sh /opt/entrypoint.sh
    ' >/dev/null
for ((i = 0; i < 30; i++)); do
    if curl --silent --fail --max-time 2 "http://127.0.0.1:$port/" >/dev/null; then
        if [[ "$mode" == --deploy ]]; then
            docker exec "$name" sh -ec '
                bus=$(tr "\000" "\n" < /proc/$(pidof flipctl)/environ | grep "^DBUS_SESSION_BUS_ADDRESS=")
                exec env "$bus" flipctl open /home/user/Apps/Games/flipper-ps1.fap.AppImage
            '
        fi
        echo "FlipCTL: http://localhost:$port/ (container: $name)"
        exit 0
    fi
    if [[ "$(docker container inspect --format '{{.State.Running}}' "$name" 2>/dev/null)" != true ]]; then break; fi
    sleep 1
done
echo "FlipCTL did not become ready; inspect with: docker logs $name" >&2
exit 1
