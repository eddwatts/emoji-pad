# Sensor Service v0.3.7 - build and serial-parser fixes

This package retains the original v0.3.7 service, installer, configurations, and device protocols.

## Source changes

- `sensor-service/src/protocol.rs`: `CableLines` now accepts CRLF cable telemetry, including when CR and LF arrive in separate USB reads. The existing `parse_cable_line` performs validation and trims the trailing CR. Added regression tests for bytewise framing, bad lines and recovery.
- `sensor-service/src/win.rs`: supplies `process_creation_ticks()` using the correct Windows `FILETIME` ABI already declared there.
- `sensor-service/src/usb.rs`: shares that helper instead of declaring `GetProcessTimes` a second time with a different pointer type.

## Build on Windows (x64 MSVC)

```powershell
cd .\sensor-service
.\Build.ps1
```

Or run `cargo test --locked --target x86_64-pc-windows-msvc` first.

The package contains source, not a prebuilt Windows installer. Run the installer script only after the service tests and release build complete successfully.

## Verification limitations

The fixes have been reviewed against the supplied sources, but Windows-target `cargo test` / `cargo build` cannot be executed in this environment (Rust toolchain not installed). Please confirm on your Windows machine before deploying.
