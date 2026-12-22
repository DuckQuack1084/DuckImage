"""Append a compressed payload to the Duck Image setup stub.

Payload layout (all integers little-endian):

    [PE stub] [compressed files blob] [index] [footer: 32 bytes]

Index:
    u32 entry_count
    repeat:
        u16 path_length, path (UTF-8, '/' separators)
        u64 original_size
        u64 compressed_offset (relative to blob start)
        u64 compressed_size

Footer:
    8 bytes  "DUCKIS01"
    u64      blob offset (absolute, = stub size)
    u64      index offset (absolute)
    u64      index length

Each file is compressed independently with zlib (RFC 1950), which the Rust
installer decodes with flate2's ZlibDecoder.
"""

from __future__ import annotations

import argparse
import struct
import sys
import zlib
from pathlib import Path

FOOTER_MAGIC = b"DUCKIS01"

DIST_FILES = [
    "duck-image.exe",
    "duck-image.ico",
    "icons-LICENSE.txt",
    "LICENSE.txt",
    "Duck Image.cmd",
    "binaries/FFmpeg-LICENSE.txt",
    "binaries/ffmpeg.exe",
    "binaries/ffprobe.exe",
    "tools/register-file-types.ps1",
]


def format_size(value: int) -> str:
    return f"{value / (1024 * 1024):.2f} MB"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stub", required=True, type=Path)
    parser.add_argument("--uninstaller", required=True, type=Path)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--level", type=int, default=6)
    args = parser.parse_args()

    stub = args.stub.read_bytes()
    if not stub.startswith(b"MZ"):
        raise SystemExit(f"Setup stub is not a Windows executable: {args.stub}")
    if not args.uninstaller.is_file():
        raise SystemExit(f"Uninstaller not found: {args.uninstaller}")

    blob = bytearray()
    index = bytearray()
    entries: list[tuple[str, int, int, int]] = []

    files: list[tuple[str, Path]] = [
        (relative, args.source / relative) for relative in DIST_FILES
    ]
    files.append(("unins000.exe", args.uninstaller))

    for relative, path in files:
        if not path.is_file():
            raise SystemExit(f"Distribution file not found: {path}")
        data = path.read_bytes()
        compressed = zlib.compress(data, args.level)
        offset = len(blob)
        blob.extend(compressed)
        name = relative.encode("utf-8")
        if len(name) > 0xFFFF:
            raise SystemExit(f"Path too long: {relative}")
        index.extend(struct.pack("<H", len(name)))
        index.extend(name)
        index.extend(struct.pack("<QQQ", len(data), offset, len(compressed)))
        entries.append((relative, len(data), offset, len(compressed)))

    index = bytearray(struct.pack("<I", len(entries))) + index
    blob_offset = len(stub)
    index_offset = blob_offset + len(blob)
    footer = FOOTER_MAGIC + struct.pack(
        "<QQQ", blob_offset, index_offset, len(index)
    )
    payload = bytes(blob) + bytes(index) + footer

    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("wb") as handle:
        handle.write(stub)
        handle.write(payload)

    print(f"Setup stub: {args.stub} ({format_size(len(stub))})")
    for relative, size, _, compressed_size in entries:
        print(
            f"  {relative:<36} {format_size(size):>9} -> {format_size(compressed_size):>9}"
        )
    print(
        f"Wrote {args.output} ({format_size(args.output.stat().st_size)}) "
        f"with {len(entries)} files."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
