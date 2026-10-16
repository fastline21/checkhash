import hashlib
import os
import platform
import subprocess
import datetime
import zlib
import re

class CRC32Wrapper:
    def __init__(self):
        self.crc = 0
    def update(self, data):
        self.crc = zlib.crc32(data, self.crc)
    def hexdigest(self):
        return format(self.crc & 0xFFFFFFFF, '08x')

class ProcessLogger:
    def __init__(self, log_path):
        self.log_file = log_path
        self.start_time = datetime.datetime.now()

    def log(self, tag, message):
        now_str = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")
        entry = f"[{now_str}] [{tag}] {message}"
        if self.log_file:
            try:
                with open(self.log_file, "a", encoding="utf-8") as f:
                    f.write(entry + "\n")
            except Exception:
                pass

    def write_header(self, title):
        now_str = self.start_time.strftime("%Y-%m-%d %H:%M:%S")
        sep = "=" * 80
        header_text = f"\n{sep}\n{title}: {now_str}\n{sep}"
        if self.log_file:
            try:
                with open(self.log_file, "a", encoding="utf-8") as f:
                    f.write(header_text + "\n")
            except Exception:
                pass

    def write_footer(self, duration_sec, total_processed):
        sep = "=" * 80
        self.log("FINISH", f"Session completed in {duration_sec:.2f}s. Total files processed: {total_processed}.")
        footer_text = f"{sep}\n"
        if self.log_file:
            try:
                with open(self.log_file, "a", encoding="utf-8") as f:
                    f.write(footer_text)
            except Exception:
                pass

# Root directory where main.py is located
ROOT_DIR = os.path.dirname(os.path.abspath(__file__))
process_log_path = os.path.join(ROOT_DIR, "process.log")

# Initialize process logger in root directory
logger = ProcessLogger(process_log_path)
logger.write_header("CheckHash Process Session Started")
logger.log("INIT", "Starting program...")
logger.log("CONFIG", f"Process log file established at: {process_log_path}")

# Start program
print("Starting program...")

# Select option hash
supported_algorithms = ["md5", "sha1", "sha224", "sha256", "sha384", "sha512", "blake2b", "blake2s", "crc32"]
print(f"Supported algorithms: {', '.join(supported_algorithms)}")
logger.log("INPUT", f"Supported algorithms: {', '.join(supported_algorithms)}")

option_hash = input("Select hash: ").lower().strip()
logger.log("INPUT", f"Selected hash algorithm: '{option_hash}'")

# Check current directory
check_dir_path = input("Directory: ").strip().strip('"\'')
logger.log("INPUT", f"Directory input: '{check_dir_path}'")

# Validate hash option
if option_hash not in supported_algorithms:
    err_msg = f"Unsupported hash algorithm: '{option_hash}'. Please use one of: {', '.join(supported_algorithms)}"
    print(err_msg)
    logger.log("ERROR", err_msg)
    logger.write_footer((datetime.datetime.now() - logger.start_time).total_seconds(), 0)
    exit()

# Validate directory path
if not os.path.exists(check_dir_path):
    err_msg = f"Directory does not exist: {check_dir_path}"
    print(err_msg)
    logger.log("ERROR", err_msg)
    logger.write_footer((datetime.datetime.now() - logger.start_time).total_seconds(), 0)
    exit()

if not os.path.isdir(check_dir_path):
    err_msg = f"Specified path is not a directory: {check_dir_path}"
    print(err_msg)
    logger.log("ERROR", err_msg)
    logger.write_footer((datetime.datetime.now() - logger.start_time).total_seconds(), 0)
    exit()

# Printing chosen directory
print(f"Your directory to check files is {check_dir_path}")

# Get the base name of the directory (e.g., 'checkhash' from '.../checkhash')
dir_basename = os.path.basename(os.path.normpath(check_dir_path))
# Construct the output hash file path in a cross-platform way
current_hash = os.path.join(check_dir_path, f"{dir_basename}.{option_hash}")
logger.log("CONFIG", f"Target hash record file: {current_hash}")

# Collect all files to be hashed/validated to show progress
print("Collecting files...")
logger.log("SCAN", f"Scanning directory '{check_dir_path}' for files...")

