# Source formatting

The full Rust toolchain was not present during this source-only packaging step. Before the stable release, run:

```powershell
cd sensor-service
cargo fmt --all
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Commit the formatter changes. Do not automatically format-and-commit third-party code before checking generated differences. The GitHub Actions Windows Rust job also verifies compilation and tests.
