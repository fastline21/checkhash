# CheckHash

CheckHash is a high-integrity Python utility for calculating and validating file checksums. It supports two distinct modes of operation: **Standard Hashfile Mode** (for traditional integrity tracking) and **Special CRC32 Mode** (for filename-based tagging and validation).

## Features

- **Wide Algorithm Support**: Supports `md5`, `sha1`, `sha224`, `sha256`, `sha384`, `sha512`, `blake2b`, `blake2s`, and `crc32`.
- **Intelligent Skip-on-Success**: Skips successful matches in the console to focus your attention on **CORRUPT** and **NEW** files.
- **Proof-of-State Preservation**: In Standard Mode, the script preserves original hashes in the record file even if a file is corrupted or missing. This maintains historical context and "proof of state."
- **Special CRC32 Filename tagging**: Automatically detects CRC32 codes in filenames (e.g., `file [AABBCCDD].txt`) for validation, or tags unlabeled files by renaming them.
- **Complete Process Audit Log**: Records full application lifecycle from start to finish with timestamps in `process.log` (inputs, scanning, hashing, matches, corruptions, renames, and summaries).
- **Automated Reporting**: Logs detailed corruption events to `corrupted_report.md` and missing files to `missing_report.md` with timestamps and source references.
- **No Dependencies**: Built entirely using Python standard libraries.

## Installation

Ensure you have Python 3 installed. No external packages are required.

```bash
git clone https://github.com/yourusername/checkhash.git
cd checkhash
```

## Usage

1. Run the script:
   ```bash
   python main.py
   ```
2. Follow the interactive prompts:
   - **Select hash**: Enter a supported algorithm (e.g., `sha256`, `crc32`).
   - **Directory**: Provide the path to the folder you wish to process.

## How it Works

### Standard Hashfile Mode (MD5, SHA256, etc.)
1. **First Run**: Calculates hashes for all files and saves them to `<directory_name>.<algorithm>`.
2. **Subsequent Runs**: 
   - Compares current files against the stored records.
   - Successful matches are hidden for clarity.
   - New files are appended to the hash file.
   - Corrupted files are preserved in the hash file (keeping the original hash as proof) and logged to `corrupted_report.md`.
   - Missing files are retained in the hash file (the record is not deleted) and logged to `missing_report.md`.

### Special CRC32 Mode
1. **Filename Scan**: Searches filenames for 8-character hex codes in `[ ]`, `( )`, or `{ }`.
2. **Validation**: If a code is found, the file's current CRC32 is verified against it.
3. **Auto-Tagging**: If no code is found, the script calculates the CRC32 and renames the file to include the hash (e.g., `movie.mp4` → `movie [A1B2C3D4].mp4`).

## Example Output (Standard Mode)

```text
Starting program...
Supported algorithms: md5, sha1, sha224, sha256, sha384, sha512, blake2b, blake2s, crc32
Select hash: sha256
Directory: ./backups
Found 4 files to process.
Hash file 'backups.sha256' already exists. Validating...

( 25.00%) 1: 5891b5b355... *image.png [CORRUPT]
(100.00%) 4: c912c89872... *new_notes.txt [NEW]

--- Final Summary ---
Total files in directory: 4
Validated files (Matches): 2
Corrupt files (Mismatches): 1
New files (Not exists before): 1
Files not exists now (Missing): 0

Change detected. Updating records...
Hash file 'backups.sha256' updated with 1 NEW entries.
Corrupted entries PRESERVED in 'backups.sha256' (using original hashes).
Missing entries RETAINED in 'backups.sha256'.
Corrupted files details logged in: backups/corrupted_report.md
Missing files details logged in: backups/missing_report.md
```

## Reports & Logs

### `process.log`
Maintains a complete timestamped log of every session from getting inputs to session finish, stored in the root directory:
```text
================================================================================
CheckHash Process Session Started: 2026-08-24 23:50:00
================================================================================
[2026-08-24 23:50:00] [INIT] Starting program...
[2026-08-24 23:50:00] [INPUT] Supported algorithms: md5, sha1, sha224, sha256, sha384, sha512, blake2b, blake2s, crc32
[2026-08-24 23:50:02] [INPUT] Selected hash algorithm: 'sha256'
[2026-08-24 23:50:05] [INPUT] Directory input: './backups'
[2026-08-24 23:50:05] [CONFIG] Process log file established at: /path/to/checkhash/process.log
[2026-08-24 23:50:05] [CONFIG] Target hash record file: backups/backups.sha256
[2026-08-24 23:50:05] [SCAN] Scanning directory './backups' for files...
[2026-08-24 23:50:05] [SCAN] Found 4 file(s) to process.
[2026-08-24 23:50:05] [MODE] Standard Hashfile Validation Mode active. Loaded 4 existing record(s) from 'backups.sha256'.
[2026-08-24 23:50:05] [CORRUPT] [1/4] image.png (2048 bytes) - Found: 5891b5b355... != Expected: a1b2c3d4e5... [MISMATCH]
[2026-08-24 23:50:05] [MATCH] [2/4] document.pdf (10240 bytes) - Hash: 7b8c9d0e1f... [OK]
[2026-08-24 23:50:05] [MATCH] [3/4] archive.zip (1048576 bytes) - Hash: 3e4f5a6b7c... [OK]
[2026-08-24 23:50:05] [NEW] [4/4] new_notes.txt (512 bytes) - Hash: c912c89872... [NEW FILE]
[2026-08-24 23:50:05] [SUMMARY] Total files in directory: 4
[2026-08-24 23:50:05] [SUMMARY] Validated files (Matches): 2
[2026-08-24 23:50:05] [SUMMARY] Corrupted files (Mismatches): 1
[2026-08-24 23:50:05] [SUMMARY] New files (Not exists before): 1
[2026-08-24 23:50:05] [SUMMARY] Files not exists now (Missing): 0
[2026-08-24 23:50:05] [UPDATE] Hash file 'backups.sha256' updated with 1 new entry/entries.
[2026-08-24 23:50:05] [UPDATE] Corrupted entries preserved in 'backups.sha256' with original hashes.
[2026-08-24 23:50:05] [REPORT] Corrupted file details appended to 'backups/corrupted_report.md'.
[2026-08-24 23:50:05] [SYSTEM] Launched file explorer for directory './backups'.
[2026-08-24 23:50:05] [FINISH] Session completed in 5.32s. Total files processed: 4.
================================================================================
```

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

MIT