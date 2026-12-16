#!/usr/bin/env python3
"""Shared build and preview operations configured by Flipper.toml."""

import argparse
import hashlib
import ipaddress
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
import tomllib
from urllib.parse import urlparse
import uuid

ROOT = Path(__file__).resolve().parent.parent
CONFIG_PATH = ROOT / "Flipper.toml"
LABEL = "org.flipper-workflow.os"
LEGACY_IMAGE = "flipper-os-local:latest"


def log(level, message):
    colors = {"INFO": "36", "OK": "32", "WARN": "33", "ERROR": "31"}
    label = f"[{level}]"
    if sys.stdout.isatty() and "NO_COLOR" not in os.environ:
        label = f"\033[{colors[level]}m{label}\033[0m"
    print(f"{label} {message}", flush=True)


def confirm(message):
    if not sys.stdin.isatty():
        raise RuntimeError(f"{message} Confirmation requires an interactive terminal.")
    return input(f"{message} [y/N] ").strip().lower() in ("y", "yes")


def load_config(path=CONFIG_PATH):
    with path.open("rb") as file:
        config = tomllib.load(file)
    os_config = config["os"]
    app = config["app"]
    build = config["build"]
    emulator = config["emulator"]
    if urlparse(os_config["url"]).scheme != "https" or not os_config["url"].endswith(".img.zst"):
        raise ValueError("os.url must be an HTTPS URL ending in .img.zst")
    for key in ("archive_sha256", "image_sha256"):
        if not re.fullmatch(r"[0-9a-f]{64}", os_config[key]):
            raise ValueError(f"os.{key} must be a lowercase SHA-256 digest")
    if type(os_config["partition_offset"]) is not int or os_config["partition_offset"] < 0:
        raise ValueError("os.partition_offset must be a nonnegative integer")
    if os_config["subvolume"] in (".", "..") or not re.fullmatch(r"[A-Za-z0-9@_.-]+", os_config["subvolume"]):
        raise ValueError("os.subvolume must be a single directory name")
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", app["name"]):
        raise ValueError("app.name must be a lowercase executable name")
    for key in ("dockerfile", "image", "tools_dir", "cargo_home", "target_dir"):
        if not isinstance(build[key], str) or not build[key]:
            raise ValueError(f"build.{key} must be a nonempty string")
    for key in ("dockerfile", "tools_dir", "cargo_home", "target_dir"):
        path = Path(build[key])
        if path.is_absolute() or ".." in path.parts:
            raise ValueError(f"build.{key} must be a path relative to the project")
    if not isinstance(build["packaging_files"], list) or not build["packaging_files"]:
        raise ValueError("build.packaging_files must be a nonempty list")
    if not all(isinstance(item, str) and item for item in build["packaging_files"]):
        raise ValueError("build.packaging_files must contain paths")
    if type(emulator["port"]) is not int or not 1 <= emulator["port"] <= 65535:
        raise ValueError("emulator.port must be between 1 and 65535")
    cargo_features(config)
    cast_args(config, {})
    for key in ("runtime_dockerfile", "vulkan_icd"):
        if key in emulator and (not isinstance(emulator[key], str) or not emulator[key]):
            raise ValueError(f"emulator.{key} must be a nonempty string")
    mounts = config.get("mount", [])
    if not isinstance(mounts, list):
        raise ValueError("mount must be an array of tables")
    seen_targets = set()
    seen_environment = set()
    for mount in mounts:
        if not isinstance(mount["source"], str) or not mount["source"]:
            raise ValueError("mount.source must be a nonempty path")
        if not isinstance(mount["target"], str) or not mount["target"].startswith("/"):
            raise ValueError("mount.target must be an absolute container path")
        if not re.fullmatch(r"[A-Z][A-Z0-9_]*", mount["environment"]):
            raise ValueError("mount.environment must be an uppercase environment variable")
        if mount["target"] in seen_targets or mount["environment"] in seen_environment:
            raise ValueError("mount targets and environment variables must be unique")
        seen_targets.add(mount["target"])
        seen_environment.add(mount["environment"])
        if mount["kind"] not in ("file", "directory"):
            raise ValueError("mount.kind must be file or directory")
        if type(mount["read_only"]) is not bool or type(mount.get("create", False)) is not bool:
            raise ValueError("mount.read_only and mount.create must be booleans")
        if mount.get("create", False) and (mount["kind"] != "directory" or mount["read_only"]):
            raise ValueError("only writable directories can be created automatically")
    return config


