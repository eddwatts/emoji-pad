"""Synthetic packaging tests, never create a distributable firmware image."""
import hashlib
import struct
import tempfile
import unittest
from pathlib import Path
import zipfile

from make_package import make_package
from verified_flash import APP_SIZE, BOARD, BOARD_R, FLASH_SIZE, load_package, sha


def entry(typ, sub, offset, size):
    return struct.pack('<HBBII16sI', 0x50aa, typ, sub, offset, size, b'test', 0)


class PackageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.out = self.root / 'test.epfw'
        self.image = bytearray(512)
        self.image[0] = 0xe9
        self.image[12] = 9
        self.image[32:36] = b'\x32\x54\xcd\xab'
        self.image[70:77] = b'10.15B\0'
        self.parts = entry(1, 2, 0x9000, 0x5000) + entry(0, 0x10, 0x10000, APP_SIZE)
        self.parts += b'\xeb\xeb' + b'\xff' * 14 + hashlib.md5(self.parts).digest()
        (self.root / 'firmware.bin').write_bytes(self.image)
        (self.root / 'partitions.bin').write_bytes(self.parts)

    def tearDown(self):
        self.temp.cleanup()

    def test_compatible(self):
        make_package(self.root, self.out, '10.15B')
        manifest, image, _ = load_package(self.out, sha(self.out.read_bytes()))
        self.assertEqual((manifest['version'], manifest['board']), ('10.15B', BOARD))
        self.assertEqual((manifest['appBytes'], manifest['flashBytes']), (APP_SIZE, FLASH_SIZE))
        self.assertEqual(image, self.image)
        with zipfile.ZipFile(self.out) as archive:
            self.assertEqual(sorted(archive.namelist()), ['firmware.bin', 'manifest.json', 'partitions.bin'])

    def test_both_board_packages(self):
        for board,version in [(BOARD,'10.15C'),(BOARD_R,'10.15C-R')]:
            self.image[70:100]=bytes(30)
            v=(version+'\0').encode()
            self.image[70:70+len(v)]=v
            b=('EMOJIPAD_BOARD:'+board+'\0').encode()
            self.image[120:120+len(b)]=b
            (self.root / 'firmware.bin').write_bytes(self.image)
            out=self.root / (board+'.epfw')
            make_package(self.root,out,version,board)
            m,_,_=load_package(out)
            self.assertEqual((m['board'],m['version']),(board,version))
        with self.assertRaisesRegex(ValueError,'Wrong board marker'):
            make_package(self.root,self.out,'10.15C',BOARD)
        self.assertFalse(self.out.exists())

    def test_stale_image(self):
        with self.assertRaisesRegex(ValueError, 'Version not found'):
            make_package(self.root, self.out, '10.15A')
        self.assertFalse(self.out.exists())

    def test_oversized_image(self):
        with (self.root / 'firmware.bin').open('ab') as f:
            f.truncate(APP_SIZE + 1)
        with self.assertRaisesRegex(ValueError, 'exceeds'):
            make_package(self.root, self.out, '10.15B')
        self.assertFalse(self.out.exists())

    def test_wrong_partition(self):
        (self.root / 'partitions.bin').write_bytes(b'\xff' * 32)
        with self.assertRaises(ValueError):
            make_package(self.root, self.out, '10.15B')
        self.assertFalse(self.out.exists())

    def test_previous_release_preserved_on_failure(self):
        make_package(self.root, self.out, '10.15B')
        previous = self.out.read_bytes()
        (self.root / 'firmware.bin').write_bytes(b'wrong image')
        with self.assertRaises(ValueError):
            make_package(self.root, self.out, '10.15B')
        self.assertEqual(previous, self.out.read_bytes())

    def test_wrong_chip(self):
        self.image[12] = 0
        (self.root / 'firmware.bin').write_bytes(self.image)
        with self.assertRaisesRegex(ValueError, 'ESP32-S3'):
            make_package(self.root, self.out, '10.15B')
        self.assertFalse(self.out.exists())


if __name__ == '__main__':
    unittest.main()
