"""Synthetic factory packages; verify publication copies and validation only."""
import hashlib
import importlib.util
import os
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
from verified_flash import APP_OFFSET, APP_SIZE, sha
from factory_package import load_factory

spec=importlib.util.spec_from_file_location('factory_build',Path(__file__).resolve().parents[1]/'Build-FactoryImages.py')
build=importlib.util.module_from_spec(spec)
spec.loader.exec_module(build)

def package(stage,board,version):
    name=f'EmojiPad-{board}.epfactory'
    with tempfile.TemporaryDirectory() as scratch:
        inputs=Path(scratch)
        def entry(t,s,o,n):return struct.pack('<HBBII16sI',0x50aa,t,s,o,n,b'test',0)
        parts=entry(1,2,0x9000,0x5000)+entry(1,0,0xe000,0x2000)+entry(0,0x10,APP_OFFSET,APP_SIZE)
        parts+=b'\xeb\xeb'+b'\xff'*14+hashlib.md5(parts).digest()
        boot=bytearray(512);boot[0]=0xe9;boot[12]=9
        image=bytearray(512);image[0]=0xe9;image[12]=9;image[32:36]=b'\x32\x54\xcd\xab'
        v=(version+'\0').encode();image[64:64+len(v)]=v
        marker=('EMOJIPAD_BOARD:'+board+'\0').encode();image[128:128+len(marker)]=marker
        for n,data in {'bootloader.bin':boot,'partitions.bin':parts,'boot_app0.bin':b'\x01'*8192,'firmware.bin':image}.items():
            (inputs/n).write_bytes(data)
        build.make_factory(inputs,stage/name,board,version)
    return name

class PublicationTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.root=Path(self.tmp.name)
        self.stage=self.root/'private';self.stage.mkdir(mode=0o700)
        self.output=self.root/'output';self.output.mkdir()
        self.expected={}
        for board,version in [('JC4827W543C','10.15C'),('JC4827W543R','10.15C-R')]:
            name=package(self.stage,board,version)
            self.expected[name]=(board,version)
    def tearDown(self):self.tmp.cleanup()
    def test_fresh_siblings_preserve_validated_bytes(self):
        original=os.replace
        calls=[]
        def replace(src,dst):
            self.assertEqual(src.parent,self.output)
            self.assertEqual(dst.parent,self.output)
            self.assertTrue(src.name.startswith('.publish-'))
            calls.append((src,dst))
            original(src,dst)
        with patch.object(build.os,'replace',side_effect=replace):
            build.publish_validated(self.stage,self.output,self.expected)
        self.assertEqual(len(calls),2)
        for name,(board,version) in self.expected.items():
            source=(self.stage/name).read_bytes()
            self.assertEqual((self.output/name).read_bytes(),source)
            m,_=load_factory(self.output/name,sha(source))
            self.assertEqual((m['board'],m['version']),(board,version))
        self.assertEqual({p.name for p in self.output.iterdir()},set(self.expected))
    def test_bad_second_copy_keeps_old_releases_and_removes_temps(self):
        for name in self.expected:(self.output/name).write_bytes(b'old')
        (self.stage/list(self.expected)[1]).write_bytes(b'bad')
        with self.assertRaises(Exception):
            build.publish_validated(self.stage,self.output,self.expected)
        self.assertEqual({p.name for p in self.output.iterdir()},set(self.expected))
        for name in self.expected:self.assertEqual((self.output/name).read_bytes(),b'old')
if __name__=='__main__':unittest.main()
