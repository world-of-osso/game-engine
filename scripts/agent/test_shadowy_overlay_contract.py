#!/usr/bin/env python3
"""Run the M2 instance-uniform capacity fixture with a pinned Godot binary."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

INSTANCE_COUNT = 4100
SUCCESS_MARKER = f"M2_INSTANCE_CAPACITY_READY count={INSTANCE_COUNT}"
FAILURE_MARKERS = (
    "Too many instances using shader instance variables",
    "instance_buffer_pos.has",
    "Shader compilation failed",
    "Shader compilation error",
)


def decode_output(value: str | bytes | None) -> str:
    if isinstance(value, bytes):
        return value.decode(errors="replace")
    return value or ""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--godot", required=True, type=Path, help="pinned Godot executable")
    parser.add_argument("--log", type=Path, help="save Godot output here")
    args = parser.parse_args()

    root = Path(__file__).resolve().parents[2]
    godot = args.godot.expanduser().resolve()
    if not godot.is_file():
        parser.error(f"Godot executable does not exist: {godot}")

    target = root / "target"
    target.mkdir(parents=True, exist_ok=True)
    log_path = args.log or target / "shadowy-overlay-contract.log"
    command = [
        str(godot),
        "--headless",
        "--path",
        str(root / "godot"),
        "--rendering-driver",
        "vulkan",
        "--audio-driver",
        "Dummy",
        "--script",
        "res://tests/shadowy_overlay_contract.gd",
    ]
    environment = os.environ.copy()

    with tempfile.TemporaryDirectory(prefix="shadowy-overlay-", dir=target) as private_xdg:
        private = Path(private_xdg)
        for name in ("config", "cache", "data"):
            (private / name).mkdir()
        environment.update(
            {
                "XDG_CONFIG_HOME": str(private / "config"),
                "XDG_CACHE_HOME": str(private / "cache"),
                "XDG_DATA_HOME": str(private / "data"),
            }
        )
        try:
            result = subprocess.run(
                command,
                cwd=root,
                env=environment,
                capture_output=True,
                text=True,
                timeout=180,
                check=False,
            )
        except subprocess.TimeoutExpired as error:
            output = decode_output(error.stdout) + decode_output(error.stderr)
            log_path.parent.mkdir(parents=True, exist_ok=True)
            log_path.write_text(output)
            print(output[-8000:], file=sys.stderr, end="")
            print(f"FAIL: Godot exceeded 180 seconds; log: {log_path}", file=sys.stderr)
            return 1

    output = result.stdout + result.stderr
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log_path.write_text(output)
    if result.returncode != 0:
        print(output[-8000:], file=sys.stderr, end="")
        print(f"FAIL: Godot exited {result.returncode}; log: {log_path}", file=sys.stderr)
        return 1

    failures = [(marker, output.count(marker)) for marker in FAILURE_MARKERS if marker in output]
    if failures:
        print(output[-8000:], file=sys.stderr, end="")
        for marker, count in failures:
            print(f"FAIL: renderer reported {count} occurrence(s) of {marker!r}", file=sys.stderr)
        print(f"Full log: {log_path}", file=sys.stderr)
        return 1
    if SUCCESS_MARKER not in output:
        print(output[-8000:], file=sys.stderr, end="")
        print(f"FAIL: renderer fixture did not report {SUCCESS_MARKER!r}", file=sys.stderr)
        print(f"Full log: {log_path}", file=sys.stderr)
        return 1

    print(f"PASS: {INSTANCE_COUNT} M2-shader meshes rendered without instance-uniform overflow")
    print(f"Full log: {log_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
