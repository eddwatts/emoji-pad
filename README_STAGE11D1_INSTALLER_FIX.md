# Stage 11D1 — installer-only correction (installer 0.11.3.1)

For the tested Stage 11D (0.11.3) source and its successfully compiled payload.
No new Rust or firmware code; the three application versions, firmware 10.16A
(C/R), service identity, driver choice and user configuration are unchanged.

## Why this patch

The manually launched 64-bit Windows PowerShell preflight returned 0.
Inno Setup 7 changed its WOW64 filesystem redirection semantics: calling
ordinary Exec from a 32-bit installer can select the 32-bit System directory
even during 64-bit install mode. The previous helper required 64-bit
administrative PowerShell and could fail before it wrote an error file.

The v7 build now explicitly calls ExecAndLogOutputWithNativeSysDir; on v6.3+
it retains ExecAndLogOutput in 64-bit install mode. All four manager
operations use that common launcher. The 64-bit/admin, running-process
and service-account/path guards still apply. No mitigation is disabled.

Official reference:
https://jrsoftware.org/ishelp/topic_isxfunc_execandlogoutputwithnativesysdir.htm

## Quick rebuild (same Windows build PC)

Close old setup windows. Extract this patch ZIP over the EXISTING Stage 11D
source directory, preserving installer/payload and all generated binaries.
From its root:

    Get-ChildItem -Recurse -Filter *.ps1 | Unblock-File
    .\Build-Installer.ps1 -ReusePayload

This uses the original trusted 11D installer payload, checks required files,
pinned module/driver hashes and both factory images, and recompiles only the
Inno Setup installer. It does not rebuild Rust or PlatformIO, or redownload
the driver. It does not independently prove the application executable
versions; only reuse the payload from the successful 11D build.

If ISCC is installed elsewhere:

    .\Build-Installer.ps1 -ReusePayload -InnoCompiler 'C:\path\to\ISCC.exe'

If the payload was deleted or is incomplete, run a full build without
-ReusePayload. The new output is
installer/output/EmojiPad-Rust-Setup-0.11.3.1-win-x64.exe.
Close Studio and both trays before installing; leave an installed service
registered. Start Setup from normal Explorer and accept UAC.

For a clearly located log (optional):

    & '.\installer\output\EmojiPad-Rust-Setup-0.11.3.1-win-x64.exe' /LOG="C:\EmojiPad-install-11D1.log"

Installation and uninstall logging are enabled, including stdout/stderr,
PowerShell location, launch API, actual process architecture and status/exit
code. The helper writes an explicit failure message even for the
architecture guard, and Setup surfaces it in the error dialogue. If the
install still refuses, provide the log and look for Process64Bit=True and
Installation preflight passed. No need to disable security or delete a
service.

## Verification

Portable source guards verify both compiler branches, common launcher use,
diagnostics and payload validation. Windows Inno compilation, real setup
execution, upgrade/uninstall and the actual resolution of the issue must be
tested on the Windows PC.
