# Quickstart & Verification Guide: 008-macos-ui-parity

## 1. Локальная проверка (Windows)
```powershell
cargo check --all-targets --locked --offline
cargo clippy --no-deps --all-targets --locked --offline -- -D warnings
cargo test --release --locked --offline
```

## 2. Реальная проверка macOS (GitHub Actions `macos-15`)
```powershell
git push origin master
gh run list --workflow ci.yml --limit 3
gh run watch <run-id>
```
Убедиться, что оба job (`Windows (x86_64-pc-windows-msvc)` и `macOS (Apple Silicon arm64)`) завершились со статусом `success`, включая:
- `cargo check --all-targets --locked`
- `cargo clippy --no-deps --all-targets --locked -- -D warnings`
- `cargo test --release --locked`
- `bash scripts/build-macos-app.sh --target aarch64-apple-darwin --package`
- `lipo -archs` (`arm64`) и `otool -L` (только системные dylib).
