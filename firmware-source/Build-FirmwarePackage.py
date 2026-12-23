"""Build the selected JC4827W543 C or R firmware and produce an app-only .epfw; never upload."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
PROJECT = ROOT / 'firmware'
TARGETS = {'C': ('jc4827w543c', 'JC4827W543C'), 'R': ('jc4827w543r', 'JC4827W543R')}
sys.path.insert(0, str(ROOT / 'updater'))
from make_package import make_package
from verified_flash import numeric_version


def version_from_source(variant):
    header = (PROJECT / 'include' / 'firmware_build.h').read_text(encoding='utf-8')
    values = re.findall(r'^#define\s+EMOJIPAD_BASE_VERSION\s+"([^"]+)"\s*$', header, re.M)
    if len(values) != 1:
        raise ValueError('Expected exactly one firmware version in firmware_build.h')
    if numeric_version(values[0]) is None:
        raise ValueError("New releases require a supported numeric firmware version")
    return values[0]


def platformio_command(override=None):
    if override:
        return [override]
    for name in ('pio', 'platformio'):
        if executable := shutil.which(name):
            return [executable]
    core = Path(os.environ.get('PLATFORMIO_CORE_DIR', Path.home() / '.platformio'))
    candidates = (core / 'penv' / 'Scripts' / 'platformio.exe', core / 'penv' / 'bin' / 'platformio')
    for executable in candidates:
        if executable.is_file():
            return [str(executable)]
    # For PlatformIO installed as a module in the active Python environment.
    return [sys.executable, '-m', 'platformio']


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--board', choices=['C','R','Both'], default='C', help='Build the capacitive C, resistive R or both variants')
    parser.add_argument('--package-only', action='store_true', help='Package existing PlatformIO output; do not compile')
    parser.add_argument('--pio', help='Path to the PlatformIO executable if not on PATH')
    parser.add_argument('--output', type=Path, help='Override the .epfw destination')
    args = parser.parse_args()
    try:
        variants = ('C','R') if args.board=='Both' else (args.board,)
        if args.output and len(variants)!=1:
            raise ValueError('--output requires one board; Both uses separate default filenames')
        for variant in variants:
            env,board=TARGETS[variant]
            version=version_from_source(variant)
            output=args.output or ROOT/'releases'/f'EmojiPad-{board}-{version}.epfw'
            build=PROJECT/'.pio'/'build'/env
            if not args.package_only:
                # Build only; no upload and no serial open.
                subprocess.run(platformio_command(args.pio)+['run','-d',str(PROJECT),'-e',env],check=True)
            make_package(build,output,version,board)
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f'Build/package failed; no new validated release produced: {exc}\n')


if __name__ == '__main__':
    main()
