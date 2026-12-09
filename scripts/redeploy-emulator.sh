#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
name=${FLIPPER_CONTAINER:-flipper-ps1}
core=${PS1_CORE:-"$root/build/cores/pcsx_rearmed_libretro.so"}
roms=${PS1_ROMS_DIR:-"$root/roms"}
system=${PS1_SYSTEM_DIR:-"$root/system"}

"$root/scripts/build.sh"

if ! docker image inspect flipper-os-local:latest >/dev/null 2>&1; then
    echo "Missing flipper-os-local:latest; run scripts/import-os.sh first." >&2
    exit 1
fi
for file in "$root/build/flipper-ps1-aarch64.fap.AppImage" "$core"; do
    if [[ ! -f "$file" ]]; then
        echo "Missing file: $file" >&2
        exit 1
    fi
done
for dir in "$roms" "$system"; do
    if [[ ! -d "$dir" ]]; then
        echo "Missing directory: $dir" >&2
        exit 1
    fi
done

if docker container inspect "$name" >/dev/null 2>&1; then
    running=$(docker container inspect --format '{{.State.Running}}' "$name")
    if [[ "$running" == true ]]; then
        if [[ ! -t 0 ]]; then
            echo "Container $name is running; rerun interactively to save and restart it safely." >&2
            exit 1
        fi
        printf 'Build complete. In the game, press Back and wait for the game page to reappear and save. Press Enter here to restart, or Ctrl-C to cancel: '
        IFS= read -r _
        docker stop "$name" >/dev/null
    else
        docker rm "$name" >/dev/null
    fi
fi

exec "$root/scripts/run-emulator.sh"
