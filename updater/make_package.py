"""Build a Stage 10A compatible, app-only .epfw from PlatformIO output.
This tool never opens USB, talks to a device or flashes firmware.
"""
import argparse
import json
import os
from pathlib import Path
import re
import tempfile
import zipfile

from verified_flash import (
    APP_OFFSET, APP_SIZE, BOARD, BOARDS, FLASH_SIZE, check_partitions,
    load_package, sha, validate_image, validate_board_image,
)


def read_bounded(path, limit):
    with path.open('rb') as source:
        data = source.read(limit + 1)
    if len(data) > limit:
        raise ValueError(f'{path.name} exceeds {limit:,} bytes')
    return data


def make_package(build, output, version, board=BOARD):
    build, output = Path(build), Path(output)
    if output.suffix.lower() != '.epfw':
        raise ValueError('Output filename must end with .epfw')
    if not re.fullmatch(r'10\.\d{2,5}[A-Za-z0-9-]*', version) or len(version) > 8 or int(re.match(r'10\.(\d+)', version)[1]) < 13:
        raise ValueError('Version must fit the Stage 10A eight-byte firmware diagnostic')
    image = read_bounded(build / 'firmware.bin', APP_SIZE)
    parts = read_bounded(build / 'partitions.bin', 4096)
    validate_image(image)
    validate_board_image(board,version,image)
    check_partitions(parts)
    if not ((version + '\0').encode('ascii') in image or (version + '@').encode('ascii') in image):
        raise ValueError('Version not found in compiled firmware; rebuild before packaging')
    manifest = dict(
        schema=1, board=board, chip='esp32s3', version=version,
        flashBytes=FLASH_SIZE, appOffset=APP_OFFSET, appBytes=APP_SIZE,
        firmwareSha256=sha(image), partitionsSha256=sha(parts),
    )
    output.parent.mkdir(parents=True, exist_ok=True)
    # Replace a previous package only after the new one has passed the exact
    # Stage 10A validator; a failed build cannot leave a malformed release.
    with tempfile.NamedTemporaryFile(dir=output.parent, prefix='.epfw-', suffix='.tmp', delete=False) as file:
        temp = Path(file.name)
    try:
        with zipfile.ZipFile(temp, 'w', zipfile.ZIP_DEFLATED) as archive:
            archive.writestr('manifest.json', json.dumps(manifest, indent=2))
            archive.writestr('firmware.bin', image)
            archive.writestr('partitions.bin', parts)
        loaded, validated, _ = load_package(temp)
        if loaded != manifest or validated != image:
            raise ValueError('Package round-trip mismatch')
        os.replace(temp, output)
    finally:
        temp.unlink(missing_ok=True)
    print(f'Package: {output.resolve()}')
    print(f'Firmware: {version} | {board} | ESP32-S3')
    print(f'Application: {len(image):,} / {APP_SIZE:,} bytes ({len(image) / APP_SIZE:.1%})')
    print(f'Available application headroom: {APP_SIZE - len(image):,} bytes')
    print('SD storage: separate; not included in application space')
    print(f'Package SHA-256: {sha(output.read_bytes())}')
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('build', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--version', required=True)
    parser.add_argument('--board',choices=BOARDS,default=BOARD)
    args = parser.parse_args()
    try:
        make_package(args.build, args.output, args.version,args.board)
    except (OSError, ValueError, zipfile.BadZipFile) as exc:
        parser.exit(1, f'Packaging failed: {exc}\n')


if __name__ == '__main__':
    main()
