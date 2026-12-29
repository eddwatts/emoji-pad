#!/bin/sh
set -eu
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
for test in test_telemetry test_display_state test_identity test_history test_history_csv test_persistent_log test_touch_calibration test_extra_telemetry test_temperature_units test_graph_bins test_cable_gap; do
  c++ -std=c++17 -Wall -Wextra -Werror -I../src "$test.cpp" -o "$out/$test"
  "$out/$test"
done
