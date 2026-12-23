"""EmojiPad app-only update gate. All chip operations use official esptool v5 API.
One serial session from eFuse MAC read through verify; no rediscovery/reopen.
"""
import argparse
import hashlib
import io
import json
import re
import struct
import sys
import zipfile
from pathlib import Path

BOARD = 'JC4827W543C'  # legacy default
BOARD_R = 'JC4827W543R'
BOARDS = (BOARD, BOARD_R)
APP_OFFSET = 0x10000
APP_SIZE = 0x300000
FLASH_SIZE = 0x400000
PART_OFFSET = 0x8000


def sha(data):
    return hashlib.sha256(data).hexdigest()


def check_partitions(raw):
    if not 32 <= len(raw) <= 4096 or len(raw) % 32:
        raise ValueError('Invalid partition table length')
    entries = []
    md5_ok = False
    for i in range(0, len(raw), 32):
        entry = raw[i:i+32]
        if entry[:2] == b'\xeb\xeb':
            if entry[2:16] != b'\xff'*14 or entry[16:] != hashlib.md5(raw[:i]).digest():
                raise ValueError('Invalid partition table MD5')
            if any(b != 255 for b in raw[i+32:]):
                raise ValueError('Unexpected bytes after partition MD5')
            md5_ok = True
            break
        if entry[:2] != b'\xaa\x50':
            raise ValueError('Invalid partition entry')
        typ, sub, offset, size = struct.unpack_from('<BBII', entry, 2)
        if not size or offset < 0x9000 or offset + size > FLASH_SIZE:
            raise ValueError('Partition out of flash bounds')
        if any(offset < o+s and o < offset+size for _,_,o,s in entries):
            raise ValueError('Overlapping partitions')
        entries.append((typ, sub, offset, size))
    if not md5_ok or [e for e in entries if e[0] == 0] != [(0, 0, APP_OFFSET, APP_SIZE)]:
        # Arduino huge_app uses OTA_0 (0x10) rather than factory in some cores.
        if not md5_ok or [e for e in entries if e[0] == 0] != [(0, 0x10, APP_OFFSET, APP_SIZE)]:
            raise ValueError('Expected single 3 MiB application at 0x10000')
    return raw.ljust(4096, b'\xff')


def validate_image(image):
    if not 256 <= len(image) <= APP_SIZE or image[0] != 0xe9 or int.from_bytes(image[12:14], 'little') != 9:
        raise ValueError('Expected ESP32-S3 application image within 3 MiB slot')
    if image[32:36] != b'\x32\x54\xcd\xab':
        raise ValueError('Not an ESP-IDF application image (app descriptor missing)')


def numeric_version(version):
    if not isinstance(version,str) or len(version)>8 or not re.fullmatch(r'(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)',version):
        return None
    parts=tuple(map(int,version.split('.')))
    return parts if parts >= (10,17,0) and max(parts)<=65535 else None

def board_for_version(version):
    if numeric_version(version) is not None:
        return None  # numeric releases require explicit manifest and binary board marker
    if not isinstance(version,str) or len(version)>8:
        raise ValueError('Invalid version')
    m=re.fullmatch(r'10\.(13|14|15|16)([A-Z])?(0|[1-9][0-9]*)?(-R)?',version)
    if not m or (m[3] is not None and m[2] is None):
        raise ValueError('Invalid or unsupported legacy version')
    if m[4] and (int(m[1]),m[2] or '')<(15,'C'):
        raise ValueError('Unsupported legacy R firmware')
    return BOARD_R if m[4] else BOARD

def validate_board_image(board, version, image):
    legacy_board=board_for_version(version)
    if board not in BOARDS or (legacy_board is not None and board != legacy_board):
        raise ValueError('Board does not match firmware version')
    marker = ('EMOJIPAD_BOARD:'+board+'\0').encode('ascii')
    other = ('EMOJIPAD_BOARD:'+(BOARD_R if board==BOARD else BOARD)+'\0').encode('ascii')
    if other in image:
        raise ValueError('Wrong board marker in image')
    # New dual-board releases must carry an explicit marker, even for C.
    # Old Stage 10.13–10.15B packages were C-only and lack it.
    legacy = board == BOARD and re.fullmatch(r'10\.(?:1[34][A-Za-z0-9]*|15(?:[AB][0-9]*)?)',version)
    if not legacy and marker not in image:
        raise ValueError('Expected compiled board marker missing')


