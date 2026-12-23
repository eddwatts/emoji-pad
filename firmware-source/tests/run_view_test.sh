#!/bin/sh
set -eu
cd "$(dirname "$0")"
out=$(mktemp)
trap 'rm -f "$out"' EXIT
c++ -std=c++17 -Wall -Wextra -Werror -I../firmware/src test_deck_view.cpp -o "$out"
"$out"
