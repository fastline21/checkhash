use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HashAlgorithm {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
    Blake2b,
    Blake2s,
    Crc32,
}

impl HashAlgorithm {
    pub fn as_str(&self) -> &'static str {
        match self {
            HashAlgorithm::Md5 => "md5",
            HashAlgorithm::Sha1 => "sha1",
            HashAlgorithm::Sha224 => "sha224",
            HashAlgorithm::Sha256 => "sha256",
            HashAlgorithm::Sha384 => "sha384",
            HashAlgorithm::Sha512 => "sha512",
            HashAlgorithm::Blake2b => "blake2b",
            HashAlgorithm::Blake2s => "blake2s",
            HashAlgorithm::Crc32 => "crc32",
        }
    }

    pub fn all() -> Vec<&'static str> {
        vec![
            "md5", "sha1", "sha224", "sha256", "sha384", "sha512", "blake2b", "blake2s", "crc32",
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRequest {
    pub paths: Vec<String>,
    pub algorithm: HashAlgorithm,
    pub save_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum FileStatus {
    Match,
    Corrupt,
    New,
    Hashed,
    Renamed,
    Missing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileResult {
    pub relative_path: String,
    pub status: FileStatus,
    pub calculated_hash: Option<String>,
    pub expected_hash: Option<String>,
    pub size_bytes: u64,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub current: usize,
    pub total: usize,
    pub overall_percent: f64,
    pub file_percent: f64,
    pub current_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub algorithm: String,
    pub mode: String,
    pub base_dir: String,
    pub output_dir: String,
    pub hash_file_path: Option<String>,
    pub corrupted_report_path: Option<String>,
    pub missing_report_path: Option<String>,
    pub process_log_path: String,
    pub total_files: usize,
    pub matches: usize,
    pub mismatches: usize,
    pub new_files: usize,
    pub missing_files: usize,
    pub renamed_files: usize,
    pub errors: usize,
    pub cancelled: bool,
    pub duration_secs: f64,
    pub results: Vec<FileResult>,
}
