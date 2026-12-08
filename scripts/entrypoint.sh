#!/bin/sh
set -eu
mkdir -p "$HOME" "$XDG_RUNTIME_DIR"
pipewire &
wireplumber &
pipewire-pulse &
ready=false
for _ in $(seq 1 30); do
    if [ -S "$XDG_RUNTIME_DIR/pulse/native" ] &&
       pw-cli ls Node 2>/dev/null | grep -q 'node.name = "auto_null"'; then
        ready=true
        break
    fi
    sleep 1
done
if [ "$ready" != true ]; then
    echo "PipeWire audio sink did not become ready" >&2
    exit 1
fi
exec /usr/bin/flipctl --headless --remote 0.0.0.0:8899 \
    --assets /usr/share/flipctl/assets/remote
