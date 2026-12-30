use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use chrono::Local;
use regex::Regex;
use walkdir::WalkDir;

use crate::hasher::{compute_file_hash, HashOutcome};
use crate::models::{FileResult, FileStatus, HashAlgorithm, ProgressEvent, ScanRequest, ScanSummary};
use crate::reports::{append_markdown_report, ProcessLogger, ReportEntry};

const EXCLUDED_FILENAMES: [&str; 3] = ["corrupted_report.md", "missing_report.md", "process.log"];

fn normalize_path_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn common_parent_dir(paths: &[PathBuf]) -> PathBuf {
    if paths.is_empty() {
        return PathBuf::from(".");
    }
    if paths.len() == 1 {
        let p = &paths[0];
        if p.is_dir() {
            return p.clone();
        }
        return p.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    }

    let first_dir = if paths[0].is_dir() {
        paths[0].clone()
    } else {
        paths[0]
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    };

    let mut common = first_dir;
    for p in &paths[1..] {
        let dir = if p.is_dir() {
            p.as_path()
        } else {
            p.parent().unwrap_or_else(|| Path::new("."))
        };
        while !dir.starts_with(&common) {
            if !common.pop() {
                break;
            }
        }
    }
    common
}

fn collect_files(
    input_paths: &[PathBuf],
    excluded_hash_file: Option<&Path>,
    process_log_path: &Path,
) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut collected = Vec::new();

    for input in input_paths {
        if input.is_dir() {
            for entry in WalkDir::new(input).into_iter().filter_map(|e| e.ok()) {
                if entry.file_type().is_file() {
                    let p = entry.into_path();
                    if should_include(&p, excluded_hash_file, process_log_path) && seen.insert(p.clone()) {
                        collected.push(p);
                    }
                }
            }
        } else if input.is_file() {
            if should_include(input, excluded_hash_file, process_log_path) && seen.insert(input.clone()) {
                collected.push(input.clone());
            }
        }
    }

    collected.sort();
    collected
}

fn should_include(path: &Path, excluded_hash_file: Option<&Path>, process_log_path: &Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if EXCLUDED_FILENAMES.contains(&name) {
            return false;
        }
    }
    if path == process_log_path {
        return false;
    }
    if let Some(hash_file) = excluded_hash_file {
        if path == hash_file {
            return false;
        }
    }
    true
}

fn load_existing_hashes(hash_file: &Path) -> Result<HashMap<String, String>, String> {
    let file = File::open(hash_file).map_err(|e| e.to_string())?;
    let reader = BufReader::new(file);
    let mut map = HashMap::new();
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((hash, rel)) = trimmed.split_once(" *") {
            map.insert(rel.replace('\\', "/"), hash.to_string());
        }
    }
    Ok(map)
}