files_to_process = []
for root, dirs, files in os.walk(check_dir_path):
    for file in files:
        file_path = os.path.join(root, file)
        # Exclude the output hash file from being hashed (relevant for non-crc32 modes)
        if option_hash != "crc32" and os.path.normpath(file_path) == os.path.normpath(current_hash):
            continue
        # Also exclude report and log files if they exist
        if file in ["corrupted_report.md", "missing_report.md", "process.log"]:
            continue
        if os.path.normpath(file_path) == os.path.normpath(process_log_path):
            continue
        files_to_process.append(file_path)

total_files = len(files_to_process)
logger.log("SCAN", f"Found {total_files} file(s) to process.")

if total_files == 0:
    print("No files to process in the specified directory.")
    logger.log("WARN", "No files to process in the specified directory.")
    logger.write_footer((datetime.datetime.now() - logger.start_time).total_seconds(), 0)
    exit()

print(f"Found {total_files} files to process.")

# Mode setup
is_crc_filename_mode = (option_hash == "crc32")
is_validation = False
existing_hashes = {}

if is_crc_filename_mode:
    logger.log("MODE", "Special CRC32 Filename Mode active (inspecting/tagging filenames).")
else:
    is_validation = os.path.exists(current_hash)
    if is_validation:
        print(f"Hash file '{os.path.basename(current_hash)}' already exists. Validating...")
        try:
            with open(current_hash, "r", encoding="utf-8") as f:
                for line in f:
                    line = line.strip()
                    if line:
                        parts = line.split(" *", 1)
                        if len(parts) == 2:
                            h, path = parts
                            existing_hashes[path] = h
            logger.log("MODE", f"Standard Hashfile Validation Mode active. Loaded {len(existing_hashes)} existing record(s) from '{os.path.basename(current_hash)}'.")
        except Exception as e:
            print(f"Error reading existing hash file: {e}")
            logger.log("ERROR", f"Error reading existing hash file '{current_hash}': {e}")
            is_validation = False
    else:
        logger.log("MODE", f"Standard Hashfile Initial Creation Mode active. New record file will be created at '{os.path.basename(current_hash)}'.")

# Result states
result_hash = []
corrupted_log_entries = []
matches = 0
mismatches = 0
new_files = 0
new_file_results = []
renamed_files = 0
seen_files = set()
missing_log_entries = []

# Pattern for CRC32 in filename: [AABBCCDD] or (AABBCCDD) or {AABBCCDD}
crc_pattern = re.compile(r'[\[\({]([0-9a-fA-F]{8})[\]\)}]')

