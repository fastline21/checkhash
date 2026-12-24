use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use blake2::{Blake2b512, Blake2s256};
use crc32fast::Hasher as Crc32Hasher;
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};

use crate::models::HashAlgorithm;

const CHUNK_SIZE: usize = 64 * 1024;
const PROGRESS_THRESHOLD_BYTES: u64 = 10 * 1024 * 1024;

enum DynamicHasher {
    Md5(Md5),
    Sha1(Sha1),
    Sha224(Sha224),
    Sha256(Sha256),
    Sha384(Sha384),
    Sha512(Sha512),
    Blake2b(Blake2b512),
    Blake2s(Blake2s256),
    Crc32(Crc32Hasher),
}

impl DynamicHasher {
    fn new(algo: HashAlgorithm) -> Self {
        match algo {
            HashAlgorithm::Md5 => DynamicHasher::Md5(Md5::new()),
            HashAlgorithm::Sha1 => DynamicHasher::Sha1(Sha1::new()),
            HashAlgorithm::Sha224 => DynamicHasher::Sha224(Sha224::new()),
            HashAlgorithm::Sha256 => DynamicHasher::Sha256(Sha256::new()),
            HashAlgorithm::Sha384 => DynamicHasher::Sha384(Sha384::new()),
            HashAlgorithm::Sha512 => DynamicHasher::Sha512(Sha512::new()),
            HashAlgorithm::Blake2b => DynamicHasher::Blake2b(Blake2b512::new()),
            HashAlgorithm::Blake2s => DynamicHasher::Blake2s(Blake2s256::new()),
            HashAlgorithm::Crc32 => DynamicHasher::Crc32(Crc32Hasher::new()),
        }
    }

    fn update(&mut self, data: &[u8]) {
        match self {
            DynamicHasher::Md5(h) => h.update(data),
            DynamicHasher::Sha1(h) => h.update(data),
            DynamicHasher::Sha224(h) => h.update(data),
            DynamicHasher::Sha256(h) => h.update(data),
            DynamicHasher::Sha384(h) => h.update(data),
            DynamicHasher::Sha512(h) => h.update(data),
            DynamicHasher::Blake2b(h) => h.update(data),
            DynamicHasher::Blake2s(h) => h.update(data),
            DynamicHasher::Crc32(h) => h.update(data),
        }
    }

    fn finalize_hex(self) -> String {
        match self {
            DynamicHasher::Md5(h) => hex::encode(h.finalize()),
            DynamicHasher::Sha1(h) => hex::encode(h.finalize()),
            DynamicHasher::Sha224(h) => hex::encode(h.finalize()),
            DynamicHasher::Sha256(h) => hex::encode(h.finalize()),
            DynamicHasher::Sha384(h) => hex::encode(h.finalize()),
            DynamicHasher::Sha512(h) => hex::encode(h.finalize()),
            DynamicHasher::Blake2b(h) => hex::encode(h.finalize()),
            DynamicHasher::Blake2s(h) => hex::encode(h.finalize()),
            DynamicHasher::Crc32(h) => format!("{:08x}", h.finalize()),
        }
    }
}

pub enum HashOutcome {
    Digest(String),
    Cancelled,
}

pub fn compute_file_hash<F>(
    path: &Path,
    algo: HashAlgorithm,
    file_size: u64,
    cancel_flag: &AtomicBool,
    mut on_file_progress: F,
) -> io::Result<HashOutcome>
where
    F: FnMut(f64),
{
    let mut file = File::open(path)?;
    let mut hasher = DynamicHasher::new(algo);
    let mut buffer = vec![0u8; CHUNK_SIZE];
    let mut bytes_read: u64 = 0;
    let mut last_reported_percent: i32 = -1;

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            return Ok(HashOutcome::Cancelled);
        }
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        bytes_read += n as u64;

        if file_size > PROGRESS_THRESHOLD_BYTES {
            let pct = ((bytes_read as f64 / file_size as f64) * 100.0).min(100.0);
            let pct_int = pct as i32;
            if pct_int != last_reported_percent {
                last_reported_percent = pct_int;
                on_file_progress(pct);
            }
        }
    }

    Ok(HashOutcome::Digest(hasher.finalize_hex()))
}
