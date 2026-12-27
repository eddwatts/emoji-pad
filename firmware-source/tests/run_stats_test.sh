#!/bin/sh
set -eu
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
c++ -std=c++17 -Wall -Wextra -Werror -Istats_stubs -I../firmware/src test_stats_sd.cpp -o "$out/test_stats"
"$out/test_stats"
