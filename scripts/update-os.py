#!/usr/bin/env python3
"""Find and configure the latest regular Flipper OS full-image build."""

import argparse
import copy
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from urllib.request import Request, urlopen

import workflow

BASE = "https://dl-linux-images.flipp.dev/full-img/"
URL_PATTERN = re.compile(
    r"https://dl-linux-images\.flipp\.dev/full-img/([0-9]+)/"
    r"(debian-512-[a-z0-9-]+)-([0-9]+)\.img\.zst"
)


def fetch_manifest(url):
    request = Request(url, headers={"User-Agent": "Flipper-PS1-OS-Updater/1.0"})
    with urlopen(request, timeout=30) as response:
        return json.load(response)


def find_update(config):
    match = URL_PATTERN.fullmatch(config["os"]["url"])
    if not match or match[1] != match[3]:
        raise ValueError("The configured OS URL is not a regular official full-image build.")
    current, variant = int(match[1]), match[2]
    listing = fetch_manifest(BASE + "manifest.json")
    builds = [int(item["name"][:-1]) for item in listing["directories"]
              if re.fullmatch(r"[0-9]+/", item["name"])]
    if not builds:
        raise ValueError("The official manifest contains no regular builds.")
    latest = max(builds)
    if latest <= current:
        return current, latest, None
    manifest = fetch_manifest(f"{BASE}{latest}/manifest.json")
    if manifest["build"]["number"] != latest:
        raise ValueError("The build manifest does not match the selected build.")
    filename = f"{variant}-{latest}.img.zst"
    files = [entry for entry in manifest["files"] if entry["path"] == filename]
    if len(files) != 1:
        raise ValueError(f"Latest build does not provide exactly one {filename}.")
    entry = files[0]
    if not re.fullmatch(r"[0-9a-f]{64}", entry["sha256"]):
        raise ValueError("The official manifest has an invalid archive SHA-256.")
    if type(entry["size"]) is not int or entry["size"] <= 0:
        raise ValueError("The official manifest has an invalid image size.")
    return current, latest, entry


def verify_layout(image, offset, subvolume):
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
if ! test -f "/mnt/root/$2/usr/bin/flipctl"; then
    echo "FlipCTL not found in configured Btrfs subvolume: $2" >&2
    exit 42
