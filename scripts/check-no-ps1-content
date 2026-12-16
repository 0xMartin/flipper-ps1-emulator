#!/usr/bin/env python3
"""Fail when PS1 game, BIOS, or save data is tracked in the repository."""

import os
import subprocess
import sys

ALLOWED_PLACEHOLDERS = {
    "roms/.gitkeep",
    "saves/.gitkeep",
    "system/.gitkeep",
}


def main():
    result = subprocess.run(
        ["git", "ls-files", "-z", "--", "roms", "saves", "system"],
        check=True,
        stdout=subprocess.PIPE,
    )
    tracked_paths = {
        os.fsdecode(path)
        for path in result.stdout.split(b"\0")
        if path
    }
    forbidden = sorted(tracked_paths - ALLOWED_PLACEHOLDERS)
    if forbidden:
        print(
            "Error: PS1 game, BIOS, or save data must not be committed. "
            "Remove these files from the repository:",
            file=sys.stderr,
        )
        for path in forbidden:
            print(f"  {path}", file=sys.stderr)
        return 1
    print("No PS1 game, BIOS, or save data is tracked in roms/, system/, or saves.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
