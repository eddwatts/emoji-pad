import hashlib, json, struct, sys, tempfile, types, unittest, zipfile
from pathlib import Path
from unittest.mock import patch
from verified_flash import *

def entry(typ,sub,offset,size):
    return struct.pack('<HBBII16sI',0x50aa,typ,sub,offset,size,b'test',0)

class VerifiedFlashTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.path=Path(self.tmp.name)/'test.epfw'
        self.parts=entry(1,2,0x9000,0x5000)+entry(0,0x10,0x10000,APP_SIZE)
        self.parts+=b'\xeb\xeb'+b'\xff'*14+hashlib.md5(self.parts).digest()
        self.image=bytearray(512); self.image[0]=0xe9;self.image[12]=9;self.image[32:36]=b'\x32\x54\xcd\xab';self.image[70:77]=b'10.14B\0'; self.image=bytes(self.image)
        self.m=dict(schema=1,board=BOARD,chip='esp32s3',version='10.14B',flashBytes=FLASH_SIZE,appOffset=APP_OFFSET,appBytes=APP_SIZE,firmwareSha256=sha(self.image),partitionsSha256=sha(self.parts))
        self.package(); self.mac='102030405060';self.actual=self.mac;self.current=check_partitions(self.parts);self.events=[];self.flash_id=0x1640ef;self.secure_boot=False;self.encrypted=False
    def tearDown(self):self.tmp.cleanup()
    def package(self):
        with zipfile.ZipFile(self.path,'w') as z:
            z.writestr('manifest.json',json.dumps(self.m));z.writestr('firmware.bin',self.image);z.writestr('partitions.bin',self.parts)
    def run_update(self,write=True,board=BOARD):
        test=self
        class Rom:
            CHIP_NAME='ESP32-S3'
            def __enter__(self):test.events.append('open');return self
            def __exit__(self,*args):test.events.append('close')
            def read_mac(self):return tuple(bytes.fromhex(test.actual))
            def flash_id(self):return test.flash_id
            def get_secure_boot_enabled(self):return test.secure_boot
            def get_flash_encryption_enabled(self):return test.encrypted
        rom=Rom(); cmds=types.ModuleType('esptool.cmds')
        def connect_esp(**kw):
            self.assertEqual(kw['port'],'COM7');self.assertEqual(kw['before'],'no-reset');return rom
        cmds.connect_esp=connect_esp;cmds.run_stub=lambda x:(self.assertFalse(self.secure_boot or self.encrypted),x)[1];cmds.attach_flash=lambda x:None;cmds.read_flash=lambda x,a,n:self.current
        cmds.write_flash=lambda x,items,**kw:self.events.append(('write',items));cmds.verify_flash=lambda x,items:self.events.append(('verify',items));cmds.reset_chip=lambda x,mode:self.events.append('reset')
        with patch.dict(sys.modules,{'esptool':types.ModuleType('esptool'),'esptool.cmds':cmds}):update('COM7',self.mac,self.path,sha(self.path.read_bytes()),write,board)
    def test_valid(self):self.run_update();self.assertEqual(self.events,['open',('write',[(APP_OFFSET,self.image)]),('verify',[(APP_OFFSET,self.image)]),'reset','close'])
    def test_verify_only(self):self.run_update(False);self.assertEqual(self.events,['open','reset','close'])
    def test_secure_boot_refused_before_stub(self):
        self.secure_boot=True
        with self.assertRaisesRegex(ValueError,'Secure boot / flash encryption'):self.run_update()
        self.assertEqual(self.events,['open','close'])
    def test_encrypted_flash_refused_before_stub(self):
        self.encrypted=True
        with self.assertRaisesRegex(ValueError,'Secure boot / flash encryption'):self.run_update()
        self.assertEqual(self.events,['open','close'])
    def test_wrong_mac(self):
        self.actual='102030405061'
        with self.assertRaisesRegex(ValueError,'MAC mismatch'):self.run_update()
        self.assertEqual(self.events,['open','close'])
    def test_wrong_partitions(self):
        self.current=b'\xff'*4096
        with self.assertRaisesRegex(ValueError,'partition table differs'):self.run_update()
        self.assertEqual(self.events,['open','close'])
    def test_wrong_flash_size(self):
        self.flash_id=0x1740ef
        with self.assertRaisesRegex(ValueError,'4 MiB'):self.run_update()
        self.assertEqual(self.events,['open','close'])
    def test_corrupt_package(self):
        self.image+=b'x';self.package()
        with self.assertRaisesRegex(ValueError,'checksum'):self.run_update()
        self.assertEqual(self.events,[])
    def test_package_changed(self):
        with self.assertRaisesRegex(ValueError,'changed'):load_package(self.path,'0'*64)
    def variant(self,board,version,marker=None):
        im=bytearray(self.image)
        im[70:100]=bytes(30)
        v=(version+'\0').encode()
        im[70:70+len(v)]=v
        if marker:
            b=('EMOJIPAD_BOARD:'+marker+'\0').encode()
            im[120:120+len(b)]=b
        self.image=bytes(im)
        self.m.update(board=board,version=version,firmwareSha256=sha(self.image))
        self.package()
    def test_resistive_package(self):
        self.variant(BOARD_R,'10.15C-R',BOARD_R)
        self.run_update(board=BOARD_R)
        self.assertEqual(self.events,['open',('write',[(APP_OFFSET,self.image)]),('verify',[(APP_OFFSET,self.image)]),'reset','close'])
    def test_resistive_rejected_on_c(self):
        self.variant(BOARD_R,'10.15C-R',BOARD_R)
        with self.assertRaisesRegex(ValueError,'expected physical board'):self.run_update()
        self.assertEqual(self.events,[])
    def test_c_rejected_on_r(self):
        self.variant(BOARD,'10.15C',BOARD)
        with self.assertRaisesRegex(ValueError,'expected physical board'):self.run_update(board=BOARD_R)
        self.assertEqual(self.events,[])
    def test_wrong_marker(self):
        self.variant(BOARD_R,'10.15C-R',BOARD)
        with self.assertRaisesRegex(ValueError,'Wrong board marker'):self.run_update(board=BOARD_R)
        self.assertEqual(self.events,[])
    def test_missing_new_board_marker(self):
        self.variant(BOARD,'10.15C')
        with self.assertRaisesRegex(ValueError,'marker missing'):self.run_update()
        self.assertEqual(self.events,[])
    def test_mismatched_version(self):
        self.variant(BOARD,'10.15C-R',BOARD)
        with self.assertRaisesRegex(ValueError,'Board does not match'):self.run_update()
        self.assertEqual(self.events,[])
    def test_legacy_c_build(self):
        self.variant(BOARD,'10.14A1')
        self.run_update(False)
        self.assertEqual(self.events,['open','reset','close'])
    def test_wrong_board(self):
        self.m['board']='Mini-IPMI';self.package()
        with self.assertRaisesRegex(ValueError,'Incompatible'):self.run_update()
        self.assertEqual(self.events,[])

if __name__=='__main__':unittest.main()