def load_package(path, expected_hash=None):

    p = Path(path)
    if p.stat().st_size > 5*1024*1024:
        raise ValueError('Package too large')
    with p.open('rb') as stream:
        blob = stream.read(5*1024*1024 + 1)
    if len(blob) > 5*1024*1024:
        raise ValueError('Package too large')
    if expected_hash and sha(blob) != expected_hash:
        raise ValueError('Package changed since selection')
    with zipfile.ZipFile(io.BytesIO(blob)) as z:
        if sorted(z.namelist()) != ['firmware.bin', 'manifest.json', 'partitions.bin']:
            raise ValueError('Unexpected package entries')
        limits = {'manifest.json':4096, 'firmware.bin':APP_SIZE, 'partitions.bin':4096}
        for n, size in limits.items():
            if z.getinfo(n).file_size > size:
                raise ValueError('Oversized package entry')
        m = json.loads(z.read('manifest.json'))
        image, parts = z.read('firmware.bin'), z.read('partitions.bin')
    if m.get('schema') != 1 or m.get('board') not in BOARDS or m.get('chip') != 'esp32s3' or m.get('flashBytes') != FLASH_SIZE or m.get('appOffset') != APP_OFFSET or m.get('appBytes') != APP_SIZE:
        raise ValueError('Incompatible board or flash layout')
    if m.get('firmwareSha256') != sha(image) or m.get('partitionsSha256') != sha(parts):
        raise ValueError('Package checksum mismatch')
    validate_image(image)
    validate_board_image(m['board'],m.get('version'),image)
    # Version is embedded by firmware_build.h into the diagnostic response.
    if not ((m['version']+'\0').encode('ascii') in image or (m['version']+'@').encode('ascii') in image):
        raise ValueError('Manifest version not found in firmware')
    return m, image, check_partitions(parts)


def update(port, mac, package, package_hash, write, expected_board=None):
    m, image, partitions = load_package(package, package_hash)
    if expected_board is None: expected_board=BOARD  # preserve C-only legacy direct invocation
    if expected_board not in BOARDS or m['board'] != expected_board:
        raise ValueError('Package does not match expected physical board; no serial open')
    if not re.fullmatch(r'COM[1-9][0-9]*', port) or not re.fullmatch(r'[0-9A-F]{12}', mac):
        raise ValueError('Explicit verified COM and MAC required')
    from esptool.cmds import connect_esp, run_stub, attach_flash, read_flash, write_flash, verify_flash, reset_chip
    with connect_esp(port=port, chip='esp32s3', before='no-reset', connect_attempts=3) as rom:
        actual = bytes(rom.read_mac()).hex().upper()
        print('ROM MAC:', actual, flush=True)
        if actual != mac or rom.CHIP_NAME != 'ESP32-S3':
            raise ValueError('ROM chip or MAC mismatch; no flash write')
        # The application-only writer is also incompatible with protected flash.
        # Check before uploading a stub or performing flash I/O; unknown state fails closed.
        if rom.get_secure_boot_enabled() or rom.get_flash_encryption_enabled():
            raise ValueError('Secure boot / flash encryption enabled; application update refused')
        esp = run_stub(rom)
        attach_flash(esp)
        if (esp.flash_id() >> 16) & 0xff != 0x16:
            raise ValueError('Expected 4 MiB SPI flash; no flash write')
        current = read_flash(esp, PART_OFFSET, 4096)
        if current != partitions:
            raise ValueError('Physical partition table differs from release; no flash write')
        if bytes(esp.read_mac()).hex().upper() != mac:
            raise ValueError('MAC changed; no flash write')
        print('VERIFIED: exact MAC, flash size and partition table', flush=True)
        if write:
            print('WRITING APPLICATION ONLY', flush=True)
            write_flash(esp, [(APP_OFFSET, image)], flash_size='keep', flash_mode='keep', flash_freq='keep')
            verify_flash(esp, [(APP_OFFSET, image)])
            print('FLASH VERIFIED', flush=True)
        else:
            print('VERIFY ONLY: no flash write', flush=True)
        reset_chip(esp, 'watchdog-reset')
    print('EMOJIPAD_SUCCESS', flush=True)


def main():
    p=argparse.ArgumentParser()
    p.add_argument('mode',choices=['inspect','verify','flash','factory-inspect','factory-flash'])
    p.add_argument('package'); p.add_argument('--sha256'); p.add_argument('--port'); p.add_argument('--mac'); p.add_argument('--board', choices=BOARDS)
    p.add_argument('--replace-existing', action='store_true')
    a=p.parse_args()
    if a.replace_existing and a.mode != 'factory-flash': p.error('Replacement is factory-only')
    if a.mode == 'factory-inspect':
        from factory_package import load_factory
        m,_=load_factory(a.package,a.sha256)
        print('VERSION='+m['version']); print('BOARD='+m['board']); print('EMOJIPAD_SUCCESS')
        return
    if a.mode == 'factory-flash':
        from factory_package import provision
        if not all((a.sha256,a.port,a.mac,a.board)): p.error('Exact package hash, board, COM, MAC required')
        provision(a.port,a.mac,a.package,a.sha256,a.board,a.replace_existing)
        return
    if a.mode=='inspect':
        m,_,_=load_package(a.package,a.sha256)
        print('VERSION='+m['version']); print('BOARD='+m['board']); print('EMOJIPAD_SUCCESS')
    else:
        if not a.sha256 or not a.port or not a.mac:
            p.error('package hash, explicit port and MAC required')
        if not a.board: p.error('Explicit expected board required with updated helper')
        update(a.port,a.mac,a.package,a.sha256,a.mode=='flash',a.board)

if __name__=='__main__':
    try: main()
    except Exception as e:
        print('STOPPED: '+str(e),file=sys.stderr,flush=True)
        sys.exit(1)
