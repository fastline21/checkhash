use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Local;

pub struct ProcessLogger {
    log_path: PathBuf,
}

impl ProcessLogger {
    pub fn new(log_path: PathBuf) -> Self {
        Self { log_path }
    }

    pub fn write_header(&self, title: &str) {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S");
        let sep = "=".repeat(80);
        let text = format!("\n{sep}\n{title}: {now}\n{sep}\n");
        self.append_raw(&text);
    }

    pub fn log(&self, tag: &str, message: &str) {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S");
        let entry = format!("[{now}] [{tag}] {message}\n");
        self.append_raw(&entry);
    }

    pub fn write_footer(&self, duration_secs: f64, total_processed: usize) {
        let sep = "=".repeat(80);
        self.log(
            "FINISH",
            &format!(
                "Session completed in {:.2}s. Total files processed: {}.",
                duration_secs, total_processed
            ),
        );
        self.append_raw(&format!("{sep}\n"));
    }

    fn append_raw(&self, content: &str) {
        if let Some(parent) = self.log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
        {
            let _ = file.write_all(content.as_bytes());
        }
    }
}

pub struct ReportEntry {
    pub timestamp: String,
    pub source: String,
    pub file: String,
}

pub fn append_markdown_report(
    report_path: &Path,
    column_name: &str,
    entries: &[ReportEntry],
) -> std::io::Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    if let Some(parent) = report_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let needs_header = !report_path.exists()
        || fs::metadata(report_path)
            .map(|m| m.len() == 0)
            .unwrap_or(true);

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(report_path)?;

    if needs_header {
        writeln!(file, "| Timestamp | Source | {column_name} |")?;
        writeln!(file, "| --- | --- | --- |")?;
    }

    for entry in entries {
        writeln!(
            file,
            "| {} | {} | {} |",
            entry.timestamp, entry.source, entry.file
        )?;
    }

    Ok(())
}
