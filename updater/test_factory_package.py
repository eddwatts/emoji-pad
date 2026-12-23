"""Synthetic image / esptool mocks only. Never use these test images on hardware."""
import hashlib,json,struct,sys,tempfile,types,unittest,zipfile
from pathlib import Path
from unittest.mock import patch
from factory_package import *
from verified_flash import load_package

def entry(t,s,o,n):
    return struct.pack('<HBBII16sI',0x50aa,t,s,o,n,b'test',0)

class FactoryTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.path=Path(self.tmp.name)/'test.epfactory'
        self.board='JC4827W543R';self.version='10.15C-R'
        self.mac='102030405060';self.actual=self.mac;self.capacity=0x1640ef
        self.secure=False;self.encrypted=False
        self.flash=b'\xff'*FLASH_SIZE;self.calls=[]
        p=entry(1,2,0x9000,0x5000)+entry(1,0,0xe000,0x2000)+entry(0,0x10,APP_OFFSET,APP_SIZE)
        p+=b'\xeb\xeb'+b'\xff'*14+hashlib.md5(p).digest()
        boot=bytearray(512);boot[0]=0xe9;boot[12]=9
        app=bytearray(512);app[0]=0xe9;app[12]=9;app[32:36]=b'\x32\x54\xcd\xab'
        b=(self.version+'\0').encode();app[64:64+len(b)]=b
        b=('EMOJIPAD_BOARD:'+self.board+'\0').encode();app[128:128+len(b)]=b
        self.files={'bootloader.bin':bytes(boot),'partitions.bin':p,'boot_app0.bin':b'\x01'*8192,'firmware.bin':bytes(app)}
        self.package()
    def tearDown(self):self.tmp.cleanup()
    def package(self, mutate=None, extra=None):
        self.m=dict(schema=1,kind='factory',chip='esp32s3',board=self.board,version=self.version,flashBytes=FLASH_SIZE,
                    segments=[dict(file=n,offset=o,bytes=len(self.files[n]),sha256=sha(self.files[n])) for n,(o,_) in LAYOUT.items()])
        if mutate:mutate(self.m)
        with zipfile.ZipFile(self.path,'w',zipfile.ZIP_DEFLATED) as z:
            z.writestr('manifest.json',json.dumps(self.m))
            for n,b in self.files.items():z.writestr(n,b)
            if extra:z.writestr(extra,b'test')
    def run_provision(self,replace=False,board=None):
        t=self
        class Rom:
            CHIP_NAME='ESP32-S3'
            def __enter__(self):t.calls.append('open');return self
            def __exit__(self,*a):t.calls.append('close')
            def read_mac(self):return bytes.fromhex(t.actual)
            def get_secure_boot_enabled(self):return t.secure
            def get_flash_encryption_enabled(self):return t.encrypted
            def flash_id(self):return t.capacity
        cmds=types.ModuleType('esptool.cmds')
        cmds.connect_esp=lambda **kw:Rom()
        cmds.run_stub=lambda r:r
        cmds.attach_flash=lambda r:None
        cmds.read_flash=lambda r,o,n:t.flash
        cmds.erase_flash=lambda r:t.calls.append('erase')
        cmds.write_flash=lambda r,items,**kw:t.calls.append(('write',[o for o,_ in items]))
        cmds.verify_flash=lambda r,items:t.calls.append(('verify',[o for o,_ in items]))
        cmds.reset_chip=lambda r,mode:t.calls.append('reset')
        with patch.dict(sys.modules,{'esptool':types.ModuleType('esptool'),'esptool.cmds':cmds}):
            provision('COM7',self.mac,self.path,sha(self.path.read_bytes()),board or self.board,replace)
    def no_write(self,pattern,replace=False,board=None):
        with self.assertRaisesRegex(ValueError,pattern):self.run_provision(replace,board)
        self.assertFalse(any(c=='erase' or isinstance(c,tuple) or c=='reset' for c in self.calls))
    def test_blank(self):
        self.run_provision()
        addresses=[0,0x8000,0xe000,APP_OFFSET]
        self.assertEqual(self.calls,['open',('write',addresses),('verify',addresses),'reset','close'])
    def test_demo_needs_consent(self):
        self.flash=b'demo'+self.flash[4:]
        self.no_write('not blank')
    def test_demo_replace(self):
        self.flash=b'demo'+self.flash[4:];self.run_provision(True)
        self.assertEqual(self.calls[0:2],['open','erase'])
    def test_existing_pad(self):
        self.flash=b'EmojiPad'+self.flash[8:];self.no_write('Existing EmojiPad',True)
    def test_existing_mini_ipmi(self):
        self.flash=b'Mini-IPMI'+self.flash[9:];self.no_write('PC Control',True)
    def test_wrong_board(self):self.no_write('Exact physical board',board='JC4827W543C');self.assertEqual(self.calls,[])
    def test_wrong_mac(self):self.actual='102030405061';self.no_write('MAC mismatch',True)
    def test_wrong_capacity(self):self.capacity=0x1740ef;self.no_write('4 MiB',True)
    def test_secure(self):self.secure=True;self.no_write('Secure boot',True)
    def test_encrypted(self):self.encrypted=True;self.no_write('Secure boot',True)
    def test_partial_read(self):self.flash=b'\xff'*4096;self.no_write('Incomplete flash read',True)
    def test_offset(self):self.package(lambda m:m['segments'][0].update(offset=0x1000));self.no_write('offsets')
    def test_hash(self):self.package(lambda m:m['segments'][0].update(sha256='0'*64));self.no_write('checksums')
    def test_extra(self):self.package(extra='evil.bin');self.no_write('Unexpected')
    def test_wrong_image(self):
        self.files['bootloader.bin']=b'\x00'*512;self.package();self.no_write('bootloader')
    def test_app_only_rejects_factory(self):
        with self.assertRaisesRegex(ValueError,'Unexpected package entries'):load_package(self.path)
    def test_changed_package(self):
        with self.assertRaisesRegex(ValueError,'changed'):load_factory(self.path,'0'*64)
    def test_c(self):
        self.board='JC4827W543C';self.version='10.15C'
        self.files['firmware.bin']=self.files['firmware.bin'].replace(b'10.15C-R\0',b'10.15C\0\0\0').replace(b'EMOJIPAD_BOARD:JC4827W543R\0',b'EMOJIPAD_BOARD:JC4827W543C\0')
        self.package();self.run_provision()
    def test_wrong_boot_partition(self):
        p=entry(1,2,0x9000,0x5000)+entry(0,0x10,APP_OFFSET,APP_SIZE)
        p+=b'\xeb\xeb'+b'\xff'*14+hashlib.md5(p).digest()
        self.files['partitions.bin']=p;self.package();self.no_write('OTA initial-data')
if __name__=='__main__':unittest.main()