def cargo_features(config, environment=None):
    """Resolve generic Cargo feature overrides without shell interpolation."""
    environment = os.environ if environment is None else environment
    features = config["build"].get("cargo_features", [])
    if not isinstance(features, list) or not all(isinstance(item, str) for item in features):
        raise ValueError("build.cargo_features must be an array of feature names")
    override = environment.get("FLIPPER_CARGO_FEATURES")
    if override is not None:
        features = [] if not override else override.split(",")
    if not all(re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_./-]*", feature) for feature in features):
        raise ValueError("Invalid Cargo feature name")
    return ",".join(features)


def cast_args(config, environment=None):
    """Return explicitly opted-in cast mappings; never weaken preview security."""
    environment = os.environ if environment is None else environment
    cast = config.get("cast", {})
    if not isinstance(cast, dict) or type(cast.get("enabled", False)) is not bool:
        raise ValueError("cast.enabled must be a boolean")
    prefix = cast.get("environment_prefix", "FLIPPER_CAST")
    if not isinstance(prefix, str) or not re.fullmatch(r"[A-Z][A-Z0-9_]*", prefix):
        raise ValueError("cast.environment_prefix must be an uppercase environment prefix")
    enabled = cast.get("enabled", False)
    if "FLIPPER_CAST_ENABLED" in environment:
        value = environment["FLIPPER_CAST_ENABLED"]
        if value not in ("0", "1"):
            raise ValueError("FLIPPER_CAST_ENABLED must be 0 or 1")
        enabled = value == "1"
    bind = environment.get("FLIPPER_CAST_BIND", cast.get("bind", "127.0.0.1"))
    if not isinstance(bind, str):
        raise ValueError("Cast bind must be an IPv4 address string")
    try:
        bind_ip = ipaddress.IPv4Address(bind)
    except ipaddress.AddressValueError as error:
        raise ValueError("Cast bind must be an IPv4 address") from error
    if bind_ip.is_multicast or bind == "255.255.255.255":
        raise ValueError("Cast bind must be a local unicast or wildcard address")
    ports = {}
    for key, variable, default in (("http_port", "FLIPPER_CAST_PORT", 18900),
                                    ("udp_port", "FLIPPER_CAST_UDP_PORT", None)):
        value = environment.get(variable, cast.get(key, default))
        if value is None:
            continue
        if type(value) is bool or not isinstance(value, (str, int)) or not str(value).isdecimal() or not 1 <= int(value) <= 65535:
            raise ValueError(f"cast.{key} / {variable} must be between 1 and 65535")
        ports[key] = int(value)
    advertised = environment.get("FLIPPER_CAST_ADVERTISE_IP", cast.get("advertise_ip"))
    if advertised is not None:
        if not isinstance(advertised, str):
            raise ValueError("Cast advertised address must be an IPv4 address string")
        try:
            ip = ipaddress.IPv4Address(advertised)
        except ipaddress.AddressValueError as error:
            raise ValueError("Cast advertised address must be an IPv4 address") from error
        if ip.is_unspecified or ip.is_multicast or ip == ipaddress.IPv4Address("255.255.255.255"):
            raise ValueError("Cast advertised address must be reachable unicast IPv4")
    if not enabled:
        return []
    args = ["-p", f"{bind}:{ports['http_port']}:{ports['http_port']}/tcp",
            "-e", f"{prefix}_PORT={ports['http_port']}", "-e", f"{prefix}_BIND=0.0.0.0"]
    if "udp_port" in ports:
        args += ["-p", f"{bind}:{ports['udp_port']}:{ports['udp_port']}/udp",
                 "-e", f"{prefix}_UDP_PORT={ports['udp_port']}"]
    if advertised is not None:
        args += ["-e", f"{prefix}_ADVERTISE_IP={advertised}"]
    return args


