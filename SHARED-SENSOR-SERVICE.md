# Shared Sensor Service in the EmojiPad installer

The full EmojiPad setup still includes the service for offline installation.
The Rust source is now built from eddwatts/PC-Stats-SensorService at the version
in sensor-service.version. No service source is copied into this repo.

Before upgrading an existing source checkout, apply Build-Installer.patch only
after git apply --check succeeds. The complete replacement Build-Installer.ps1
is supplied for the known v0.11.11 snapshot; do not overwrite a locally edited
or newer script without merging the patch. Copy tools/Resolve-SensorService.ps1
and sensor-service.version into the repo.

Build normally, fetching the pinned Git tag:
```powershell
.\Build-Installer.ps1
```
Or use your existing clean canonical checkout at that same tag (avoids cloning):
```powershell
.\Build-Installer.ps1 -SensorServiceRoot C:\pc-mini-ipmi\github\PC-Stats-SensorService
```

The resolver rejects the wrong tag, a dirty checkout, and a different Cargo
version. Local builds do not execute git pull or change your Git checkout.
Default fetches clone the immutable release tag into a temporary directory.
The first build must be full; -ReusePayload will now reject old payloads
without a matching service version and hash stamp. Keep the usual firmware
and updater validation. The original setup and management scripts retain
the existing Windows service name and ownership policy.

After successful build/install testing, move the old sensor-service source
folder outside the EmojiPad repo (keep a private backup), stage its removal,
and commit the build changes. Do not publish temporary build files. Update
the README service version to 0.3.9 and link
https://github.com/eddwatts/PC-Stats-SensorService/releases for service-only use.

The app/firmware release versions are not changed by this patch. If releasing
a new EmojiPad installer, use the project's normal release-version process.
