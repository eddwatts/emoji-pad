"""Explicit factory provisioning. Never used by the normal app-only updater."""
import hashlib
import io
import json
import re
import struct
import zipfile
from pathlib import Path
from verified_flash import (BOARDS, APP_SIZE, APP_OFFSET, FLASH_SIZE, sha,
                            check_partitions, validate_image, validate_board_image)

# The pinned Arduino huge_app build produces these exact upload segments.
LAYOUT = {'bootloader.bin': (0x0, 0x8000),
          'partitions.bin': (0x8000, 0x1000),
          'boot_app0.bin': (0xe000, 0x2000),
          'firmware.bin': (APP_OFFSET, APP_SIZE)}
MAX_PACKAGE = 5 * 1024 * 1024

def load_factory(path, expected_hash=None):
    p = Path(path)
    if p.suffix.lower() != '.epfactory':
        raise ValueError('Factory provisioning requires .epfactory')
    with p.open('rb') as f:
        blob = f.read(MAX_PACKAGE + 1)
    if len(blob) > MAX_PACKAGE or (expected_hash and sha(blob) != expected_hash):
        raise ValueError('Oversized or changed factory package')
    with zipfile.ZipFile(io.BytesIO(blob)) as z:
        if sorted(z.namelist()) != sorted([*LAYOUT, 'manifest.json']):
            raise ValueError('Unexpected or duplicate factory entries')
        if z.getinfo('manifest.json').file_size > 4096:
            raise ValueError('Oversized manifest')
        m = json.loads(z.read('manifest.json'))
        files = {}
        for name, (_, limit) in LAYOUT.items():
            if not 0 < z.getinfo(name).file_size <= limit:
                raise ValueError('Invalid segment length: '+name)
            files[name] = z.read(name)
    if (m.get('schema') != 1 or m.get('kind') != 'factory' or
        m.get('board') not in BOARDS or m.get('chip') != 'esp32s3' or
        m.get('flashBytes') != FLASH_SIZE):
        raise ValueError('Invalid factory manifest')
    segments = [{'file': n, 'offset': offset, 'sha256': sha(files[n]), 'bytes': len(files[n])}
                for n, (offset, _) in LAYOUT.items()]
    if m.get('segments') != segments:
        raise ValueError('Factory segment offsets, lengths or checksums mismatch')
    boot = files['bootloader.bin']
    if len(boot) < 256 or boot[0] != 0xe9 or int.from_bytes(boot[12:14], 'little') != 9:
        raise ValueError('Expected ESP32-S3 bootloader')
    parts = files['partitions.bin']
    check_partitions(parts)
    if not any(struct.unpack_from('<BBII', parts, i+2) == (1, 0, 0xe000, 0x2000)
               for i in range(0, len(parts), 32) if parts[i:i+2] == b'\xaa\x50'):
        raise ValueError('Expected Arduino OTA initial-data partition at 0xe000')
    if len(files['boot_app0.bin']) != 0x2000:
        raise ValueError('Unexpected Arduino OTA initial-data length')
    image = files['firmware.bin']
    validate_image(image)
    validate_board_image(m['board'], m['version'], image)
    if ('EMOJIPAD_BOARD:'+m['board']+'\0').encode('ascii') not in image:
        raise ValueError('Factory image requires an explicit physical board marker')
    if not any((m['version']+s).encode('ascii') in image for s in ('\0','@')):
        raise ValueError('Factory firmware version missing')
    return m, [(offset, files[name]) for name, (offset, _) in LAYOUT.items()]

def provision(port, mac, package, package_hash, board, replace_existing=False):
    m, segments = load_factory(package, package_hash)
    if board != m['board'] or not re.fullmatch(r'COM[1-9][0-9]{0,5}', port) or not re.fullmatch(r'[0-9A-F]{12}', mac):
        raise ValueError('Exact physical board, COM and MAC required')
    from esptool.cmds import (connect_esp, run_stub, attach_flash, read_flash, erase_flash,
                              write_flash, verify_flash, reset_chip)
    with connect_esp(port=port, chip='esp32s3', before='no-reset', connect_attempts=3) as rom:
        actual = bytes(rom.read_mac()).hex().upper()
        print('ROM MAC:', actual, flush=True)
        if actual != mac or rom.CHIP_NAME != 'ESP32-S3':
            raise ValueError('ROM chip or MAC mismatch; no flash write')
        # Fail closed if any security status is unavailable. Never force writes.
        if rom.get_secure_boot_enabled() or rom.get_flash_encryption_enabled():
            raise ValueError('Secure boot / flash encryption enabled; factory provisioning refused')
        esp = run_stub(rom)
        attach_flash(esp)
        if (esp.flash_id() >> 16) & 0xff != 0x16:
            raise ValueError('Expected 4 MiB SPI flash; no flash write')
        print('READING FLASH: checking for existing firmware', flush=True)
        current = read_flash(esp, 0, FLASH_SIZE)
        if len(current) != FLASH_SIZE:
            raise ValueError('Incomplete flash read; no write')
        blank = current == b'\xff' * FLASH_SIZE
        if not blank:
            lower = current.lower()
            if any(marker in lower for marker in (b'emojipad', b'mini-ipmi', b'miniipmi', b'mini_ipmi')):
                raise ValueError('Existing EmojiPad or PC Control firmware marker; use normal update/recovery')
            if not replace_existing:
                raise ValueError('Flash is not blank. No write; if this is your new board with demo firmware, repeat with explicit replacement permission.')
        del current
        if bytes(esp.read_mac()).hex().upper() != mac:
            raise ValueError('MAC changed; no flash write')
        if not blank:
            print('ERASING EXISTING INTERNAL FLASH', flush=True)
            erase_flash(esp)
        print('WRITING FACTORY IMAGE', flush=True)
        write_flash(esp, segments, flash_size='keep', flash_mode='keep', flash_freq='keep')
        verify_flash(esp, segments)
        print('FLASH VERIFIED', flush=True)
        reset_chip(esp, 'watchdog-reset')
    print('EMOJIPAD_SUCCESS', flush=True)
