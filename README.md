# CheckHash

**CheckHash** is a fast, lightweight, cross-platform file checksum and integrity verifier available as a native **Desktop GUI** (built with **Tauri v2 + Rust + Svelte**) and a zero-dependency **Python CLI** (`cli/main.py`).

## Features

- **Wide Algorithm Support**: `md5`, `sha1`, `sha224`, `sha256`, `sha384`, `sha512`, `blake2b`, `blake2s`, and `crc32`.
- **Two Operating Modes**:
  - **Standard Hashfile Mode** (`md5`, `sha*`, `blake2*`): Creates `<folder_name>.<algorithm>` on the first run; on subsequent runs validates files, appends new files, preserves original hashes for corrupted files ("proof of state"), and retains missing entries.
  - **Special CRC32 Filename Mode** (`crc32`): Validates 8-character hex CRC32 tags embedded in filenames (`[AABBCCDD]`, `(AABBCCDD)`, `{AABBCCDD}`), or auto-renames untagged files to `name [CRC32].ext`.
- **Desktop GUI (Windows & Linux)**:
  - Native **drag-and-drop** for individual files, multiple files, or folders (recursive scan).
  - **Custom Save Directory** option for storing hash files and reports anywhere.
  - Live progress bar, scan cancellation, filterable status tabs (`ALL`, `MATCH`, `CORRUPT`, `NEW`, `MISSING`, `RENAMED`), and 1-click **COPY** for hashes.
  - Portable standalone binary (`checkhash.exe` on Windows, `.deb` / `.AppImage` on Ubuntu Linux).
- **Automated Audit Logs & Reports**:
  - `process.log`: Timestamped session log of inputs, scans, matches, corruptions, renames, and summaries.
  - `corrupted_report.md` & `missing_report.md`: Markdown tables recording detected corruptions and missing files.

---

## Download & First-Run

Download the latest portable release for **Windows** (`.zip`) or **Linux** (`.AppImage`) from the **GitHub Releases** page.

### Windows First-Run Note
CheckHash is distributed as a free, unsigned portable build. If Windows Defender SmartScreen displays **"Windows protected your PC"**:
- Click **More info → Run anyway**, **or**
- Right-click the downloaded `.zip` file → **Properties** → check **Unblock** → **Apply** before extracting.

### Linux (`.AppImage`)
Make the AppImage executable before launching:
```bash
chmod +x CheckHash-*.AppImage
./CheckHash-*.AppImage
```

### Verifying Downloads (`SHA256SUMS.txt`)
Each release includes a `SHA256SUMS.txt` file and GitHub build provenance attestations. Verify your download:
```bash
# Linux / macOS
sha256sum -c SHA256SUMS.txt
```
```powershell
# Windows PowerShell
Get-FileHash CheckHash-*-win-x64-portable.zip -Algorithm SHA256
```

---

## Desktop GUI Development & Build

### Prerequisites
- [Node.js](https://nodejs.org/) (v20+)
- [Rust](https://rust-lang.org/learn/get-started/) (`rustup`)
- On Ubuntu/Linux: `sudo apt-get install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`

### Run in Development Mode
```bash
npm install
npm run dev
# In another terminal:
cargo run --manifest-path src-tauri/Cargo.toml
```

### Run Rust Unit Tests
```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

### Build Portable Standalone Binary
```bash
npm run build
cargo build --release --manifest-path src-tauri/Cargo.toml --features custom-protocol
```
- **Windows output**: `src-tauri/target/release/checkhash.exe`
- **Linux output**: `src-tauri/target/release/checkhash`
- Automated Windows & Ubuntu (`.deb`, `.AppImage`) CI builds are configured in `.github/workflows/build.yml`.

---

## Python CLI (`cli/main.py`)

A zero-dependency Python 3 CLI version is preserved in `cli/main.py` for terminal and headless environments:

```bash
python cli/main.py
```

Follow the interactive prompts to select an algorithm and target directory.

---

## Reports & Logs

### `corrupted_report.md`
| Timestamp | Source | Corrupted File |
| --- | --- | --- |
| 2026-04-16 18:40:22 | backups.sha256 | image.png |
| 2026-04-16 18:50:11 | FILENAME_CRC | video [AABBCCDD].mkv |

### `missing_report.md`
| Timestamp | Source | Missing File |
| --- | --- | --- |
| 2026-04-30 22:50:15 | backups.sha256 | old_data.zip |

## License

Copyright © 2024-present Faci-Tech. All rights reserved. Free for personal and internal use; bundling, modification, or redistribution requires prior written permission. See [LICENSE](LICENSE) for full terms.
