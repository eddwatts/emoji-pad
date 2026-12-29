# Shared Windows sensor service

[PC Stats Sensor Service](https://github.com/eddwatts/PC-Stats-SensorService)
is the single canonical Rust service for EmojiPad, PC Stats Display and PC Mini
IPMI. Use the [standalone releases](https://github.com/eddwatts/PC-Stats-SensorService/releases)
or current full EmojiPad Setup. Service name: `PCStatsSensorService`.
One service samples and sends telemetry to all connected supported devices.

Service 0.3.10 preserves the existing device protocol and the legacy Mini
IPMI enrolment registry namespace. You do not need to reflash firmware for
this service integration. Close serial monitors/flashers before testing USB.

The standalone installer migrates recognised legacy Rust
`EmojiPadSensorService` installations only with explicit approval. It
stages a replacement, disables/stops the old service, verifies new startup,
then deletes the old registration. It preserves configuration, registration
keys and old files and attempts rollback if startup fails. See the canonical
[installation migration guide](https://github.com/eddwatts/PC-Stats-SensorService/blob/main/installer/MIGRATION.md).
It refuses unknown paths/custom service accounts or simultaneous registrations.
Do not start two providers. Silent migration requires `/MIGRATELEGACY`.

Uninstalling current EmojiPad does not uninstall the independent service;
remove it separately only if no supported devices need it. Do not use older
installers after migration. Back up and test on Windows before public release.

## Building from source

The consumer's `sensor-service.version` pins `0.3.10`. The resolver fetches
the exact `sensor-v0.3.10` tag, not main. Git, Rust MSVC, Visual Studio C++
Build Tools and Inno Setup are required.

```powershell
.\Build-Installer.ps1 -SensorServiceRoot "C:\pc-mini-ipmi\github\rel\PC-Stats-SensorService"
```

Omit the root argument to fetch a temporary checkout from GitHub. The local
checkout must be clean and at the exact pinned tag. Do not copy the Rust
source or generated binary into this repository. Build outputs stay ignored.
