#!/usr/bin/env python3
"""Build the app and optionally run a managed FlipCTL preview."""

import argparse
import os
from pathlib import Path
import select
import shutil
import signal
import subprocess
import sys
import time
import uuid
import workflow

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS = ROOT / "scripts"
try:
    CONFIG = workflow.load_config()
except (OSError, KeyError, TypeError, ValueError) as error:
    raise SystemExit(f"Invalid {workflow.CONFIG_PATH}: {error}")
APP = CONFIG["app"]["name"]
DEFAULT_PORT = str(CONFIG["emulator"]["port"])

COLOR = sys.stdout.isatty() and "NO_COLOR" not in os.environ


def log(level, message):
    colors = {"INFO": "36", "OK": "32", "WARN": "33", "ERROR": "31"}
    label = f"[{level}]"
    if COLOR:
        label = f"\033[{colors[level]}m{label}\033[0m"
    print(f"{label} {message}", flush=True)


def run(args, **kwargs):
    kwargs.setdefault("check", True)
    return subprocess.run([str(arg) for arg in args], **kwargs)


def output(args):
    return subprocess.run(
        [str(arg) for arg in args], text=True, stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL, check=False,
    )


def confirm(message):
    if not sys.stdin.isatty():
        raise RuntimeError(f"{message} Confirmation requires an interactive terminal.")
    return input(f"{message} [y/N] ").strip().lower() in ("y", "yes")


def require_tool(name, formula=None, cask=False):
    if shutil.which(name):
        return True
    log("WARN", f"Missing required tool: {name}.")
    if sys.platform != "darwin" or not formula or not shutil.which("brew"):
        return False
    if not confirm(f"Install {formula} with Homebrew?"):
        return False
    args = ["brew", "install"]
    if cask:
        args.append("--cask")
    run(args + [formula])
    return bool(shutil.which(name))


def ensure_docker():
    if not shutil.which("docker"):
        installed_app = sys.platform == "darwin" and Path("/Applications/Docker.app").is_dir()
        if not installed_app and not require_tool("docker", "docker", cask=True):
            installed_app = sys.platform == "darwin" and Path("/Applications/Docker.app").is_dir()
            if not installed_app:
                raise RuntimeError("Docker is required. Install Docker Desktop and try again.")
    if shutil.which("docker") and output(["docker", "info"]).returncode == 0:
        return
    if sys.platform != "darwin":
        raise RuntimeError("Docker is not running. Start the Docker daemon and try again.")
    log("INFO", "Starting Docker Desktop...")
    run(["open", "-a", "Docker"])
    deadline = time.monotonic() + 120
    while time.monotonic() < deadline:
        if shutil.which("docker") and output(["docker", "info"]).returncode == 0:
            log("OK", "Docker is ready.")
            return
        time.sleep(2)
    raise RuntimeError("Docker Desktop did not become ready within 120 seconds.")


def ensure_os():
    if workflow.image_ready(CONFIG):
        return
    legacy = workflow.legacy_image()
    if legacy:
        log("WARN", f"Found {workflow.LEGACY_IMAGE} ({legacy[:19]}), but its OS release cannot be verified.")
        log("WARN", f"Configured release: {CONFIG['os']['url']}")
        if confirm("Use this existing image for the configured release without verification?"):
            workflow.adopt_legacy_image(CONFIG, legacy)
            log("OK", "Existing image selected; no OS download or import was needed.")
            return
    log("WARN", "The Flipper OS import downloads a large disk image and uses a privileged, read-only helper container.")
    if not confirm("Import Flipper OS?"):
        raise RuntimeError("Flipper OS import declined.")
    if not require_tool("zstd", "zstd"):
        raise RuntimeError("zstd is required to import Flipper OS.")
    run([sys.executable, SCRIPTS / "workflow.py", "import-os"])


