# Third-party components

- Official unchanged PawnIO Setup 2.2.0: https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0
  https://pawnio.eu/ — official edition, not the developer/unrestricted edition.
  The author permits redistribution of the unmodified installer: https://github.com/a1ive/nwinfo/issues/86
  Pinned installer SHA256 from package verification:
  https://community.chocolatey.org/packages/pawnio/2.2.0
  The installer is a vendor binary; driver signature enforcement is left to Windows.
- PawnIO Modules 0.2.11, AMD and Intel only, unmodified, pinned SHA256.
  Source: https://github.com/namazso/PawnIO.Modules/tree/0.2.11
  GNU LGPL 2.1 or later; included LGPL-2.1.txt. Original credits in upstream source.
- Official Espressif esptool 5.5.0, GPL-2.0-or-later, https://github.com/espressif/esptool
  Packaged by PyInstaller 6.16.0, https://github.com/pyinstaller/pyinstaller
  The firmware helper is a separate process. Source wrapper is updater/verified_flash.py.
- Rust direct and transitive dependency versions: each Cargo.toml and generated
  Cargo.lock; source packages from crates.io. Slint is used by Studio alone.

Developer preview for local testing. Before public distribution, review all
third-party licence/notice and corresponding source obligations, including the
selected Slint licensing option, Rust dependencies and packaged Python runtime.

For the MIT-licensed original project, the planned Studio option is the Slint
royalty-free desktop licence (https://slint.dev/legal/royalty-free/2.0/).
Its attribution badge is referenced in the repository README; verify it is
visible on the public download page. This does not change upstream rights,
and all other distribution obligations still need to be checked.
