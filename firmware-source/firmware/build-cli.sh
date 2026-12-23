#!/usr/bin/env bash
# C board only. For R use the PlatformIO jc4827w543r environment.
# Build the firmware with arduino-cli — no IDE needed. Works on Linux, macOS, WSL and a Raspberry Pi.
# This is the exact toolchain/flag set the firmware was verified against.
#   ./build-cli.sh            build only
#   ./build-cli.sh /dev/ttyACM0   build + upload (hold BOOT, tap RST first if the port has vanished)
set -euo pipefail
cd "$(dirname "$0")"

CORE="esp32:esp32@3.3.12"
FQBN="esp32:esp32:esp32s3:USBMode=default,CDCOnBoot=cdc,PSRAM=opi,FlashSize=4M,FlashMode=dio,PartitionScheme=huge_app"
INDEX="https://raw.githubusercontent.com/espressif/arduino-esp32/gh-pages/package_esp32_index.json"

command -v arduino-cli >/dev/null || { echo "Install arduino-cli first: https://arduino.github.io/arduino-cli/latest/installation/"; exit 1; }

arduino-cli core update-index --additional-urls "$INDEX"
arduino-cli core install "$CORE" --additional-urls "$INDEX"
arduino-cli lib install "lvgl@9.6.0" "GFX Library for Arduino@1.6.9" "TAMC_GT911@1.0.2"

# arduino-cli wants <dir>/<dir>.ino; stage src/ + lv_conf.h into one
STAGE="$(mktemp -d)/emoji_pad"
mkdir -p "$STAGE"
cp src/* include/lv_conf.h "$STAGE/"
echo "// arduino-cli shim: code lives in main.cpp" > "$STAGE/emoji_pad.ino"

FLAGS="-DEMOJIPAD_BOARD_C -DLV_CONF_INCLUDE_SIMPLE -I$STAGE -DUSB_MANUFACTURER=\"DIY\" -DUSB_PRODUCT=\"EmojiPad\""
arduino-cli compile -b "$FQBN" \
  --build-property "compiler.cpp.extra_flags=$FLAGS" \
  --build-property "compiler.c.extra_flags=$FLAGS" \
  --build-property "build.vid=0x303A" --build-property "build.pid=0x81E0" \
  --output-dir build "$STAGE"

echo "Built: build/emoji_pad.ino.merged.bin (flash at 0x0)"
if [ $# -ge 1 ]; then arduino-cli upload -b "$FQBN" -p "$1" --input-dir build "$STAGE"; fi
