#!/bin/sh
set -eu
cd "$(dirname "$0")"
c++ -std=c++17 -Wall -Wextra -Werror -Istubs -Istats_stubs -I../firmware/src test_cdc.cpp ../firmware/src/cdc_assets.cpp -o test_cdc
./test_cdc
