#!/bin/sh
# Portable emulator against the unchanged firmware source, not a hardware test.
set -eu
if [ "$#" -ne 1 ]; then echo "Usage: sh tests/sd_wire/run.sh /path/to/firmware/src" >&2; exit 2; fi
fw=$(cd "$1" && pwd)
cd "$(dirname "$0")"
out=$(mktemp)
trap 'rm -f "$out"' EXIT
c++ -std=c++17 -Wall -Wextra -Werror -Istubs -I"$fw" test_cdc_sd.cpp "$fw/cdc_assets.cpp" -o "$out"
"$out"
