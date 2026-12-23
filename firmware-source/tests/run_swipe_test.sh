#!/bin/sh
set -eu
cd "$(dirname "$0")"
c++ -std=c++17 -Wall -Wextra -Werror test_deck_swipe.cpp -o /tmp/emojipad_stage106_swipe_test
/tmp/emojipad_stage106_swipe_test