class Preview:
    def __init__(self):
        self.name = os.environ.get("FLIPPER_CONTAINER", APP)
        self.port = os.environ.get("FLIPPER_PORT", DEFAULT_PORT)
        self.session = uuid.uuid4().hex
        self.env = os.environ.copy()
        self.env.update(FLIPPER_CONTAINER=self.name, FLIPPER_PORT=self.port,
                        FLIPPER_SESSION_ID=self.session)
        self.appimage = ROOT / "build" / f"{APP}-aarch64.fap.AppImage"
        self.audio_record = None
        self.audio_player = None
        self.audio_pidfile = f"/tmp/flipctl-run/host-audio-{self.session}.pid"
        self.audio_warned = False
        self.started = False

    def owns_container(self):
        if not shutil.which("docker"):
            return False
        result = output(["docker", "inspect", "--format",
                         '{{index .Config.Labels "org.flipper-workflow.session"}}',
                         self.name])
        return result.returncode == 0 and result.stdout.strip() == self.session

    def running(self):
        result = output(["docker", "inspect", "--format", "{{.State.Running}}", self.name])
        return result.returncode == 0 and result.stdout.strip() == "true"

    def ensure_available(self):
        if output(["docker", "container", "inspect", self.name]).returncode == 0:
            raise RuntimeError(
                f"Container {self.name} already exists; it will not be modified. "
                "Stop it yourself or choose another FLIPPER_CONTAINER and FLIPPER_PORT."
            )

    def build(self):
        log("INFO", f"Building and testing {APP}...")
        run([sys.executable, SCRIPTS / "workflow.py", "build"])
        log("OK", f"Built {self.appimage}")

    def start(self):
        self.ensure_available()
        ensure_os()
        log("INFO", "Starting FlipCTL and deploying the app...")
        run([sys.executable, SCRIPTS / "workflow.py", "run"], env=self.env)
        if not self.owns_container() or not self.running():
            raise RuntimeError("Preview container did not start or is not owned by this session.")
        self.started = True
        log("OK", f"Preview: http://localhost:{self.port}/ (container: {self.name})")
        self.start_audio()

    def start_audio(self):
        try:
            available = require_tool("ffplay", "ffmpeg")
        except (RuntimeError, subprocess.CalledProcessError, OSError) as error:
            log("WARN", f"Could not prepare audio: {error}")
            available = False
        if not available:
            log("WARN", "ffplay unavailable; continuing without host audio.")
            return
        recorder = [
            "docker", "exec", self.name, "sh", "-ec",
            'echo $$ > "$1"; exec pw-record --target auto_null '
            '--properties "{ stream.capture.sink = true }" --rate 48000 '
            '--channels 2 --format s16 --raw --latency 20ms -',
            "sh", self.audio_pidfile,
        ]
        player = [
            "ffplay", "-hide_banner", "-loglevel", "warning", "-nodisp",
            "-autoexit", "-probesize", "32", "-analyzeduration", "0",
            "-f", "s16le", "-sample_rate", "48000", "-ch_layout", "stereo",
            "-i", "pipe:0",
        ]
        try:
            self.audio_record = subprocess.Popen(recorder, stdout=subprocess.PIPE,
                                                  start_new_session=True)
            self.audio_player = subprocess.Popen(player, stdin=self.audio_record.stdout,
                                                  start_new_session=True)
            self.audio_record.stdout.close()
            time.sleep(1)
            if self.audio_record.poll() is not None or self.audio_player.poll() is not None:
                raise RuntimeError("The audio recorder or player exited during startup.")
            log("OK", "Host audio connected.")
        except (OSError, RuntimeError) as error:
            log("WARN", f"Audio unavailable: {error}")
            self.stop_audio()

    def stop_audio(self):
        if self.owns_container() and self.running():
            result = subprocess.run([
                "docker", "exec", self.name, "sh", "-ec",
                'file=$1; if [ -f "$file" ]; then '
                'pid=$(cat "$file"); case "$pid" in ""|*[!0-9]*) exit 1;; esac; '
                'if [ -r "/proc/$pid/comm" ] && [ "$(cat "/proc/$pid/comm")" = pw-record ]; '
                'then kill "$pid"; fi; rm "$file"; fi',
                "sh", self.audio_pidfile,
            ], check=False)
            if result.returncode:
                log("WARN", "Could not stop the container audio recorder cleanly.")
        for process in (self.audio_player, self.audio_record):
            if process is not None and process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
        self.audio_player = None
        self.audio_record = None

    def reload(self):
        if not self.owns_container() or not self.running():
            raise RuntimeError("The owned preview container is not running.")
        log("WARN", "Reload will terminate the running app; unsaved progress may be lost.")
        self.build()
        target = f"/home/user/Apps/Games/{APP}.fap.AppImage"
        pending = f"{target}.{self.session}.new"
        try:
            with self.appimage.open("rb") as source:
                run(["docker", "exec", "-i", self.name, "sh", "-ec",
                     'umask 077; cat > "$1"; chmod 755 "$1"', "sh", pending], stdin=source)
            run(["docker", "exec", self.name, "sh", "-ec",
                 'pids=$(pidof "$1" || true); for pid in $pids; do kill "$pid"; done; '
                 'for i in $(seq 1 50); do '
                 'if ! pidof "$1" >/dev/null; then exit 0; fi; sleep 0.1; done; '
                 'echo "App did not stop" >&2; exit 1', "sh", APP])
            run(["docker", "exec", self.name, "mv", "-f", pending, target])
            run(["docker", "exec", self.name, "sh", "-ec",
                 'bus=$(tr "\\000" "\\n" < /proc/$(pidof flipctl)/environ '
                 '| grep "^DBUS_SESSION_BUS_ADDRESS="); '
                 'exec env "$bus" flipctl open "$1"', "sh", target])
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                if output(["docker", "exec", self.name, "pidof", APP]).returncode == 0:
                    log("OK", "Reloaded app without restarting the container.")
                    return
                time.sleep(0.5)
            raise RuntimeError("Reloaded app did not start; inspect container logs.")
        finally:
            if self.owns_container() and self.running():
                result = subprocess.run(["docker", "exec", self.name, "rm", "-f", pending], check=False)
                if result.returncode:
                    log("WARN", f"Could not remove temporary file {pending}.")

    def loop(self):
        log("INFO", "Commands: reload, logs, status, help, quit (or Ctrl+C).")
        stdin_open = True
        while True:
            if not self.owns_container() or not self.running():
                raise RuntimeError("Preview container stopped unexpectedly.")
            if not self.audio_warned and self.audio_record is not None:
                if self.audio_record.poll() is not None or self.audio_player.poll() is not None:
                    log("WARN", "Audio stopped; continuing without sound.")
                    self.stop_audio()
                    self.audio_warned = True
            ready, _, _ = select.select([sys.stdin] if stdin_open else [], [], [], 1)
            if not ready:
                continue
            line = sys.stdin.readline()
            if not line:
                stdin_open = False
                continue
            command = line.strip().lower()
            if command in ("quit", "exit", "q"):
                return
            if command == "reload":
                try:
                    self.reload()
                except (RuntimeError, subprocess.CalledProcessError, OSError) as error:
                    log("ERROR", f"Reload failed: {error}")
            elif command == "logs":
                run(["docker", "logs", "--tail", "100", self.name], check=False)
            elif command == "status":
                log("INFO", f"Running: {self.name} at http://localhost:{self.port}/")
            elif command == "help":
                log("INFO", "Commands: reload, logs, status, help, quit.")
            elif command:
                log("WARN", f"Unknown command: {command}")

    def close(self):
        self.stop_audio()
        if self.owns_container():
            log("INFO", f"Stopping owned container {self.name}...")
            result = subprocess.run(["docker", "stop", self.name], check=False)
            if result.returncode:
                log("WARN", f"Could not stop {self.name}; inspect it manually.")
        elif self.started:
            log("WARN", f"Cannot confirm ownership of {self.name}; if it is still running, stop it manually.")


def main():
    parser = argparse.ArgumentParser(description="Build the app or build and run a managed FlipCTL preview.")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--build", action="store_true", help="only build the app (default)")
    mode.add_argument("--emulator", action="store_true", help="build, start the preview and keep running")
    args = parser.parse_args()
    preview = Preview()

    def interrupt(_signum, _frame):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, interrupt)
    if hasattr(signal, "SIGHUP"):
        signal.signal(signal.SIGHUP, interrupt)
    try:
        ensure_docker()
        if not require_tool("curl"):
            raise RuntimeError("curl is required.")
        if args.emulator:
            preview.ensure_available()
        preview.build()
        if args.emulator:
            preview.start()
            preview.loop()
    except KeyboardInterrupt:
        log("INFO", "Interrupted.")
        return 130
    except (RuntimeError, subprocess.CalledProcessError, OSError) as error:
        log("ERROR", str(error))
        return 1
    finally:
        if args.emulator:
            preview.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