def os_identity(config):
    data = json.dumps(config["os"], sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(data).hexdigest()


def os_image(config):
    return f"flipper-os-local:os-{os_identity(config)[:24]}"


def image_ready(config):
    images = subprocess.run(
        ["docker", "image", "ls", "--quiet", "--filter", f"reference={os_image(config)}"],
        text=True, stdout=subprocess.PIPE, check=True,
    )
    if not images.stdout.strip():
        return False
    result = subprocess.run(
        ["docker", "image", "inspect", "--format", f'{{{{index .Config.Labels "{LABEL}"}}}}',
         os_image(config)], text=True, stdout=subprocess.PIPE, check=True,
    )
    label = result.stdout.strip()
    if label == f"assumed:{os_identity(config)}":
        print(f"Warning: {os_image(config)} uses a user-approved legacy image; "
              "its OS release has not been verified.", file=sys.stderr, flush=True)
    elif label != os_identity(config):
        raise RuntimeError(f"Image {os_image(config)} has incorrect release metadata; refusing to use it.")
    return True


def legacy_image():
    images = subprocess.run(
        ["docker", "image", "ls", "--quiet", "--filter", f"reference={LEGACY_IMAGE}"],
        text=True, stdout=subprocess.PIPE, check=True,
    )
    if not images.stdout.strip():
        return None
    result = subprocess.run(
        ["docker", "image", "inspect", "--format", "{{.Id}} {{.Os}}/{{.Architecture}}", LEGACY_IMAGE],
        text=True, stdout=subprocess.PIPE, check=True,
    )
    image_id, platform = result.stdout.strip().split()
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", image_id):
        raise RuntimeError(f"Unexpected legacy image ID: {image_id}")
    if platform != "linux/arm64":
        raise RuntimeError(f"Legacy image has unsupported platform {platform}; expected linux/arm64.")
    return image_id


def adopt_legacy_image(config, image_id):
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", image_id):
        raise ValueError("Invalid legacy image ID")
    if image_ready(config):
        raise RuntimeError(f"Release image already exists: {os_image(config)}")
    source_tag = f"flipper-workflow-source:{uuid.uuid4().hex}"
    run(["docker", "tag", image_id, source_tag])
    try:
        dockerfile = f"FROM {source_tag}\nLABEL {LABEL}=assumed:{os_identity(config)}\n"
        result = subprocess.run(
            ["docker", "build", "--platform", "linux/arm64", "--quiet", "-"],
            input=dockerfile, text=True, stdout=subprocess.PIPE, check=True,
        )
    finally:
        run(["docker", "image", "rm", source_tag], stdout=subprocess.DEVNULL)
    adopted_id = result.stdout.strip()
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", adopted_id):
        raise RuntimeError(f"Unexpected Docker build result: {adopted_id}")
    if image_ready(config):
        raise RuntimeError(f"Release image appeared during adoption; new image: {adopted_id}")
    run(["docker", "tag", adopted_id, os_image(config)])


def run(args, **kwargs):
    return subprocess.run([str(arg) for arg in args], check=True, **kwargs)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def publish_temp(temp, destination):
    try:
        os.link(temp, destination)
    except FileExistsError:
        raise RuntimeError(f"File appeared during preparation; refusing to overwrite: {destination}")
    finally:
        temp.unlink(missing_ok=True)


def import_os(config):
    if image_ready(config):
        print(f"Using configured release image {os_image(config)}", flush=True)
        return
    release = config["os"]
    directory = ROOT / "build" / "os-images"
    directory.mkdir(parents=True, exist_ok=True)
    identity = os_identity(config)
    archive = directory / f"{identity}.img.zst"
    image = directory / f"{identity}.img"
    legacy = ROOT / "build" / Path(urlparse(release["url"]).path).name.removesuffix(".zst")
    if not image.exists() and legacy.is_file():
        print(f"Checking existing disk image: {legacy}", flush=True)
        if sha256(legacy) == release["image_sha256"]:
            image = legacy
            print("Reusing verified disk image.", flush=True)
        else:
            print("Existing disk image has a different checksum; leaving it untouched.", file=sys.stderr)
    if not image.exists():
        if not archive.exists():
            fd, temp_name = tempfile.mkstemp(prefix=".download-", dir=directory)
            os.close(fd)
            temp = Path(temp_name)
            try:
                print(f"Downloading {release['url']}", flush=True)
                run(["curl", "-fL", "--retry", "3", "-o", temp, release["url"]])
                if sha256(temp) != release["archive_sha256"]:
                    raise RuntimeError("Downloaded OS archive SHA-256 does not match configuration.")
                publish_temp(temp, archive)
            finally:
                temp.unlink(missing_ok=True)
        if sha256(archive) != release["archive_sha256"]:
            raise RuntimeError(f"OS archive SHA-256 mismatch: {archive}")
        fd, temp_name = tempfile.mkstemp(prefix=".image-", dir=directory)
        os.close(fd)
        temp = Path(temp_name)
        try:
            print("Decompressing and verifying the OS image...", flush=True)
            run(["zstd", "-d", "-f", archive, "-o", temp])
            if sha256(temp) != release["image_sha256"]:
                raise RuntimeError("Decompressed OS image SHA-256 does not match configuration.")
            publish_temp(temp, image)
        finally:
            temp.unlink(missing_ok=True)
    if sha256(image) != release["image_sha256"]:
        raise RuntimeError(f"OS image SHA-256 mismatch: {image}")

    helper = r'''
set -euo pipefail
loop=$(losetup --find --show --read-only --offset "$1" /image.img)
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
test -f "/mnt/root/$2/usr/bin/flipctl"
echo "Copying the configured OS filesystem..." >&2
tar --checkpoint=50000 --checkpoint-action=echo --numeric-owner --xattrs --acls -C "/mnt/root/$2" -cf - .
'''
    print("Importing with a privileged, read-only helper...", flush=True)
    with subprocess.Popen([
        "docker", "run", "--rm", "--privileged",
        "--mount", f"type=bind,src={image},dst=/image.img,readonly",
        "debian:bookworm-slim", "bash", "-c", helper, "sh",
        str(release["partition_offset"]), release["subvolume"],
    ], stdout=subprocess.PIPE) as source:
        try:
            imported = subprocess.run([
                "docker", "import", "--platform", "linux/arm64",
                "--change", f"LABEL {LABEL}={identity}", "-",
            ], stdin=source.stdout, stdout=subprocess.PIPE, text=True, check=True)
        finally:
            source.stdout.close()
        if source.wait() != 0:
            raise RuntimeError("OS filesystem export failed; the imported image was not tagged.")
    image_id = imported.stdout.strip()
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", image_id):
        raise RuntimeError(f"Unexpected Docker import result: {image_id}")
    if image_ready(config):
        raise RuntimeError(f"Release image appeared during import; imported image: {image_id}")
    run(["docker", "tag", image_id, os_image(config)])
    print(f"Imported {os_image(config)}", flush=True)


def fetch_tool(directory, name, url, expected):
    target = directory / name
    if target.exists() and sha256(target) == expected:
        return target
    if target.exists():
        raise RuntimeError(f"Tool checksum mismatch; move it aside before retrying: {target}")
    fd, temp_name = tempfile.mkstemp(prefix=".download-", dir=directory)
    os.close(fd)
    temp = Path(temp_name)
    try:
        run(["curl", "-fL", "--retry", "3", "-o", temp, url])
        if sha256(temp) != expected:
            raise RuntimeError(f"Checksum mismatch: {name}")
        publish_temp(temp, target)
    finally:
        temp.unlink(missing_ok=True)
    return target


def host_ids():
    """Return the host user's (uid, gid) for container processes.

    Containers then create bind-mounted files owned by the developer, which
    matters on native Linux Docker (Docker Desktop remaps ownership itself).
    Root or a platform without POSIX ids falls back to the image's 1000:1000.
    """
    if not hasattr(os, "getuid") or os.getuid() == 0:
        return 1000, 1000
    return os.getuid(), os.getgid()


def identity_mounts(image, uid, gid):
    """Return read-only passwd/group mounts so `uid`:`gid` exists in `image`.

    The OS image only defines user 1000; D-Bus refuses to start for an unknown
    uid. Other ids get the image's files plus one entry, under ignored `build/`.
    """
    if (uid, gid) == (1000, 1000):
        return []
    files = {}
    for name in ("passwd", "group"):
        files[name] = subprocess.run(
            ["docker", "run", "--rm", "--platform", "linux/arm64", "--entrypoint", "cat",
             image, f"/etc/{name}"],
            stdout=subprocess.PIPE, text=True, check=True).stdout
    if not any(line.split(":")[2:3] == [str(uid)] for line in files["passwd"].splitlines()):
        files["passwd"] += f"flipper:x:{uid}:{gid}:Flipper preview:/home/user:/bin/sh\n"
    if not any(line.split(":")[2:3] == [str(gid)] for line in files["group"].splitlines()):
        files["group"] += f"flipper:x:{gid}:\n"
    directory = ROOT / "build" / "preview-identity"
    directory.mkdir(parents=True, exist_ok=True)
    args = []
    for name, content in files.items():
        (directory / name).write_text(content)
        args += ["--mount", f"type=bind,src={directory / name},dst=/etc/{name},readonly"]
    return args


def run_in_build_container(config, script, *script_args, env=()):
    """Build the Rust builder image and run `script` with Cargo caches in the project."""
    build = config["build"]
    (ROOT / build["cargo_home"]).mkdir(parents=True, exist_ok=True)
    (ROOT / build["target_dir"]).mkdir(parents=True, exist_ok=True)
    run(["docker", "build", "--platform", "linux/arm64", "-t", build["image"],
         "-f", ROOT / build["dockerfile"], (ROOT / build["dockerfile"]).parent])
    environment = [f"CARGO_HOME=/src/{build['cargo_home']}",
                   f"CARGO_TARGET_DIR=/src/{build['target_dir']}",
                   f"APP_NAME={config['app']['name']}",
                   f"CARGO_FEATURES={cargo_features(config)}", *env]
    uid, gid = host_ids()
    run(["docker", "run", "--rm", "--platform", "linux/arm64",
         "--user", f"{uid}:{gid}", "-e", "HOME=/tmp",
         "--mount", f"type=bind,src={ROOT},dst=/src",
         "--tmpfs", "/tmp:rw,exec,nosuid,nodev,size=1g",
         *(arg for item in environment for arg in ("-e", item)),
         "-w", "/src", build["image"], "sh", "-ec", script, "sh", *script_args])


def lint_app(config):
    """Check Rust formatting and fail on any Clippy warning."""
    run_in_build_container(config, r'''
cargo fmt --check
cargo clippy --locked --release --all-targets --features "$CARGO_FEATURES" -- -D warnings
''')


def build_app(config, skip_tests=False):
    build = config["build"]
    app = config["app"]["name"]
    tools = ROOT / build["tools_dir"]
    tools.mkdir(parents=True, exist_ok=True)
    tool = fetch_tool(tools, "appimagetool-aarch64.AppImage",
                      "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-aarch64.AppImage",
                      "f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158")
    runtime = fetch_tool(tools, "runtime-aarch64",
                         "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-aarch64",
                         "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444")
    tool.chmod(tool.stat().st_mode | 0o111)
    tests = "" if skip_tests else 'cargo test --locked --release --features "$CARGO_FEATURES"\n'
    build_script = tests + r'''cargo build --locked --release --features "$CARGO_FEATURES"
stage=/tmp/flipper-appdir
mkdir "$stage"
for file in "$@"; do cp "$file" "$stage/"; done
cp "$CARGO_TARGET_DIR/release/$APP_NAME" "$stage/"
chmod +x "$stage/AppRun" "$stage/$APP_NAME"
ARCH=aarch64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGE_TOOL" -n \
    --runtime-file "$APPIMAGE_RUNTIME" "$stage" /tmp/output.AppImage
cp /tmp/output.AppImage "/src/build/$APP_NAME-aarch64.fap.AppImage"
'''
    run_in_build_container(
        config, build_script, *build["packaging_files"],
        env=(f"APPIMAGE_TOOL=/src/{tool.relative_to(ROOT)}",
             f"APPIMAGE_RUNTIME=/src/{runtime.relative_to(ROOT)}"))
    print(f"Built {ROOT / 'build' / (app + '-aarch64.fap.AppImage')}", flush=True)


def mount_args(config):
    args = []
    for mount in config.get("mount", []):
        source = os.environ.get(mount["environment"]) or mount["source"]
        source = Path(source).expanduser()
        if not source.is_absolute():
            source = ROOT / source
        source = source.resolve()
        if mount.get("create", False):
            source.mkdir(parents=True, exist_ok=True)
        valid = source.is_file() if mount["kind"] == "file" else source.is_dir()
        if not valid:
            raise RuntimeError(f"Missing {mount['kind']}: {source}")
        spec = f"type=bind,src={source},dst={mount['target']}"
        if mount["read_only"]:
            spec += ",readonly"
        args += ["--mount", spec, "-e", f"{mount['environment']}={mount['target']}"]
    return args


def deployment_args(config):
    app = config["app"]["name"]
    appimage = ROOT / "build" / f"{app}-aarch64.fap.AppImage"
    if not appimage.is_file():
        raise RuntimeError(f"Missing app: {appimage}")
    return ["--mount", f"type=bind,src={appimage},dst=/opt/app.fap.AppImage,readonly",
            *mount_args(config)]


def run_emulator(config, ui_only=False):
    app = config["app"]["name"]
    emulator = config["emulator"]
    name = os.environ.get("FLIPPER_CONTAINER") or app
    port = os.environ.get("FLIPPER_PORT") or str(emulator["port"])
    if not port.isdecimal() or not 1 <= int(port) <= 65535:
        raise ValueError("FLIPPER_PORT must be between 1 and 65535")
    if not image_ready(config):
        raise RuntimeError("Configured Flipper OS image is missing; run scripts/flipper --emulator.")
    if subprocess.run(["docker", "container", "inspect", name], stdout=subprocess.DEVNULL,
                      stderr=subprocess.DEVNULL).returncode == 0:
        raise RuntimeError(f"Container {name} already exists; it will not be modified.")
    image = os_image(config)
    args = [] if ui_only else [*deployment_args(config), *cast_args(config)]
    if emulator.get("runtime_dockerfile"):
        image = f"{app}-runtime:os-{os_identity(config)[:24]}"
        run(["docker", "build", "--platform", "linux/arm64", "-t", image,
             "--build-arg", f"FLIPPER_OS_IMAGE={os_image(config)}",
             "-f", ROOT / emulator["runtime_dockerfile"],
             (ROOT / emulator["runtime_dockerfile"]).parent])
    if emulator.get("vulkan_icd"):
        args += ["-e", f"VK_ICD_FILENAMES={emulator['vulkan_icd']}"]
    setup = r'''
mkdir -p "$HOME/Apps/Games" "$XDG_RUNTIME_DIR"
if [ -f /opt/app.fap.AppImage ]; then
    cp /opt/app.fap.AppImage "$HOME/Apps/Games/$APP_NAME.fap.AppImage"
fi
exec dbus-run-session -- /bin/sh /opt/entrypoint.sh
'''
    uid, gid = host_ids()
    args += identity_mounts(image, uid, gid)
    run(["docker", "run", "-d", "--rm", "--name", name,
         "--label", f"org.{app}.runtime=1",
         "--label", f"org.flipper-workflow.session={os.environ.get('FLIPPER_SESSION_ID', '')}",
         "--read-only", "--user", f"{uid}:{gid}", "--cap-drop", "ALL",
         "--security-opt", "no-new-privileges",
         "--tmpfs", "/tmp:rw,exec,nosuid,nodev,mode=1777,size=512m",
         "--tmpfs", "/run:rw,nosuid,nodev,mode=755,size=16m",
         "--tmpfs", f"/home/user:rw,exec,nosuid,nodev,uid={uid},gid={gid},mode=755,size=64m",
         "--mount", f"type=bind,src={ROOT / 'scripts/docker/entrypoint.sh'},dst=/opt/entrypoint.sh,readonly",
         *args, "-e", "HOME=/home/user", "-e", "XDG_RUNTIME_DIR=/tmp/flipctl-run",
         "-e", "PULSE_SERVER=unix:/tmp/flipctl-run/pulse/native",
         "-e", "APPIMAGE_EXTRACT_AND_RUN=1", "-e", f"APP_NAME={app}",
         "-p", f"127.0.0.1:{port}:8899", image, "/bin/sh", "-c", setup],
        stdout=subprocess.DEVNULL)
    for _ in range(30):
        if subprocess.run(["curl", "--silent", "--fail", "--max-time", "2",
                           f"http://127.0.0.1:{port}/"], stdout=subprocess.DEVNULL).returncode == 0:
            if not ui_only:
                run(["docker", "exec", name, "sh", "-ec",
                     'bus=$(tr "\\000" "\\n" < /proc/$(pidof flipctl)/environ '
                     '| grep "^DBUS_SESSION_BUS_ADDRESS="); '
                     'exec env "$bus" flipctl open "$1"',
                     "sh", f"/home/user/Apps/Games/{app}.fap.AppImage"])
            print(f"FlipCTL: http://localhost:{port}/ (container: {name})", flush=True)
            return
        running = subprocess.run(["docker", "inspect", "--format", "{{.State.Running}}", name],
                                 stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        if running.returncode or running.stdout.strip() != "true":
            break
        time.sleep(1)
    raise RuntimeError(f"FlipCTL did not become ready; inspect with: docker logs {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("build", "lint", "import-os", "run", "verify-os", "verify-inputs"))
    parser.add_argument("--skip-tests", action="store_true",
                        help="build without running cargo test (for already-tested commits)")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--ui-only", action="store_true")
    mode.add_argument("--deploy", action="store_true")
    args = parser.parse_args()
    try:
        config = load_config()
        if (args.ui_only or args.deploy) and args.action != "run":
            raise ValueError("--ui-only and --deploy are only valid for run")
        if args.skip_tests and args.action != "build":
            raise ValueError("--skip-tests is only valid for build")
        if args.action == "build":
            build_app(config, args.skip_tests)
        elif args.action == "lint":
            lint_app(config)
        elif args.action == "import-os":
            import_os(config)
        elif args.action == "verify-os":
            if not image_ready(config):
                raise RuntimeError(f"Configured OS image is missing: {os_image(config)}")
            print(os_image(config))
        elif args.action == "verify-inputs":
            deployment_args(config)
        else:
            run_emulator(config, args.ui_only)
    except (OSError, KeyError, TypeError, ValueError, RuntimeError,
            subprocess.CalledProcessError, tomllib.TOMLDecodeError) as error:
        print(f"Error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