# Loop through collected files and calculate hashes
for i, file_path in enumerate(files_to_process):
    count = i + 1
    relative_path = os.path.relpath(file_path, check_dir_path)
    try:
        file_size = os.path.getsize(file_path)
        seen_files.add(relative_path)
        filename = os.path.basename(file_path)

        # Hash calculation
        with open(file_path, "rb") as f:
            if option_hash == "crc32":
                file_hash = CRC32Wrapper()
            else:
                file_hash = hashlib.new(option_hash)
            bytes_read = 0
            while chunk := f.read(8192):
                file_hash.update(chunk)
                bytes_read += len(chunk)
                if file_size > 10 * 1024 * 1024:
                    hashing_percent = (bytes_read / file_size) * 100
                    overall_percent = (count / total_files) * 100
                    print(f"({overall_percent:6.2f}%) Hashing [{hashing_percent:3.0f}%] {relative_path}", end='\r')

            calculated_hash = file_hash.hexdigest()

        # Logic separation
        if is_crc_filename_mode:
            match = crc_pattern.search(filename)
            if match:
                expected_crc = match.group(1).lower()
                if calculated_hash.lower() == expected_crc:
                    matches += 1
                    logger.log("MATCH", f"[{count}/{total_files}] {relative_path} ({file_size} bytes) - CRC32: {calculated_hash} [OK]")
                else:
                    mismatches += 1
                    print(f"({(count/total_files)*100:6.2f}%) {count}: {calculated_hash} (Found) != {expected_crc} (Name) *{relative_path} [CORRUPT]".ljust(120))
                    timestamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")
                    corrupted_log_entries.append({
                        "hashfile": "FILENAME_CRC",
                        "file": relative_path,
                        "timestamp": timestamp
                    })
                    logger.log("CORRUPT", f"[{count}/{total_files}] {relative_path} ({file_size} bytes) - Found: {calculated_hash} != Name: {expected_crc} [MISMATCH]")
            else:
                # No CRC in filename, rename it
                name, ext = os.path.splitext(file_path)
                new_path = f"{name} [{calculated_hash.upper()}]{ext}"
                try:
                    os.rename(file_path, new_path)
                    renamed_files += 1
                    print(f"({(count/total_files)*100:6.2f}%) {count}: RENAMED -> {os.path.basename(new_path)}".ljust(120))
                    logger.log("RENAME", f"[{count}/{total_files}] {relative_path} -> {os.path.basename(new_path)} ({file_size} bytes) - CRC32: {calculated_hash}")
                except Exception as e:
                    print(f"\nCould not rename {relative_path}: {e}")
                    logger.log("ERROR", f"[{count}/{total_files}] Could not rename '{relative_path}': {e}")
        else:
            # Standard Hashfile Logic
            result = f"{calculated_hash} *{relative_path}"
            if is_validation:
                if relative_path in existing_hashes:
                    if calculated_hash == existing_hashes[relative_path]:
                        matches += 1
                        result_hash.append(result)
                        logger.log("MATCH", f"[{count}/{total_files}] {relative_path} ({file_size} bytes) - Hash: {calculated_hash} [OK]")
                        continue
                    else:
                        mismatches += 1
                        timestamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")
                        corrupted_log_entries.append({
                            "hashfile": os.path.basename(current_hash),
                            "file": relative_path,
                            "timestamp": timestamp
                        })
                        result_hash.append(f"{existing_hashes[relative_path]} *{relative_path}")
                        print(f"({(count/total_files)*100:6.2f}%) {count}: {result} [CORRUPT]".ljust(120))
                        logger.log("CORRUPT", f"[{count}/{total_files}] {relative_path} ({file_size} bytes) - Found: {calculated_hash} != Expected: {existing_hashes[relative_path]} [MISMATCH]")
                else:
                    new_files += 1
                    new_file_results.append(result)
                    result_hash.append(result)
                    print(f"({(count/total_files)*100:6.2f}%) {count}: {result} [NEW]".ljust(120))
                    logger.log("NEW", f"[{count}/{total_files}] {relative_path} ({file_size} bytes) - Hash: {calculated_hash} [NEW FILE]")
            else:
                print(f"({(count/total_files)*100:6.2f}%) {count}: {result}".ljust(120))
                result_hash.append(result)
                logger.log("HASHED", f"[{count}/{total_files}] {relative_path} ({file_size} bytes) - Hash: {calculated_hash}")

    except (IOError, OSError) as e:
        print(f"\nCould not read file {file_path}: {e}")
        logger.log("IO_ERROR", f"[{count}/{total_files}] Could not read file '{relative_path}': {e}")

# Missing check for hashfile mode
missing_files = []
if is_validation:
    for path in existing_hashes:
        if path not in seen_files:
            missing_files.append(path)
            timestamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")
            missing_log_entries.append({
                "hashfile": os.path.basename(current_hash),
                "file": path,
                "timestamp": timestamp
            })
            logger.log("MISSING", f"{path} - Recorded in '{os.path.basename(current_hash)}' but missing on disk.")

# Summary
print("\n--- Final Summary ---")
print(f"Total files in directory: {total_files}")
logger.log("SUMMARY", f"Total files in directory: {total_files}")

if is_crc_filename_mode:
    print(f"Correct CRC in Name: {matches}")
    print(f"Corrupt CRC in Name: {mismatches}")
    print(f"Files Renamed with CRC: {renamed_files}")
    logger.log("SUMMARY", f"Correct CRC in Name: {matches}")
    logger.log("SUMMARY", f"Corrupt CRC in Name: {mismatches}")
    logger.log("SUMMARY", f"Files Renamed with CRC: {renamed_files}")
else:
    print(f"Validated files (Matches): {matches}")
    print(f"Corrupt files (Mismatches): {mismatches}")
    print(f"New files (Not exists before): {new_files}")
    print(f"Files not exists now (Missing): {len(missing_files)}")
    logger.log("SUMMARY", f"Validated files (Matches): {matches}")
    logger.log("SUMMARY", f"Corrupt files (Mismatches): {mismatches}")
    logger.log("SUMMARY", f"New files (Not exists before): {new_files}")
    logger.log("SUMMARY", f"Files not exists now (Missing): {len(missing_files)}")

