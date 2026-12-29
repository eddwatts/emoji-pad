"""Build and package both offline factory images. Never opens serial or uploads."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import shutil
import uuid
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('app_build', ROOT/'Build-FirmwarePackage.py')
app_build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(app_build)
from factory_package import LAYOUT, load_factory
from verified_flash import FLASH_SIZE, sha, load_package

def make_factory(inputs, dest, board, version):
    files = {}
    for name, (_, maximum) in LAYOUT.items():
        with (inputs/name).open('rb') as f:
            data = f.read(maximum+1)
        if not 0 < len(data) <= maximum:
            raise ValueError('Invalid upload image length: '+name)
        files[name] = data
    m = dict(schema=1, kind='factory', chip='esp32s3', board=board, version=version,
             flashBytes=FLASH_SIZE, segments=[dict(file=n, offset=o, sha256=sha(files[n]), bytes=len(files[n]))
                                              for n,(o,_) in LAYOUT.items()])
    with zipfile.ZipFile(dest,'w',zipfile.ZIP_DEFLATED) as z:
        z.writestr('manifest.json',json.dumps(m))
        for name,data in files.items():
            z.writestr(name,data)
    load_factory(dest)

def publish_validated(stage, output, expected):
    """Publish fresh files inheriting the output directory's normal ACL.

    Never rename directly from TemporaryDirectory: on Windows Python 3.13+
    that directory may carry a creator/admin-only DACL. Moving its children
    within the same NTFS volume can retain restrictive permissions.
    """
    pending = []
    try:
        for name, (board, version) in expected.items():
            source = stage / name
            # Recreate the bytes directly in the destination directory (exclusive
            # creation), without copying source ACLs or other metadata. Keep the
            # temporary suffix .epfactory for the existing package validator.
            temp = output / f'.publish-{uuid.uuid4().hex}-{name}'
            with temp.open('xb') as dest:
                pending.append((temp, output / name))
                with source.open('rb') as src:
                    data = src.read(5 * 1024 * 1024 + 1)
                    if len(data) > 5 * 1024 * 1024:
                        raise ValueError('Oversized staged factory image: ' + name)
                dest.write(data)
                dest.flush()
                os.fsync(dest.fileno())
            m = (load_factory(temp, sha(data)) if name.endswith(".epfactory") else load_package(temp, sha(data)))[0]
            if (m['board'], m['version']) != (board, version):
                raise ValueError('Wrong board or stale factory release: ' + name)
        # Both copies must be validated before either release name is replaced.
        for temp, target in pending:
            os.replace(temp, target)
            print('Validated factory image: ' + str(target))
    finally:
        for temp, _ in pending:
            temp.unlink(missing_ok=True)

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output',type=Path,required=True)
    p.add_argument('--pio')
    inputs=p.add_mutually_exclusive_group()
    inputs.add_argument('--existing',type=Path,help='Use previously built, validated factory images instead of compiling')
    inputs.add_argument('--captured',action='store_true',help='Package already captured factory_inputs; canonical Web Flash builder uses this after a fresh successful compile')
    a=p.parse_args()
    a.output.mkdir(parents=True,exist_ok=True)
    # Validate both in a fresh staging folder before copying either into output.
    with tempfile.TemporaryDirectory(dir=a.output) as tmp:
        stage=Path(tmp)
        expected={}
        for v,(env,board) in app_build.TARGETS.items():
            ver=app_build.version_from_source(v)
            name=f'EmojiPad-{board}.epfactory'
            path=stage/name
            if a.existing:
                shutil.copyfile(a.existing/name,path)
            else:
                if not a.captured:
                    subprocess.run(app_build.platformio_command(a.pio)+['run','-d',str(app_build.PROJECT),'-e',env,'-t','factory_inputs'], check=True)
                make_factory(app_build.PROJECT/'.pio'/'build'/env/'factory-inputs',path,board,ver)
            expected[name]=(board,ver)
            m,segments=load_factory(path)
            if (m['board'],m['version']) != (board,ver):
                raise ValueError('Wrong board or stale factory release: '+name)
            # App-only upgrade is derived from the SAME validated factory bytes,
            # including --existing builds. There is no second compilation.
            with tempfile.TemporaryDirectory(dir=stage) as part_dir:
                inputs=Path(part_dir)
                by_offset=dict(segments)
                for filename in ('firmware.bin','partitions.bin'):
                    (inputs/filename).write_bytes(by_offset[LAYOUT[filename][0]])
                upgrade=f'EmojiPad-{board}.epfw'
                app_build.make_package(inputs,stage/upgrade,ver,board)
                expected[upgrade]=(board,ver)
        publish_validated(stage,a.output,expected)
        # Small advisory version index, published last; actual manifest/hash and
        # board are rechecked by the tray before any update.
        index=a.output/f'.publish-{uuid.uuid4().hex}-version.txt'
        try:
            index.write_text(app_build.version_from_source('C')+'\n',encoding='ascii')
            os.replace(index,a.output/'version.txt')
        finally:
            index.unlink(missing_ok=True)
if __name__=='__main__':
    try:main()
    except Exception as e:sys.exit('Factory packaging failed; do not use stale outputs: '+str(e))
