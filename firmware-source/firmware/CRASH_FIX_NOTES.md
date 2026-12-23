# EmojiPad crash-recovery update (18 November 2026)

Source: user-provided firmware.zip. All changes are source-only; **not compiled or hardware-tested** in this environment.

## Changes
- `src/safe_touch.cpp/.h`: Validates the GT911 I2C read and count before accessing the touch-point array. The original TAMC_GT911 v1.0.2 is still used for initialisation, but its unsafe `read()` method is **never called**. Only first finger is needed by LVGL. Reads are bounded by a 25 ms I2C timeout. Touch errors and invalid touch counts are counted in serial diagnostics.
- `src/main.cpp`: Configures 12-second ESP-IDF task watchdog for the Arduino loop task with panic/reset enabled. Feeds only on successful completion of each loop. Handles both fresh or preinitialised watchdog.
- `src/main.cpp`: Prints human-readable reset reason and prior loop stage/uptime retained across software/watchdog resets via RTC memory. Repeats boot reason during first 10 seconds to help late USB-CDC monitor connections.
- `src/main.cpp`: Serial diagnostic line every two seconds with internal heap, PSRAM, worst-loop time, host link, active page, clicker stack free and touch errors.
- `src/main.cpp`: Checks required PSRAM, LVGL display creation and both DMA display buffers; reports fatal setup failures and restarts after five seconds.
- `src/main.cpp`: Caps processed host reports to eight per loop to avoid starving the renderer/watchdog.
- `src/clicker.cpp`: Increases clicker stack to 4096 bytes, logs if task creation fails.
- `src/favs.cpp`: Falls back to catalogue order if the temporary sort array cannot be allocated.

## Diagnostic test
1. Rebuild using your existing PlatformIO or Arduino CLI workflow and flash the device.
2. Open a 115200 serial monitor, connect the Windows tray app, and leave the pad running.
3. Observe the `BOOT: reset=...` and periodic `[Ns] ... touch I2C errs ..., bad counts ...` lines.
4. If the pad hangs in the main loop, the TWDT should trigger a panic/reset after approximately 12 seconds without a successful loop. The next boot reports the previous stage (`lv_timer_handler`, `pollHost`, etc.) and reset reason.
5. If it still freezes without rebooting, suspect a hard hardware/bus/power problem (the task watchdog cannot guarantee recovery from every fault). A UART capture from an external USB-to-serial adapter can reveal the actual panic output when USB CDC disappears.

Notes: This ZIP does **not** contain a prebuilt `.bin`. The previously posted log came from a different firmware revision, so the new diagnostics may differ from your existing in-progress code.

## Windows / PlatformIO build fix (18 November 2026)
- Added `lib_ldf_mode = deep` to `platformio.ini`, which allows PlatformIO to follow dependencies from the ESP32 core USB library into the built-in FS library.
- Added a direct `#include <FS.h>` in `src/main.cpp` so that PlatformIO also discovers the framework filesystem dependency from application code.
- Fix targets `USBMSCFS.h: fatal error: FS.h: No such file or directory`, seen when USB Host MSC translation units are compiled.
- On Windows, in the `firmware` directory, run `py -m platformio run -e jc4827w543c -t clean` and then `py -m platformio run -e jc4827w543c`.
- The `USB_VID` / `USB_PID` redefinition messages come from the board variant header and do not cause this build to fail; they are not changed in this update.
- This is a dependency-resolution source fix only. The project has not been fully compiled or flashed here.