# Updates
if not is_crc_filename_mode:
    if is_validation:
        if new_files > 0:
            print(f"\n{new_files} new files detected. Appending to {os.path.basename(current_hash)}...")
            try:
                # Ensure we have a newline before appending if the file doesn't have one
                with open(current_hash, "rb+") as f:
                    f.seek(0, 2)
                    if f.tell() > 0:
                        f.seek(-1, 2)
                        if f.read(1) != b'\n':
                            f.write(b'\n')
                with open(current_hash, "a", encoding="utf-8") as f:
                    for entry in new_file_results:
                        f.write(entry + "\n")
                print(f"Hash file updated with {new_files} NEW entries.")
                logger.log("UPDATE", f"Hash file '{os.path.basename(current_hash)}' updated with {new_files} new entry/entries.")
            except Exception as e:
                print(f"Error updating hash file: {e}")
                logger.log("ERROR", f"Error updating hash file '{current_hash}': {e}")
        
        if mismatches > 0:
            print(f"Corrupted entries PRESERVED in {os.path.basename(current_hash)} (using original hashes).")
            logger.log("UPDATE", f"Corrupted entries preserved in '{os.path.basename(current_hash)}' with original hashes.")
        
        if len(missing_files) > 0:
            print(f"Missing entries RETAINED in {os.path.basename(current_hash)}.")
            logger.log("UPDATE", f"Missing entries retained in '{os.path.basename(current_hash)}'.")

        if new_files == 0 and mismatches == 0 and len(missing_files) == 0:
            print("\nNo changes detected. Integrity preserved.")
            logger.log("UPDATE", "No changes detected. Integrity preserved.")
    else:
        # Initial creation
        if total_files > 0:
            with open(current_hash, "w", encoding="utf-8") as filehash:
                for content_hash in result_hash:
                    filehash.write("%s\n" % content_hash)
            print(f"Hash file saved at: {current_hash}")
            logger.log("UPDATE", f"Hash file created and saved at '{current_hash}'.")

# Corrupted Report
if mismatches > 0:
    report_file = os.path.join(check_dir_path, "corrupted_report.md")
    with open(report_file, "a", encoding="utf-8") as f:
        if not os.path.exists(report_file) or os.path.getsize(report_file) == 0:
            f.write("| Timestamp | Source | Corrupted File |\n")
            f.write("| --- | --- | --- |\n")
        source = "FILENAME_CRC" if is_crc_filename_mode else os.path.basename(current_hash)
        for entry in corrupted_log_entries:
            f.write(f"| {entry['timestamp']} | {source} | {entry['file']} |\n")
    print(f"Corrupted files details logged in: {report_file}")
    logger.log("REPORT", f"Corrupted file details appended to '{report_file}'.")

# Missing Report
if len(missing_log_entries) > 0:
    report_file = os.path.join(check_dir_path, "missing_report.md")
    with open(report_file, "a", encoding="utf-8") as f:
        if not os.path.exists(report_file) or os.path.getsize(report_file) == 0:
            f.write("| Timestamp | Source | Missing File |\n")
            f.write("| --- | --- | --- |\n")
        source = os.path.basename(current_hash)
        for entry in missing_log_entries:
            f.write(f"| {entry['timestamp']} | {source} | {entry['file']} |\n")
    print(f"Missing files details logged in: {report_file}")
    logger.log("REPORT", f"Missing file details appended to '{report_file}'.")

# Open folder
try:
    if platform.system() == "Windows":
        os.startfile(check_dir_path)
    elif platform.system() == "Darwin":
        subprocess.Popen(["open", check_dir_path])
    logger.log("SYSTEM", f"Launched file explorer for directory '{check_dir_path}'.")
except Exception as e:
    logger.log("WARN", f"Could not open directory in file explorer: {e}")

elapsed_seconds = (datetime.datetime.now() - logger.start_time).total_seconds()
logger.write_footer(elapsed_seconds, total_files)

print("Stopping program... Thank you :)")