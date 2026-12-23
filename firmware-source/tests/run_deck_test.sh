#!/bin/sh
set -eu
cd "$(dirname "$0")"
c++ -std=c++17 -Wall -Wextra -Werror -I../firmware/src test_deck.cpp ../firmware/src/deck_protocol.cpp -o test_deck
./test_deck
