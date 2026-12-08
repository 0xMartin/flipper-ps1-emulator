#!/bin/bash
set -euo pipefail
if [[ $# -gt 1 ]]; then echo "Usage: $0 [container-name]" >&2; exit 1; fi
name=${1:-${FLIPPER_CONTAINER:-flipper-ps1}}
command -v ffplay >/dev/null || { echo "Install ffplay (FFmpeg) to play audio." >&2; exit 1; }
if [[ "$(docker container inspect --format '{{.State.Running}}' "$name")" != true ]] ||
   [[ "$(docker container inspect --format '{{index .Config.Labels "org.flipper-ps1.runtime"}}' "$name")" != 1 ]]; then
    echo "Start the Flipper PS1 container $name first." >&2
    exit 1
fi
pidfile="/tmp/flipctl-run/host-audio-$$.pid"
cleanup() {
    if [[ "$(docker container inspect --format '{{.State.Running}}' "$name" 2>/dev/null)" == true ]]; then
        docker exec "$name" sh -c '
            file=$1
            if [ -f "$file" ]; then
                pid=$(cat "$file")
                case "$pid" in ""|*[!0-9]*) echo "Invalid audio PID: $file" >&2; exit 1 ;; esac
                if [ -r "/proc/$pid/comm" ] && [ "$(cat "/proc/$pid/comm")" = pw-record ]; then kill "$pid"; fi
                rm "$file"
            fi
        ' sh "$pidfile"
    fi
}
trap cleanup EXIT
echo "Playing audio on this computer; press Ctrl-C to stop."
docker exec "$name" sh -c '
    echo $$ > "$1"
    exec pw-record --target auto_null --properties "{ stream.capture.sink = true }" \
        --rate 48000 --channels 2 --format s16 --raw --latency 20ms -
' sh "$pidfile" |
    ffplay -hide_banner -loglevel warning -nodisp -autoexit \
        -probesize 32 -analyzeduration 0 -f s16le \
        -sample_rate 48000 -ch_layout stereo -i pipe:0
