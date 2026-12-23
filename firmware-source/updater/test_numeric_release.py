"""Synthetic upgrade packages are made from the exact validated factory segments."""
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from test_factory_publish import package
from factory_package import load_factory, LAYOUT
from verified_flash import load_package, validate_board_image, board_for_version, numeric_version

class NumericReleaseTests(unittest.TestCase):
    def test_versions(self):
        for version in ('10.17.0','10.17.10','11.0.0'):
            self.assertIsNotNone(numeric_version(version))
            self.assertIsNone(board_for_version(version))
        for version in ('10.17','10.17A','10.17.0-R','10.017.0','10.17.001','10.17.0.1','10.16.2'):
            self.assertIsNone(numeric_version(version))
            with self.assertRaises(ValueError):board_for_version(version)
    def test_wrong_marker(self):
        c=b'EMOJIPAD_BOARD:JC4827W543C\0'
        validate_board_image('JC4827W543C','10.17.0',c)
        for data in (c,b''):
            with self.assertRaises(ValueError):validate_board_image('JC4827W543R','10.17.0',data)
    def test_package_both_from_factory(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);incoming=root/'incoming';incoming.mkdir();output=root/'output'
            header=Path(__file__).resolve().parents[1]/"firmware/include/firmware_build.h"
            version=re.search(r'(?m)^#define EMOJIPAD_BASE_VERSION "([^"]+)"',header.read_text()).group(1)
            for board in ('JC4827W543C','JC4827W543R'):
                package(incoming,board,version)
            script=Path(__file__).resolve().parents[1]/'Build-FactoryImages.py'
            cmd=[sys.executable,str(script),'--existing',str(incoming),'--output',str(output)]
            subprocess.run(cmd,check=True,capture_output=True)
            self.assertEqual((output/'version.txt').read_text().strip(),version)
            for board in ('JC4827W543C','JC4827W543R'):
                m,segments=load_factory(output/f'EmojiPad-{board}.epfactory')
                app, image, parts=load_package(output/f'EmojiPad-{board}.epfw')
                self.assertEqual((app['board'],app['version']),(board,version))
                self.assertEqual(image,dict(segments)[LAYOUT['firmware.bin'][0]])
                self.assertEqual(parts,dict(segments)[LAYOUT['partitions.bin'][0]].ljust(4096,b'\xff'))
            old=(output/'EmojiPad-JC4827W543C.epfw').read_bytes()
            package(incoming,'JC4827W543R','10.16B-R')
            self.assertNotEqual(subprocess.run(cmd,capture_output=True).returncode,0)
            self.assertEqual((output/'EmojiPad-JC4827W543C.epfw').read_bytes(),old)
if __name__=='__main__':unittest.main()
