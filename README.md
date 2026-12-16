# Vanish

**See what would disappear with a disk. Recover the files that still exist elsewhere.**

Vanish was created by [La2o](https://github.com/La2o). [Support development on Ko-fi](https://ko-fi.com/ygsnaffy)

Vanish is a Windows desktop app and Rust CLI for comparing local folders. It can reconstruct an original folder tree from identical files scattered across your disks, even when someone renamed or reorganized them. **You need an inventory saved before the loss and surviving copies of the data.** Vanish cannot undelete files or rebuild missing bytes from a checksum.

## Try the simulator

Open `Vanish.exe` to explore the sample data. Select **New scan** and **Add folders**, choose separate local folders and start scanning. For disk comparisons include a folder from another physical disk.

- **Disk loss** takes all scanned folders on one Windows disk out of the comparison. Ordinary partitions on the same device count together. Unidentified disks are excluded. Some hardware and virtualization layers can hide shared points of failure.
- **Folder loss** removes just the selected folder. Matches on the same disk count in this mode.
- **At risk** means no whole-file BLAKE3 match was found in the remaining scanned sources. **Unique data at risk** counts identical at-risk contents once. Figures use decimal units and logical file sizes. Select a row to see the full path and an example match.

## Save an inventory before a loss

After a real scan, select **Save folder inventory** and choose an original folder or drive. Save each source as a separate `.vanish` file on another disk. Pick a new filename every time. The simulator keeps its unsaved results in memory.

An inventory stores relative paths, empty folders, logical sizes, content hashes and the scan's skipped-entry count. It is private, unencrypted metadata. Its checksum detects accidental damage and does not authenticate the author. Open only inventories you trust. Keep independent backups of the contents as well.

## Recover files

1. Select **Recover files** and choose the original inventory. The original drive can be offline.
2. Add surviving folders and select **Find matches**. Vanish reads these files locally and checks their contents against the saved hashes.
3. Inspect **Missing only**, or select **Restore available** or **Restore** beside one file. Pick a parent folder with enough free space.
4. Open the new numbered recovery folder. Vanish stages each file, verifies the written contents against its original BLAKE3 hash, then publishes it without replacing an existing path. Cancellation keeps completed files. Review any missing or failed entries.

An empty file can be reconstructed from its inventory. For nonempty files, at least one whole matching copy must be present when preparing recovery. If a copy changes afterward, Vanish checks each requested 1 MiB block against the verified scan and tries other matching copies before failing.

## Ghost Drive

Choose **Mount Ghost Drive** in the recovery results to browse available files in Explorer under a free letter from G through Z. Unmatched files stay visible in the recovery report. No remote server, account or network share is involved.

This preview uses the built-in Windows Cloud Files filter on local NTFS storage to fetch data from the scanned folders on demand. It creates read-only placeholders in a temporary cache and blocks new files in the projected directories. Opening files may use local disk space, including reads by Explorer previews or other apps. The original files are never linked into the drive.

Keep Vanish running and source disks connected. Close files and select **Eject** before exiting. Never save work inside the temporary drive. Forced termination can leave a temporary mapping or cache under `%TEMP%\Vanish-Ghost-*`. Sign out and back in if an abandoned session mapping remains.

## CLI

```powershell
.\vanish-cli.exe demo
.\vanish-cli.exe disk "D:\Photos" "E:\Backups"
.\vanish-cli.exe folder "D:\Photos" "D:\Copies"
.\vanish-cli.exe snapshot "D:\Photos" "E:\Photos.vanish"
.\vanish-cli.exe plan "E:\Photos.vanish" "E:\Backups" "F:\Camera"
.\vanish-cli.exe restore "E:\Photos.vanish" "C:\RecoveredPhotos" "E:\Backups" "F:\Camera"
.\vanish-cli.exe ghost "E:\Photos.vanish" "E:\Backups" "F:\Camera"
```

The CLI restore destination must be new and its parent must already exist. Partial recovery returns a nonzero status with a JSON report. Press **Enter** to eject the CLI drive. Reports can include private paths.

## Scope and limits

Vanish 0.2.0 is a preview. It compares file contents and restores paths. Permissions, timestamps, hard-link relationships, alternate data streams and other metadata are not preserved. Links, reparse points, offline placeholders, unsupported paths and unreadable files are excluded. A skipped directory may contain many files. Review the first 100 skipped items in the scan warning panel.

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

## License

Free for personal use, noncommercial education and independent noncommercial research under the [Vanish Community License](LICENSE.md). Business operations, commercial hosting and paid client work require a [paid written license](COMMERCIAL.md). Ko-fi donations are optional and grant no commercial rights. Contributors should review the [contributor agreement](CLA.md).

Third-party software retains its own terms. Review notices and source availability before redistributing a build.
