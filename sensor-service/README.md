# PC Stats Sensor Service 0.3.10

**Windows x64 native Rust service** for PC Stats Display, PC Mini IPMI, and compatible EmojiPad devices. The standalone Windows service is **`PCStatsSensorService`**. It uses the existing EmojiPad-compatible USB and pipe protocols. Its installer refuses to coexist with an existing `EmojiPadSensorService` installation to prevent competing providers.

This repository packages the current v0.3.10 Rust source without an older service binary. It has no external Rust crate dependencies in its `Cargo.toml`; it uses Windows APIs and optional official PawnIO modules for CPU temperatures. Unsupported sensor values remain unavailable instead of being fabricated.

## Build on Windows

Install a Windows MSVC Rust 1.85+ toolchain and Visual Studio C++ Build Tools, then run:

```powershell
.\sensor-service\Build.ps1
```

The script tests and builds `sensor-service/PCStatsSensorService.exe`. Build the **standalone installer** from the repository root using:

```powershell
.\installer\Build-Installer.ps1
```

The installer handles service registration, startup, upgrades and rollback. The older `Install-Service.ps1` is for *fresh developer-only* installations and deliberately refuses to overwrite an existing service; do not use it to upgrade EmojiPad-managed installations. If EmojiPad has already installed its *legacy* sensor service, no second service should run. Migrate or uninstall explicitly, rather than installing both.

Config: [`service.conf`](service.conf). The two binary modules in [`modules`](modules/) are verified unchanged upstream PawnIO Modules 0.2.11; they are **not** a substitute for the official optional signed PawnIO driver. See [`../installer/THIRD_PARTY.md`](../installer/THIRD_PARTY.md) for licensing and verification.

Historical exploratory notes have been removed from the release package; use the versioned release notes and current README for build and protocol information.