fi
'''
    workflow.run([
        "docker", "run", "--rm", "--privileged",
        "--mount", f"type=bind,src={image},dst=/image.img,readonly",
        "debian:bookworm-slim", "bash", "-c", helper, "sh", str(offset), subvolume,
    ])


def update_config(path, original, values):
    text = original.decode("utf-8")
    sections = list(re.finditer(r"(?m)^\s*\[os\]\s*(?:#.*)?$", text))
    if len(sections) != 1:
        raise ValueError("Expected exactly one [os] section.")
    start = sections[0].end()
    next_section = re.search(r"(?m)^\s*\[", text[start:])
    end = start + next_section.start() if next_section else len(text)
    section = text[start:end]
    for key, value in values.items():
        pattern = rf'(?m)^([ \t]*{key}[ \t]*=[ \t]*)"[^"\n]*"([ \t]*(?:#.*)?)$'
        section, count = re.subn(pattern, lambda m: m[1] + json.dumps(value) + m[2], section)
        if count != 1:
            raise ValueError(f"Cannot safely update os.{key}; expected one double-quoted value.")
    updated = (text[:start] + section + text[end:]).encode("utf-8")
    parsed = tomllib.loads(updated.decode("utf-8"))
    if any(parsed["os"].get(key) != value for key, value in values.items()):
        raise ValueError("Updated configuration validation failed.")
    if path.read_bytes() != original:
        raise RuntimeError("Configuration changed during update; refusing to overwrite it.")
    fd, filename = tempfile.mkstemp(prefix=".flipper-build-", dir=path.parent)
    temp = Path(filename)
    try:
        with os.fdopen(fd, "wb") as file:
            file.write(updated)
        temp.chmod(path.stat().st_mode & 0o777)
        if path.read_bytes() != original:
            raise RuntimeError("Configuration changed during update; refusing to overwrite it.")
        os.replace(temp, path)
    finally:
        temp.unlink(missing_ok=True)


def main():
    original = workflow.CONFIG_PATH.read_bytes()
    config = workflow.load_config(workflow.CONFIG_PATH)
    if workflow.CONFIG_PATH.read_bytes() != original:
        raise RuntimeError("Configuration changed while reading it; retry the update.")
    current, latest, entry = find_update(config)
    workflow.log("INFO", f"Configured build: {current}")
    workflow.log("INFO", f"Latest regular build: {latest}")
    if entry is None:
        if latest == current:
            workflow.log("OK", "The configured build is already the latest.")
        else:
            workflow.log("WARN", "The configured build is newer than the latest listed build; no changes made.")
        return
    size_gb = entry["size"] / 1_000_000_000
    workflow.log("INFO", f"Image: {entry['path']} ({size_gb:.2f} GB download)")
    workflow.log("WARN", "This downloads and decompresses the image and uses a privileged Docker helper "
                 "to verify its filesystem read-only. Several GB of disk space are required.")
    if not workflow.confirm("Update the OS configuration?"):
        workflow.log("INFO", "Update declined; configuration unchanged.")
        return
    for tool in ("curl", "zstd", "docker"):
        if not shutil.which(tool):
            raise RuntimeError(f"Required tool not found: {tool}. Install it and retry.")
    workflow.run(["docker", "info"], stdout=subprocess.DEVNULL)
    new_url = f"{BASE}{latest}/{entry['path']}"
    directory = workflow.ROOT / "build" / "os-images"
    directory.mkdir(parents=True, exist_ok=True)
    archive = directory / f"archive-{entry['sha256']}.img.zst"
    with tempfile.TemporaryDirectory(prefix=".os-update-", dir=directory) as temp_dir:
        image = Path(temp_dir) / "image.img"
        if not archive.exists():
            download = Path(temp_dir) / "image.img.zst"
            workflow.log("INFO", f"Downloading {new_url}")
            workflow.run(["curl", "-fL", "--retry", "3", "-o", download, new_url])
            if download.stat().st_size != entry["size"] or workflow.sha256(download) != entry["sha256"]:
                raise RuntimeError("Downloaded archive does not match the official manifest.")
            workflow.publish_temp(download, archive)
        else:
            workflow.log("INFO", f"Checking cached archive: {archive}")
        if archive.stat().st_size != entry["size"] or workflow.sha256(archive) != entry["sha256"]:
            raise RuntimeError(f"Cached archive does not match the official manifest; move it aside: {archive}")
        workflow.log("INFO", "Decompressing and hashing the disk image...")
        workflow.run(["zstd", "-d", "-f", archive, "-o", image])
        image_sha = workflow.sha256(image)
        workflow.log("INFO", "Checking the configured partition and Btrfs subvolume...")
        subvolume = config["os"]["subvolume"]
        try:
            verify_layout(image, config["os"]["partition_offset"], subvolume)
        except subprocess.CalledProcessError as error:
            if error.returncode != 42 or subvolume != "@Minimal":
                raise
            workflow.log("WARN", "The configured @Minimal profile is missing; checking @Basic.")
            verify_layout(image, config["os"]["partition_offset"], "@Basic")
            if not workflow.confirm("Use @Basic instead of @Minimal for the new OS build?"):
                workflow.log("INFO", "Update declined; configuration unchanged.")
                return
            subvolume = "@Basic"
        values = {"url": new_url, "archive_sha256": entry["sha256"],
                  "image_sha256": image_sha, "subvolume": subvolume}
        new_config = copy.deepcopy(config)
        new_config["os"].update(values)
        cached_image = directory / f"{workflow.os_identity(new_config)}.img"
        if cached_image.exists():
            if workflow.sha256(cached_image) != image_sha:
                raise RuntimeError(f"Existing cached image does not match; move it aside: {cached_image}")
        else:
            workflow.publish_temp(image, cached_image)
        update_config(workflow.CONFIG_PATH, original, values)
    workflow.log("OK", f"Updated the OS configuration to build {latest}.")
    workflow.log("INFO", "The verified disk image is cached; the next emulator run will offer to import it.")


if __name__ == "__main__":
    argparse.ArgumentParser(description=__doc__).parse_args()
    try:
        main()
    except KeyboardInterrupt:
        workflow.log("WARN", "Interrupted; check the OS configuration before retrying.")
        sys.exit(130)
    except (OSError, KeyError, TypeError, ValueError, RuntimeError,
            subprocess.CalledProcessError, tomllib.TOMLDecodeError) as error:
        workflow.log("ERROR", str(error))
        sys.exit(1)
