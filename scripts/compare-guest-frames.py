#!/usr/bin/env python3
"""Compare sampled 240×320 P6 RGB guest frames without changing any pixels."""

import argparse
from pathlib import Path
import re


WIDTH = 240
HEIGHT = 320
ROW_BYTES = WIDTH * 3
RASTER_BYTES = HEIGHT * ROW_BYTES
MAX_HEADER_BYTES = 4096
MAX_FRAMES = 16
SEPARATOR = rb"(?:[ \t\r\n\v\f]|#[^\r\n]*[\r\n])"
FIELD_SEPARATOR = SEPARATOR + rb"+"
DECIMAL = rb"([0-9]+)"
HEADER = re.compile(FIELD_SEPARATOR.join((rb"P6", DECIMAL, DECIMAL, DECIMAL)) + SEPARATOR)


def read_frame(path):
    if not path.is_file():
        raise ValueError(f"{path} must be a regular capture file")
    with path.open("rb") as capture:
        data = capture.read(MAX_HEADER_BYTES + RASTER_BYTES + 1)
    header = HEADER.match(data, 0, MAX_HEADER_BYTES)
    if header is None:
        raise ValueError(f"{path} has an invalid or oversized P6 header")
    if tuple(int(field) for field in header.groups()) != (WIDTH, HEIGHT, 255):
        raise ValueError(f"{path} must be a {WIDTH}x{HEIGHT} P6 capture with maxval 255")
    # Consume exactly the one separator after maxval. Whitespace can be a pixel byte.
    raster = data[header.end():]
    if len(raster) != RASTER_BYTES:
        raise ValueError(f"{path} must contain exactly {RASTER_BYTES} RGB bytes after its header")
    return raster


def read_set(path):
    if not path.is_dir():
        return [(path, read_frame(path))]

    captures = []
    for entry in path.iterdir():
        if entry.suffix.lower() == ".ppm":
            captures.append(entry)
            if len(captures) > MAX_FRAMES:
                raise ValueError(f"{path} contains more than {MAX_FRAMES} PPM captures")
    if not captures:
        raise ValueError(f"{path} contains no PPM captures")
    return [(capture, read_frame(capture)) for capture in sorted(captures)]


def pixel_difference(desktop, candidate):
    count = 0
    left, top = WIDTH, HEIGHT
    right = bottom = -1
    for y in range(HEIGHT):
        row_start = y * ROW_BYTES
        row_end = row_start + ROW_BYTES
        desktop_row = desktop[row_start:row_end]
        candidate_row = candidate[row_start:row_end]
        if desktop_row == candidate_row:
            continue
        top = min(top, y)
        bottom = y
        for x in range(WIDTH):
            start = x * 3
            end = start + 3
            if desktop_row[start:end] != candidate_row[start:end]:
                count += 1
                left = min(left, x)
                right = max(right, x)
    return count, (left, top, right, bottom)


def main():
    parser = argparse.ArgumentParser(
        description="Compare raw RGB across sampled desktop and candidate guest frames.",
        epilog=f"Each path may be one PPM or a directory with up to {MAX_FRAMES} PPM files. "
        "Exit 0 means an exact sampled pair, 1 means a pixel mismatch, and 2 means invalid input.",
    )
    parser.add_argument("desktop", type=Path, help="desktop reference PPM or directory")
    parser.add_argument("candidate", type=Path, help="candidate PPM or directory")
    args = parser.parse_args()

    try:
        desktop = read_set(args.desktop)
        candidate = read_set(args.candidate)
    except (OSError, ValueError) as error:
        parser.error(str(error))

    candidates_by_raster = {}
    for path, raster in candidate:
        candidates_by_raster.setdefault(raster, path)
    for path, raster in desktop:
        matching = candidates_by_raster.get(raster)
        if matching is not None:
            print("Exact RGB match between sampled frames.")
            print(f"Desktop {path}")
            print(f"Candidate {matching}")
            return 0

    fewest = WIDTH * HEIGHT + 1
    for desktop_path, desktop_raster in desktop:
        for candidate_path, candidate_raster in candidate:
            count, box = pixel_difference(desktop_raster, candidate_raster)
            if count < fewest:
                fewest = count
                closest_desktop = desktop_path
                closest_candidate = candidate_path
                left, top, right, bottom = box

    print(f"Closest sampled pair differs at {fewest} of {WIDTH * HEIGHT} pixels.")
    print(f"Desktop {closest_desktop}")
    print(f"Candidate {closest_candidate}")
    print(f"Bounding box (zero-based, inclusive) ({left}, {top}) to ({right}, {bottom})")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
