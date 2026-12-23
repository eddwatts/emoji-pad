# EmojiPad 0.11.9 — Stage 11J maintenance notification fix

The 0.11.8 installation, tray launch, firmware offer and 10.17.1 upgrade were confirmed working on the test board.

Studio previously kept the last shown result only in its process memory. The running tray retains the most recent firmware maintenance status (intentionally, so a Studio opened during or after maintenance can see the outcome). Restarting Studio therefore reopened the same completion modal.

The fix remembers one tiny local acknowledgement for the exact operation outcome: tray PID, Windows process creation time, maintenance operation counter, and terminal state. A new operation, a restarted tray, a changed outcome, or active progress is not suppressed. Acknowledgement is written only when the user dismisses the result (Close, View log folder, or Dismiss on the page banner). No device log, firmware or action profile is altered. If the process identity is unavailable or the local write fails, dismissal is session-only and Studio reports that. A missing or malformed acknowledgement does not suppress new results.

## Quick test (Studio only)

The existing 0.11.8 tray, 0.3.6 service, and firmware 10.17.1 do not need to be rebuilt or flashed. Extract this full source over the existing 0.11.8 build directory. Close Studio first, leaving the tray and sensor service running:

    .\Build-Studio.ps1 -RefreshLock

If testing the installed copy, with Studio closed, copy the new executable to the existing installed desktop directory from an elevated PowerShell:

    Copy-Item -LiteralPath .\bin\EmojiPadStudio.exe -Destination (Join-Path $env:ProgramFiles 'EmojiPad Rust\EmojiPadStudio.exe') -Force

Launch Studio normally from the running tray (not from an elevated shell). If it still has the old result, close that dialog once with this new Studio, exit Studio, and open it again without restarting the tray. The result should not reappear and the maintenance banner should remain dismissed. A later firmware maintenance result should appear normally. Do not reflash simply to test dismissal.

For a full clean package instead:

    .\Build-Installer.ps1 -RefreshLocks

This produces the 0.11.9 installer, with Windows file versions and payload stamp updated. Firmware stays 10.17.1 and the sensor service remains 0.3.6.

## Validation

- Existing portable source guards and the new Stage 11J source integration check.
- Native Rust regression tests included for exact acknowledgement, new operation, PID reuse, distinct terminal state, active progress, and malformed acknowledgement.
- No Windows/Rust/MSVC/Slint compiler is available in the development environment. The Windows build and launch test remain for the test PC.
