#!/usr/bin/env python3
"""Download the requested sources into a folder named ``ai-training``.

This only retrieves data the current account is already authorized to access.
It does not bypass gated access or alter source images. Optional tag cleanup
removes only the exact ``danbooru`` token from comma-separated .txt sidecars.
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCES = (
    (
        "curated-2026",
        "git",
        "https://huggingface.co/datasets/aipracticecafe/curated-danbooru-2026",
    ),
    (
        "sfw-2024",
        "modelscope",
        "deepghs/danbooru2024-sfw",
    ),
    (
        "training-bucket",
        "bucket",
        "hf://buckets/makelik/ai-trainingv1-bucket",
    ),
)


def clean_sidecar_tags(root: Path) -> int:
    """Remove exact `danbooru` CSV tag tokens; leave all other text untouched."""
    changed = 0
    for sidecar in root.rglob("*.txt"):
        try:
            original = sidecar.read_text(encoding="utf-8")
        except (OSError, UnicodeError) as exc:
            print(f"Skipping unreadable sidecar {sidecar}: {exc}", file=sys.stderr)
            continue

        lines: list[str] = []
        for line in original.splitlines(keepends=True):
            body = line.rstrip("\r\n")
            ending = line[len(body):]
            # Tag sidecars conventionally store comma-separated labels. Keep
            # whitespace and the original line ending for every retained tag.
            fields = body.split(",")
            kept = [field for field in fields if field.strip().casefold() != "danbooru"]
            lines.append(",".join(kept) + ending)
        cleaned = "".join(lines)
        if cleaned != original:
            sidecar.write_text(cleaned, encoding="utf-8")
            changed += 1
    return changed


def require(command: str, hint: str) -> None:
    if shutil.which(command) is None:
        raise RuntimeError(f"Missing `{command}`. {hint}")


def download(kind: str, source: str, destination: Path) -> None:
    if destination.exists():
        raise RuntimeError(
            f"Destination already exists: {destination}. Move it or choose another --output folder; "
            "this script will not overwrite existing data."
        )
    destination.parent.mkdir(parents=True, exist_ok=True)
    if kind == "git":
        require("git", "Install Git and Git LFS if the dataset uses large-file pointers.")
        command = ["git", "clone", source, str(destination)]
    elif kind == "bucket":
        require("hf", "Install/upgrade huggingface_hub (`python -m pip install -U huggingface_hub`).")
        command = ["hf", "buckets", "sync", source, str(destination)]
    else:
        require("modelscope", "Install ModelScope CLI (`python -m pip install modelscope`).")
        command = [
            "modelscope", "download", "--dataset", source,
            "--local_dir", str(destination),
        ]

    print("Running:", " ".join(command), flush=True)
    subprocess.run(command, check=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output", type=Path, default=ROOT / "pipeline-data" / "ai-training",
        help="parent folder for downloaded datasets (default: pipeline-data/ai-training)",
    )
    parser.add_argument(
        "--clean-tags", action="store_true",
        help="after downloads, remove the exact danbooru tag from comma-separated .txt sidecars",
    )
    args = parser.parse_args()
    output = args.output.resolve()

    try:
        for name, kind, source in SOURCES:
            download(kind, source, output / name)
    except (RuntimeError, subprocess.CalledProcessError) as exc:
        print(f"Download stopped: {exc}", file=sys.stderr)
        return 2

    changed = clean_sidecar_tags(output) if args.clean_tags else 0
    print(f"Finished. Dataset folder: {output}")
    if args.clean_tags:
        print(f"Removed exact 'danbooru' tag from {changed} text sidecar(s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