pub fn run_scan<F>(
    request: ScanRequest,
    cancel_flag: &AtomicBool,
    mut on_progress: F,
) -> Result<ScanSummary, String>
where
    F: FnMut(ProgressEvent),
{
    let start = Instant::now();
    if request.paths.is_empty() {
        return Err("No files or folders selected.".to_string());
    }

    let input_paths: Vec<PathBuf> = request.paths.iter().map(PathBuf::from).collect();
    for p in &input_paths {
        if !p.exists() {
            return Err(format!("Path does not exist: {}", p.display()));
        }
    }

    let base_dir = common_parent_dir(&input_paths);
    let output_dir = match &request.save_dir {
        Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir.trim()),
        _ => base_dir.clone(),
    };

    if !output_dir.exists() {
        fs::create_dir_all(&output_dir)
            .map_err(|e| format!("Failed to create output directory: {e}"))?;
    }

    let process_log_path = output_dir.join("process.log");
    let logger = ProcessLogger::new(process_log_path.clone());
    logger.write_header("CheckHash Process Session Started");
    logger.log("INIT", "Starting scan...");
    logger.log(
        "INPUT",
        &format!("Selected hash algorithm: '{}'", request.algorithm.as_str()),
    );
    logger.log("CONFIG", &format!("Base directory: {}", base_dir.display()));
    logger.log("CONFIG", &format!("Output directory: {}", output_dir.display()));

    let dir_basename = base_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("checkhash");

    let is_crc_filename_mode = request.algorithm == HashAlgorithm::Crc32;
    let hash_file_path = output_dir.join(format!("{dir_basename}.{}", request.algorithm.as_str()));
    let excluded_hash_file = if is_crc_filename_mode {
        None
    } else {
        Some(hash_file_path.as_path())
    };

    let files_to_process = collect_files(&input_paths, excluded_hash_file, &process_log_path);
    let total_files = files_to_process.len();
    logger.log("SCAN", &format!("Found {total_files} file(s) to process."));

    if total_files == 0 {
        let duration = start.elapsed().as_secs_f64();
        logger.log("WARN", "No files to process.");
        logger.write_footer(duration, 0);
        return Ok(ScanSummary {
            algorithm: request.algorithm.as_str().to_string(),
            mode: if is_crc_filename_mode {
                "CRC32 Filename Mode".to_string()
            } else {
                "Standard Hashfile Mode".to_string()
            },
            base_dir: base_dir.to_string_lossy().to_string(),
            output_dir: output_dir.to_string_lossy().to_string(),
            hash_file_path: if is_crc_filename_mode {
                None
            } else {
                Some(hash_file_path.to_string_lossy().to_string())
            },
            corrupted_report_path: None,
            missing_report_path: None,
            process_log_path: process_log_path.to_string_lossy().to_string(),
            total_files: 0,
            matches: 0,
            mismatches: 0,
            new_files: 0,
            missing_files: 0,
            renamed_files: 0,
            errors: 0,
            cancelled: false,
            duration_secs: duration,
            results: vec![],
        });
    }

    let mut is_validation = false;
    let mut existing_hashes: HashMap<String, String> = HashMap::new();

    if is_crc_filename_mode {
        logger.log("MODE", "Special CRC32 Filename Mode active.");
    } else if hash_file_path.exists() {
        match load_existing_hashes(&hash_file_path) {
            Ok(map) => {
                is_validation = true;
                logger.log(
                    "MODE",
                    &format!(
                        "Standard Hashfile Validation Mode active. Loaded {} record(s).",
                        map.len()
                    ),
                );
                existing_hashes = map;
            }
            Err(e) => {
                logger.log("ERROR", &format!("Error reading existing hash file: {e}"));
            }
        }
    } else {
        logger.log(
            "MODE",
            &format!(
                "Standard Hashfile Initial Creation Mode active. Target: {}",
                hash_file_path.display()
            ),
        );
    }

    let crc_pattern = Regex::new(r"[\[\({]([0-9a-fA-F]{8})[\]\)}]").unwrap();

    let mut results = Vec::with_capacity(total_files);
    let mut initial_hash_lines = Vec::new();
    let mut new_file_lines = Vec::new();
    let mut corrupted_entries = Vec::new();
    let mut missing_entries = Vec::new();
    let mut seen_rel_paths = HashSet::new();

    let mut matches = 0usize;
    let mut mismatches = 0usize;
    let mut new_files = 0usize;
    let mut renamed_files = 0usize;
    let mut errors = 0usize;
    let mut cancelled = false;

    let hash_file_name = hash_file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("hashes")
        .to_string();

    for (idx, file_path) in files_to_process.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            cancelled = true;
            logger.log("CANCEL", "Scan cancelled by user.");
            break;
        }

        let count = idx + 1;
        let rel_path_buf = file_path
            .strip_prefix(&base_dir)
            .unwrap_or(file_path.as_path())
            .to_path_buf();
        let relative_path = normalize_path_key(&rel_path_buf);
        seen_rel_paths.insert(relative_path.clone());

        let overall_percent = (count as f64 / total_files as f64) * 100.0;
        on_progress(ProgressEvent {
            current: count,
            total: total_files,
            overall_percent,
            file_percent: 0.0,
            current_file: relative_path.clone(),
        });

        let file_size = match fs::metadata(file_path) {
            Ok(meta) => meta.len(),
            Err(e) => {
                errors += 1;
                logger.log(
                    "IO_ERROR",
                    &format!("[{count}/{total_files}] Could not read '{relative_path}': {e}"),
                );
                results.push(FileResult {
                    relative_path,
                    status: FileStatus::Error,
                    calculated_hash: None,
                    expected_hash: None,
                    size_bytes: 0,
                    message: Some(e.to_string()),
                });
                continue;
            }
        };

        let hash_res = compute_file_hash(
            file_path,
            request.algorithm,
            file_size,
            cancel_flag,
            |file_pct| {
                on_progress(ProgressEvent {
                    current: count,
                    total: total_files,
                    overall_percent,
                    file_percent: file_pct,
                    current_file: relative_path.clone(),
                });
            },
        );

        let calculated_hash = match hash_res {
            Ok(HashOutcome::Digest(h)) => h,
            Ok(HashOutcome::Cancelled) => {
                cancelled = true;
                logger.log("CANCEL", "Scan cancelled by user.");
                break;
            }
            Err(e) => {
                errors += 1;
                logger.log(
                    "IO_ERROR",
                    &format!("[{count}/{total_files}] Could not hash '{relative_path}': {e}"),
                );
                results.push(FileResult {
                    relative_path,
                    status: FileStatus::Error,
                    calculated_hash: None,
                    expected_hash: None,
                    size_bytes: file_size,
                    message: Some(e.to_string()),
                });
                continue;
            }
        };

        if is_crc_filename_mode {
            let filename = file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if let Some(caps) = crc_pattern.captures(filename) {
                let expected_crc = caps[1].to_lowercase();
                if calculated_hash.to_lowercase() == expected_crc {
                    matches += 1;
                    logger.log(
                        "MATCH",
                        &format!("[{count}/{total_files}] {relative_path} ({file_size} bytes) - CRC32: {calculated_hash} [OK]"),
                    );
                    results.push(FileResult {
                        relative_path,
                        status: FileStatus::Match,
                        calculated_hash: Some(calculated_hash),
                        expected_hash: Some(expected_crc),
                        size_bytes: file_size,
                        message: None,
                    });
                } else {
                    mismatches += 1;
                    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    corrupted_entries.push(ReportEntry {
                        timestamp,
                        source: "FILENAME_CRC".to_string(),
                        file: relative_path.clone(),
                    });
                    logger.log(
                        "CORRUPT",
                        &format!("[{count}/{total_files}] {relative_path} ({file_size} bytes) - Found: {calculated_hash} != Name: {expected_crc}"),
                    );
                    results.push(FileResult {
                        relative_path,
                        status: FileStatus::Corrupt,
                        calculated_hash: Some(calculated_hash),
                        expected_hash: Some(expected_crc),
                        size_bytes: file_size,
                        message: Some("CRC32 does not match filename tag".to_string()),
                    });
                }
            } else {
                let stem = file_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                let ext = file_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| format!(".{e}"))
                    .unwrap_or_default();
                let new_filename = format!("{stem} [{}]{ext}", calculated_hash.to_uppercase());
                let new_path = file_path.with_file_name(&new_filename);
                match fs::rename(file_path, &new_path) {
                    Ok(_) => {
                        renamed_files += 1;
                        logger.log(
                            "RENAME",
                            &format!("[{count}/{total_files}] {relative_path} -> {new_filename}"),
                        );
                        results.push(FileResult {
                            relative_path,
                            status: FileStatus::Renamed,
                            calculated_hash: Some(calculated_hash),
                            expected_hash: None,
                            size_bytes: file_size,
                            message: Some(format!("Renamed to {new_filename}")),
                        });
                    }
                    Err(e) => {
                        errors += 1;
                        logger.log(
                            "ERROR",
                            &format!("[{count}/{total_files}] Could not rename '{relative_path}': {e}"),
                        );
                        results.push(FileResult {
                            relative_path,
                            status: FileStatus::Error,
                            calculated_hash: Some(calculated_hash),
                            expected_hash: None,
                            size_bytes: file_size,
                            message: Some(format!("Rename failed: {e}")),
                        });
                    }
                }
            }
        } else {
            let record_line = format!("{calculated_hash} *{relative_path}");
            if is_validation {
                if let Some(expected) = existing_hashes.get(&relative_path) {
                    if calculated_hash == *expected {
                        matches += 1;
                        logger.log(
                            "MATCH",
                            &format!("[{count}/{total_files}] {relative_path} ({file_size} bytes) - Hash: {calculated_hash} [OK]"),
                        );
                        results.push(FileResult {
                            relative_path,
                            status: FileStatus::Match,
                            calculated_hash: Some(calculated_hash),
                            expected_hash: Some(expected.clone()),
                            size_bytes: file_size,
                            message: None,
                        });
                    } else {
                        mismatches += 1;
                        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                        corrupted_entries.push(ReportEntry {
                            timestamp,
                            source: hash_file_name.clone(),
                            file: relative_path.clone(),
                        });
                        logger.log(
                            "CORRUPT",
                            &format!("[{count}/{total_files}] {relative_path} ({file_size} bytes) - Found: {calculated_hash} != Expected: {expected}"),
                        );
                        results.push(FileResult {
                            relative_path,
                            status: FileStatus::Corrupt,
                            calculated_hash: Some(calculated_hash),
                            expected_hash: Some(expected.clone()),
                            size_bytes: file_size,
                            message: Some("Hash mismatch (original hash preserved)".to_string()),
                        });
                    }
                } else {
                    new_files += 1;
                    new_file_lines.push(record_line);
                    logger.log(
                        "NEW",
                        &format!("[{count}/{total_files}] {relative_path} ({file_size} bytes) - Hash: {calculated_hash} [NEW FILE]"),
                    );
                    results.push(FileResult {
                        relative_path,
                        status: FileStatus::New,
                        calculated_hash: Some(calculated_hash),
                        expected_hash: None,
                        size_bytes: file_size,
                        message: Some("New file appended to hash record".to_string()),
                    });
                }
            } else {
                initial_hash_lines.push(record_line);
                logger.log(
                    "HASHED",
                    &format!("[{count}/{total_files}] {relative_path} ({file_size} bytes) - Hash: {calculated_hash}"),
                );
                results.push(FileResult {
                    relative_path,
                    status: FileStatus::Hashed,
                    calculated_hash: Some(calculated_hash),
                    expected_hash: None,
                    size_bytes: file_size,
                    message: None,
                });
            }
        }
    }

    // Detect missing files (only when scanning a directory in validation mode and not cancelled)
    let scanning_directory = input_paths.iter().any(|p| p.is_dir());
    let mut missing_count = 0usize;
    if is_validation && !cancelled && scanning_directory {
        let mut missing_paths: Vec<String> = existing_hashes
            .keys()
            .filter(|k| !seen_rel_paths.contains(*k))
            .cloned()
            .collect();
        missing_paths.sort();

        for path in missing_paths {
            missing_count += 1;
            let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            missing_entries.push(ReportEntry {
                timestamp,
                source: hash_file_name.clone(),
                file: path.clone(),
            });
            logger.log(
                "MISSING",
                &format!("{path} - Recorded in '{hash_file_name}' but missing on disk."),
            );
            results.push(FileResult {
                relative_path: path.clone(),
                status: FileStatus::Missing,
                calculated_hash: None,
                expected_hash: existing_hashes.get(&path).cloned(),
                size_bytes: 0,
                message: Some("Missing on disk (entry retained)".to_string()),
            });
        }
    }

    // Write or append hash file (Standard Mode)
    if !is_crc_filename_mode && !cancelled {
        if is_validation {
            if !new_file_lines.is_empty() {
                if let Ok(mut f) = OpenOptions::new().read(true).write(true).open(&hash_file_path) {
                    if let Ok(len) = f.seek(SeekFrom::End(0)) {
                        if len > 0 {
                            let _ = f.seek(SeekFrom::End(-1));
                            let mut last_byte = [0u8; 1];
                            if f.read_exact(&mut last_byte).is_ok() && last_byte[0] != b'\n' {
                                let _ = f.write_all(b"\n");
                            }
                        }
                    }
                }
                if let Ok(mut f) = OpenOptions::new().append(true).open(&hash_file_path) {
                    for line in &new_file_lines {
                        let _ = writeln!(f, "{line}");
                    }
                    logger.log(
                        "UPDATE",
                        &format!(
                            "Hash file '{hash_file_name}' updated with {} new entry/entries.",
                            new_file_lines.len()
                        ),
                    );
                }
            }
        } else if !initial_hash_lines.is_empty() {
            if let Ok(mut f) = File::create(&hash_file_path) {
                for line in &initial_hash_lines {
                    let _ = writeln!(f, "{line}");
                }
                logger.log(
                    "UPDATE",
                    &format!("Hash file created at '{}'.", hash_file_path.display()),
                );
            }
        }
    }

    // Write reports
    let corrupted_report_path = if !corrupted_entries.is_empty() {
        let p = output_dir.join("corrupted_report.md");
        let _ = append_markdown_report(&p, "Corrupted File", &corrupted_entries);
        logger.log(
            "REPORT",
            &format!("Corrupted file details appended to '{}'.", p.display()),
        );
        Some(p.to_string_lossy().to_string())
    } else {
        None
    };

    let missing_report_path = if !missing_entries.is_empty() {
        let p = output_dir.join("missing_report.md");
        let _ = append_markdown_report(&p, "Missing File", &missing_entries);
        logger.log(
            "REPORT",
            &format!("Missing file details appended to '{}'.", p.display()),
        );
        Some(p.to_string_lossy().to_string())
    } else {
        None
    };

    let duration_secs = start.elapsed().as_secs_f64();
    logger.write_footer(duration_secs, results.len());

    Ok(ScanSummary {
        algorithm: request.algorithm.as_str().to_string(),
        mode: if is_crc_filename_mode {
            "CRC32 Filename Mode".to_string()
        } else if is_validation {
            "Standard Validation Mode".to_string()
        } else {
            "Standard Creation Mode".to_string()
        },
        base_dir: base_dir.to_string_lossy().to_string(),
        output_dir: output_dir.to_string_lossy().to_string(),
        hash_file_path: if is_crc_filename_mode {
            None
        } else {
            Some(hash_file_path.to_string_lossy().to_string())
        },
        corrupted_report_path,
        missing_report_path,
        process_log_path: process_log_path.to_string_lossy().to_string(),
        total_files,
        matches,
        mismatches,
        new_files,
        missing_files: missing_count,
        renamed_files,
        errors,
        cancelled,
        duration_secs,
        results,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_all_hash_algorithms_match_known_vectors() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("hello.txt");
        fs::write(&file_path, b"hello").unwrap();
        let cancel = AtomicBool::new(false);

        let expected = [
            (HashAlgorithm::Md5, "5d41402abc4b2a76b9719d911017c592"),
            (HashAlgorithm::Sha1, "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d"),
            (HashAlgorithm::Sha224, "ea09ae9cc6768c50fcee903ed054556e5bfc8347907f12598aa24193"),
            (HashAlgorithm::Sha256, "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"),
            (HashAlgorithm::Sha384, "59e1748777448c69de6b800d7a33bbfb9ff1b463e44354c3553bcdb9c666fa90125a3c79f90397bdf5f6a13de828684f"),
            (HashAlgorithm::Sha512, "9b71d224bd62f3785d96d46ad3ea3d73319bfbc2890caadae2dff72519673ca72323c3d99ba5c11d7c7acc6e14b8c5da0c4663475c2e5c3adef46f73bcdec043"),
            (HashAlgorithm::Crc32, "3610a686"),
        ];

        for (algo, exp) in expected {
            let outcome = compute_file_hash(&file_path, algo, 5, &cancel, |_| {}).unwrap();
            match outcome {
                HashOutcome::Digest(d) => assert_eq!(d, exp, "Mismatch for {:?}", algo),
                HashOutcome::Cancelled => panic!("Unexpected cancellation"),
            }
        }

        // Verify blake2b (128 hex chars) and blake2s (64 hex chars)
        let b2b = compute_file_hash(&file_path, HashAlgorithm::Blake2b, 5, &cancel, |_| {}).unwrap();
        if let HashOutcome::Digest(d) = b2b {
            assert_eq!(d.len(), 128);
        }
        let b2s = compute_file_hash(&file_path, HashAlgorithm::Blake2s, 5, &cancel, |_| {}).unwrap();
        if let HashOutcome::Digest(d) = b2s {
            assert_eq!(d.len(), 64);
        }
    }

    #[test]
    fn test_standard_mode_create_validate_corrupt_new_missing_and_custom_save_dir() {
        let data_dir = tempdir().unwrap();
        let save_dir = tempdir().unwrap();
        fs::write(data_dir.path().join("a.txt"), b"alpha").unwrap();
        fs::write(data_dir.path().join("b.txt"), b"beta").unwrap();

        let cancel = AtomicBool::new(false);

        // 1. Initial creation in custom save_dir
        let summary1 = run_scan(
            ScanRequest {
                paths: vec![data_dir.path().to_string_lossy().to_string()],
                algorithm: HashAlgorithm::Sha256,
                save_dir: Some(save_dir.path().to_string_lossy().to_string()),
            },
            &cancel,
            |_| {},
        )
        .unwrap();
        assert_eq!(summary1.total_files, 2);
        assert!(Path::new(summary1.hash_file_path.as_ref().unwrap()).exists());

        // 2. Modify a.txt (corrupt), delete b.txt (missing), add c.txt (new)
        fs::write(data_dir.path().join("a.txt"), b"alpha_corrupted").unwrap();
        fs::remove_file(data_dir.path().join("b.txt")).unwrap();
        fs::write(data_dir.path().join("c.txt"), b"gamma").unwrap();

        let summary2 = run_scan(
            ScanRequest {
                paths: vec![data_dir.path().to_string_lossy().to_string()],
                algorithm: HashAlgorithm::Sha256,
                save_dir: Some(save_dir.path().to_string_lossy().to_string()),
            },
            &cancel,
            |_| {},
        )
        .unwrap();

        assert_eq!(summary2.mismatches, 1);
        assert_eq!(summary2.new_files, 1);
        assert_eq!(summary2.missing_files, 1);
        assert!(summary2.corrupted_report_path.is_some());
        assert!(summary2.missing_report_path.is_some());
    }

    #[test]
    fn test_crc32_filename_mode_rename_and_validate() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("sample.txt");
        fs::write(&file_path, b"hello").unwrap();
        let cancel = AtomicBool::new(false);

        // 1. Auto-rename
        let s1 = run_scan(
            ScanRequest {
                paths: vec![dir.path().to_string_lossy().to_string()],
                algorithm: HashAlgorithm::Crc32,
                save_dir: None,
            },
            &cancel,
            |_| {},
        )
        .unwrap();
        assert_eq!(s1.renamed_files, 1);
        let renamed_path = dir.path().join("sample [3610A686].txt");
        assert!(renamed_path.exists());

        // 2. Validate match
        let s2 = run_scan(
            ScanRequest {
                paths: vec![dir.path().to_string_lossy().to_string()],
                algorithm: HashAlgorithm::Crc32,
                save_dir: None,
            },
            &cancel,
            |_| {},
        )
        .unwrap();
        assert_eq!(s2.matches, 1);
        assert_eq!(s2.mismatches, 0);
    }

    #[test]
    fn test_single_file_scan_does_not_mark_other_files_missing() {
        let dir = tempdir().unwrap();
        let file_a = dir.path().join("a.txt");
        let file_b = dir.path().join("b.txt");
        fs::write(&file_a, b"alpha").unwrap();
        fs::write(&file_b, b"beta").unwrap();
        let cancel = AtomicBool::new(false);

        // 1. Scan only a.txt
        let s1 = run_scan(
            ScanRequest {
                paths: vec![file_a.to_string_lossy().to_string()],
                algorithm: HashAlgorithm::Sha256,
                save_dir: None,
            },
            &cancel,
            |_| {},
        )
        .unwrap();
        assert_eq!(s1.total_files, 1);
        assert_eq!(s1.missing_files, 0);

        // 2. Clear and scan only b.txt from the same folder
        let s2 = run_scan(
            ScanRequest {
                paths: vec![file_b.to_string_lossy().to_string()],
                algorithm: HashAlgorithm::Sha256,
                save_dir: None,
            },
            &cancel,
            |_| {},
        )
        .unwrap();
        assert_eq!(s2.total_files, 1);
        assert_eq!(s2.new_files, 1);
        assert_eq!(s2.missing_files, 0);
        assert_eq!(s2.results.len(), 1);
        assert_eq!(s2.results[0].relative_path, "b.txt");
    }
}
