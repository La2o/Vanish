## CLI

```powershell
.\vanish-cli.exe demo
.\vanish-cli.exe disk "D:\Photos" "E:\Backups"
.\vanish-cli.exe folder "D:\Photos" "D:\Copies"
.\vanish-cli.exe track "D:\Photos" "E:\Backups"
.\vanish-cli.exe track --full "D:\Photos" "E:\Backups"
.\vanish-cli.exe history
.\vanish-cli.exe diff 1 2
.\vanish-cli.exe export 1 0 "E:\January.vanish"
.\vanish-cli.exe backup-plan 2 "D:\Photos" "E:\Backups"
.\vanish-cli.exe snapshot "D:\Photos" "E:\Photos.vanish"
.\vanish-cli.exe plan "E:\Photos.vanish" "E:\Backups" "F:\Camera"
.\vanish-cli.exe restore "E:\Photos.vanish" "C:\RecoveredPhotos" "E:\Backups" "F:\Camera"
.\vanish-cli.exe ghost "E:\Photos.vanish" "E:\Backups" "F:\Camera"
```

The track command saves a snapshot in the local history database. Use --full to bypass cached hashes. The diff command takes two scan IDs with the same set of source folders. Export takes the scan ID, the folder number starting at zero and a new file path. Backup-plan accepts 2 or 3 total copies. It treats every root as a source and potential destination and reserves 1 GiB per destination disk.

The CLI restore destination must be new and its parent must already exist. Partial recovery returns a nonzero status with a JSON report. Press **Enter** to eject the CLI drive. Reports can include private paths.

## Scope and limits

Vanish 0.3.0 is a preview. It compares file contents and restores paths. Permissions, timestamps, hard-link relationships, alternate data streams and other metadata are not preserved. Links, reparse points, offline placeholders, unsupported paths and unreadable files are excluded. A skipped directory may contain many files. Review the first 100 skipped items in the scan warning panel.

Inventories are limited to 256 MiB. Scanning is not an atomic snapshot. Avoid modifying the selected trees during a scan, restore or mount. Verify important backups independently before retiring storage.

## Build on Windows x64

Use stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools, the Windows SDK and WebView2. Tauri embeds the HTML, CSS and JavaScript from `ui/`. No Node build or development server is required.

```powershell
cargo build --locked --release
cargo test --locked --release
cargo clippy --locked --release --all-targets -- -D warnings
cargo run --locked --release --no-default-features --bin vanish-cli -- demo
```

The two opt-in Windows integration tests temporarily map a free drive letter using synthetic data. Run them sequentially with `cargo test --release --locked --test recovery -- --ignored --test-threads=1`.

To stage a Windows x64 preview with dependency notices, run `scripts/preview.ps1` in PowerShell 7 with Python 3 and Cargo on PATH. Close any copy of the executable being replaced.

Run `packaging/windows/build.ps1` to produce the per-user setup, portable ZIP and external SHA-256 checksums. The script checks the portable NSIS compiler against a pinned hash when no local compiler is supplied. Run `packaging/windows/test-setup.ps1` to install and uninstall the payload in an isolated test folder.

## Scan history and recovery

Desktop scans store local history by default. Clear **Remember this scan on this PC** to run a one-time full check. The SQLite database at `%LOCALAPPDATA%\Vanish\History\catalog.sqlite3` stores private, unencrypted paths, content hashes, file details and scan times. Removing a scan removes its records and unreferenced file versions. Uninstalling leaves history intact. Copy portable .vanish inventories and independent backups to other devices.

A tracked scan still enumerates each file. On Windows it checks the path, volume serial, file ID, length, creation time, change time and last write time before reusing the previous BLAKE3 hash. If reliable identity is unavailable, it reads the file. Metadata shortcuts can miss damage that leaves metadata unchanged. Run a full scan periodically. Recovery always reads surviving copies afresh, verifies blocks on demand and checks restored contents before publishing each new file.

The planner groups identical content, counts distinct Windows disks, and uses free space reported for the selected folders. Multiple folders on one disk share one budget. The desktop default keeps 1 GB free. This is a best-fit estimate, not a guarantee that files fit or that a location is writable. Each pass favors high-priority folders and hard-to-place files. It plans second copies before third copies. No backup runs automatically.

Ghost Drive uses Windows Cloud Files placeholders on local NTFS and a temporary drive letter. Browsing may cache data in %TEMP%. Forced termination can leave a cache or mapping. Close files and eject before exiting. A normal sign-out clears an abandoned session mapping.
