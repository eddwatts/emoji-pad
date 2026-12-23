# EmojiPad licensing

The original EmojiPad software, firmware, build scripts, documentation and
OpenSCAD enclosure designs are released under the [MIT licence](../LICENSE).
Copyright (c) 2026 Edward Watts.

Use, modify, and redistribute the original work, including for commercial
purposes, subject to the licence terms and retention of the copyright and
permission notice. The MIT licence does not require distributed modifications
to be made public. It provides no warranty and does not grant third-party
trademark or patent rights.

Third-party components, assets and dependencies remain governed by their own
licences. The root licence does not relicense them. The installer includes the
project licence and existing third-party notices for both installation types.

## Third-party components

An MIT licence for original work does not override any upstream terms.
The repository and packaged installer include or depend on components with
separate obligations. Before publishing the source or binaries, check:

- Slint 1.18.1, used exclusively in Windows Studio: use the applicable
  [royalty-free desktop licence](https://slint.dev/legal/royalty-free/2.0/)
  if not electing GPL or a commercial licence. Keep the official attribution
  badge from the licence link on the public download page, or use the
  AboutSlint widget. The README includes an attribution badge reference;
  verify that it renders on GitHub before publishing.
- Twemoji artwork (CC BY 4.0) and iamcal/emoji-data (MIT): retain upstream
  notices, identify artwork conversions and verify the exact source versions.
- Arduino/ESP32, LVGL, Arduino_GFX, font files, artwork and all Rust
  dependencies: inventory the specific versions and retain required notices.
- PawnIO installer and modules, esptool and PyInstaller: preserve their
  respective rights, notices and applicable corresponding-source obligations.
  See [installer component notes](../installer/THIRD_PARTY.md).
- Verify ownership and redistribution rights for the navigation and product
  icons and any supplied sample assets; do not imply MIT covers them until
  rights are established.
- Check authorisation to distribute firmware using the selected USB IDs.

The full [release checklist](RELEASE_CHECKLIST.md) remains applicable.
