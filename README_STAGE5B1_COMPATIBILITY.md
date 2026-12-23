# Stage 5B.1 — imported label compatibility
The Stage 5B editor rejected legacy button labels containing control characters,
even though the previous .NET deck validator permitted them (including CR/LF
and tabs from imported profiles). This could make the complete editor fall
back to the local sample deck. Stage 5A hardware and telemetry were unaffected.

This patch accepts the same caption length/geometry/style constraints as .NET.
It preserves stored caption text, makes the label editor multiline, splits
explicit line breaks for native artwork, and sanitises control characters for
single-line dropdowns and action approval captions. Errors identify the page,
button and specific validation condition. The original deck data isn't changed.

Close both tray apps and Studio, keep the sensor service running. Extract
the patch into the existing Stage 5B source folder, overwrite the four files
under studio/. Run .\Build.ps1 then .\bin\EmojiPadRustTrayPreview.exe and
open Studio. No migration, firmware update, or service build required.
Test imported multiline captions and an ordinary button before publishing.

Source guards pass; added Rust tests run in the Windows build.
