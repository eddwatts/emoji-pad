# Optional telemetry v1 (PC Stats display, EmojiPad + Mini IPMI)

The original HID feature report ID **0x21** and **16-byte feature payload**
remain unchanged. All optional payloads are prefixed by a type and version.
The Windows `HidD_SetFeature` buffer includes the report ID as byte 0; the
ESP32 USB callback sees only the 16-byte payload.

`E3/1`: original six readings unchanged. `E4/1`: CPU/GPU names unchanged.

The PC Stats and full EmojiPad `HidD_GetFeature` capability response advertises `E P T M`,
`N/1` and, newly, `X/1` (payload positions 8 and 9). The Windows service
sends the following messages **only to displays advertising X/1**:

| Payload | Bytes (zero-based within payload) | Meaning |
|---|---|---|
| `E5/1` | 2=offset, 3=total, 4..15=12 printable ASCII bytes | Windows hostname, max 36 bytes; chunks in order |
| `E6/1` | 2..9 little-endian u64 | UTC Unix epoch **milliseconds** |
| `E7/1` | 2=valid bitmask, 3=sequence, 4..5=u16 A, 6..7=u16 B | GPU cable A/B in 0.1 °C; invalid channels ignored |

`E7` is refreshed with the normal telemetry cadence (default two seconds);
service 0.3.8 expires cached Mini IPMI cable readings after five seconds and transmits an invalid mask when unavailable. Firmware independently expires E7 after five seconds without an update. Core E3 timeout remains unchanged. Hostname/UTC are refreshed every
60 seconds, and after device reconnect. Old displays ignore this extension.

Mini IPMI's separate, verified USB CDC interface accepts a new read-only
request `THERMAL_DATA?` and responds, for example:

```
MINI_IPMI_CABLES|V:1|A:375|B:412
```

An unavailable, disabled or faulted probe returns `-1`. The serial service
accepts this exact bounded line only after passive Mini IPMI identity
verification. All thermal shutdown and GPIO control decisions remain on Mini
IPMI; the host service never issues power/reset commands.

PC Stats retains its 20-byte flash log format. Optional `cable_sample` records
hold the two values and are rate-limited to ~15 seconds to preserve logging
capacity. A `time_sync` record anchors monotonic ESP32 uptime to UTC. USB CSV
adds `gpu_cable_a_c`, `gpu_cable_b_c`, and `utc_epoch_ms`. No absolute time is
invented when not synchronised. Existing data still exports.

This is **development source**. The C++ portable tests pass. The Windows Rust
service and both ESP32 sketches must be compiled and tested on their target
hardware before release. Full EmojiPad 10.17.3 implements the same optional messages and uses separate SD CSV files rather than the internal flash journal; see the [stats history notes](../README_STATS_HISTORY.md).

Temperature unit selection affects display only. All E3/E7 values and CSV data remain in Celsius.
