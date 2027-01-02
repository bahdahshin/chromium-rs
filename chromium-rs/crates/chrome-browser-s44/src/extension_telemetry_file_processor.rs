// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/extension_telemetry/extension_telemetry_file_processor.{h,cc}`.
//!
//! The C++ `base::FileEnumerator` lists the files of a directory in the order
//! that the file system returns them, and it lists the files of a directory
//! before those of its subdirectories. This port sorts the names of each
//! directory, so the order is the same on every file system. The read limit
//! depends on this order.
//!
//! The C++ histograms are recorded through [`Histograms`], which the caller
//! supplies. The SHA-256 of the files comes from the [`Primitives`] that the
//! caller supplies, as `crypto::hash::Sha256` does in the C++.
//!
//! The C++ `SEQUENCE_CHECKER` is not ported: the processor is used from one
//! thread, and the caller runs it where the C++ posts it.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::strings::hex_encode;
use chromium_base::value::{Dict, Value};
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash;

const MAX_FILES_TO_PROCESS: usize = 50;

const MAX_FILE_SIZE_BYTES: i64 = 100 * 1024;

const MAX_FILES_TO_READ: i64 = 1000;

const MANIFEST_FILE_PATH: &str = "manifest.json";

const HISTOGRAM_LARGEST_FILE_SIZE_OBSERVED: &str =
    "SafeBrowsing.ExtensionTelemetry.FileData.LargestFileSizeObserved";
const HISTOGRAM_NUM_FILES_FOUND: &str = "SafeBrowsing.ExtensionTelemetry.FileData.NumFilesFound";
const HISTOGRAM_NUM_FILES_OVER_PROCESSING_LIMIT: &str =
    "SafeBrowsing.ExtensionTelemetry.FileData.NumFilesOverProcessingLimit";
const HISTOGRAM_NUM_FILES_OVER_SIZE_LIMIT: &str =
    "SafeBrowsing.ExtensionTelemetry.FileData.NumFilesOverSizeLimit";
const HISTOGRAM_NUM_FILES_PROCESSED: &str =
    "SafeBrowsing.ExtensionTelemetry.FileData.NumFilesProcessed";
const HISTOGRAM_PROCESSED_FILE_SIZE: &str =
    "SafeBrowsing.ExtensionTelemetry.FileData.ProcessedFileSize";
const HISTOGRAM_VALID_EXTENSION: &str = "SafeBrowsing.ExtensionTelemetry.FileData.ValidExtension";

/// The priority of a file type, from `kFileTypePriorityMap`. 0 is the priority of
/// the files that are not processed.
fn file_type_priority(file_path: &Path) -> i32 {
    match final_extension(file_path).to_ascii_lowercase().as_str() {
        ".js" => 3,
        ".html" => 2,
        ".css" => 1,
        _ => 0,
    }
}

/// `base::FilePath::FinalExtension()`: the extension of the last component,
/// with its dot. A name that starts with a dot has no extension.
fn final_extension(file_path: &Path) -> String {
    let Some(name) = file_path.file_name() else {
        return String::new();
    };
    let name = name.to_string_lossy();
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot..].to_string(),
        _ => String::new(),
    }
}

/// `PrioritizedFilePath`.
struct PrioritizedFilePath {
    priority: i32,
    path: PathBuf,
}

/// `SortAndExtractPaths`: the higher priority first, then by path. The path
/// is compared byte by byte, as the C++ `FilePath::operator<` compares the
/// native string; `PathBuf` ordering compares components and would order
/// `foo/bar.js` after `foo-bar.js`.
fn sort_and_extract_paths(mut prioritized_files: Vec<PrioritizedFilePath>) -> Vec<PathBuf> {
    prioritized_files.sort_by(|a, b| {
        b.priority.cmp(&a.priority).then_with(|| {
            a.path
                .as_os_str()
                .as_encoded_bytes()
                .cmp(b.path.as_os_str().as_encoded_bytes())
        })
    });
    prioritized_files
        .into_iter()
        .map(|entry| entry.path)
        .collect()
}

/// `HashedFile`.
struct HashedFile {
    key: String,
    hash: String,
    size: usize,
}

/// `HashExtensionFile`: the hash of a file, keyed by its path from the root.
fn hash_extension_file(
    primitives: &dyn Primitives,
    root_dir: &Path,
    full_path: &Path,
    max_file_size: usize,
) -> Option<HashedFile> {
    // Use the relative path as the key, since file names can repeat. Check the
    // key before the file is read, to avoid I/O on invalid paths.
    let relative_path = full_path.strip_prefix(root_dir).ok()?;
    let key = std::str::from_utf8(relative_path.as_os_str().as_encoded_bytes())
        .ok()
        .filter(|key| !key.is_empty())?
        .to_string();

    let file_contents = read_file_to_bytes_with_max_size(full_path, max_file_size)?;
    if file_contents.is_empty() {
        return None;
    }
    Some(HashedFile {
        key,
        hash: hex_encode(&sha256_hash(primitives, &file_contents)),
        size: file_contents.len(),
    })
}

/// `base::ReadFileToStringWithMaxSize`: the whole file, or `None` if it cannot
/// be read or is larger than `max_size`.
fn read_file_to_bytes_with_max_size(path: &Path, max_size: usize) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    let mut contents = Vec::new();
    // One byte more than the limit shows that the file is too large.
    file.take((max_size as u64).saturating_add(1))
        .read_to_end(&mut contents)
        .ok()?;
    (contents.len() <= max_size).then_some(contents)
}

/// `base::FileEnumerator(root, recursive = true, FILES)`. It yields the files of a
/// directory, then those of its subdirectories, each in sorted order.
struct FileEnumerator {
    pending_dirs: Vec<PathBuf>,
    files: VecDeque<PathBuf>,
}

impl FileEnumerator {
    fn new(root_dir: &Path) -> Self {
        Self {
            pending_dirs: vec![root_dir.to_path_buf()],
            files: VecDeque::new(),
        }
    }

    /// `Next()`: the next file, or `None` at the end.
    fn next_file(&mut self) -> Option<PathBuf> {
        loop {
            if let Some(file) = self.files.pop_front() {
                return Some(file);
            }
            let dir = self.pending_dirs.pop()?;
            self.list_dir(&dir);
        }
    }

    /// Lists one directory. Entries that cannot be read are skipped.
    fn list_dir(&mut self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut names: Vec<OsString> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name())
            .collect();
        names.sort();
        let mut sub_dirs = Vec::new();
        for name in names {
            let path = dir.join(&name);
            let Ok(metadata) = fs::metadata(&path) else {
                continue;
            };
            if metadata.is_dir() {
                sub_dirs.push(path);
            } else if metadata.is_file() {
                self.files.push_back(path);
            }
        }
        // The first subdirectory is taken first.
        self.pending_dirs.extend(sub_dirs.into_iter().rev());
    }
}

/// `ExtensionTelemetryFileProcessor`: selects and hashes the files of an
/// installed extension.
pub struct ExtensionTelemetryFileProcessor {
    primitives: Rc<dyn Primitives>,
    histograms: Histograms,
    /// Max number of files processed per extension.
    max_files_to_process: usize,
    /// Max file size limit for extension files in bytes.
    max_file_size: i64,
    /// Max number of files read limit enforced in case an extension has too many
    /// files.
    max_files_to_read: i64,
}

impl ExtensionTelemetryFileProcessor {
    /// Max manifest.json file size to process - 1 MiB.
    pub const MAX_MANIFEST_FILE_SIZE_BYTES: usize = 1024 * 1024;

    /// The constructor. `primitives` gives the SHA-256, and `histograms` records
    /// the histograms of the C++ `UmaHistogram*` calls.
    pub fn new(primitives: Rc<dyn Primitives>, histograms: Histograms) -> Self {
        Self {
            primitives,
            histograms,
            max_files_to_process: MAX_FILES_TO_PROCESS,
            max_file_size: MAX_FILE_SIZE_BYTES,
            max_files_to_read: MAX_FILES_TO_READ,
        }
    }

    /// Selects and processes installed extension files from the given root
    /// directory. Returns files data in a Dict:
    /// <file path 1, file hash 1>
    /// ...
    /// <file path N, file hash N>
    /// <manifest.json, file contents>
    /// Each file path is relative starting from the extension root. Manifest.json
    /// file is unhashed.
    pub fn process_extension(&self, root_dir: &Path) -> Dict {
        if root_dir.as_os_str().is_empty() {
            record_valid_extension(&self.histograms, false);
            return Dict::new();
        }

        // Check if Manifest.json file is valid. If invalid, record in histogram and
        // do not need to process any further.
        let manifest_path = root_dir.join(MANIFEST_FILE_PATH);
        let manifest_contents = match read_file_to_bytes_with_max_size(
            &manifest_path,
            Self::MAX_MANIFEST_FILE_SIZE_BYTES,
        ) {
            Some(contents) if !contents.is_empty() => contents,
            _ => {
                record_valid_extension(&self.histograms, false);
                return Dict::new();
            }
        };
        let Ok(manifest_contents) = String::from_utf8(manifest_contents) else {
            record_valid_extension(&self.histograms, false);
            return Dict::new();
        };

        // Gather all installed extension files, filter and sort by types.
        let installed_files = self.retrieve_file_paths(root_dir);
        // Record +1 for Manifest.json file.
        record_num_files_found(&self.histograms, (installed_files.len() + 1) as i64);

        // Compute hashes of files until `max_files_to_process` limit is reached.
        let mut extension_data = self.compute_hashes(root_dir, &installed_files);
        extension_data.insert(
            MANIFEST_FILE_PATH.to_string(),
            Value::String(manifest_contents),
        );

        record_num_files_processed(&self.histograms, extension_data.len() as i64);
        record_valid_extension(&self.histograms, true);
        extension_data
    }

    /// `RetrieveFilePaths`: the files to process, in the order of the
    /// processing.
    fn retrieve_file_paths(&self, root_dir: &Path) -> Vec<PathBuf> {
        let mut enumerator = FileEnumerator::new(root_dir);
        let mut exceeded_file_size_counter: i64 = 0;
        let mut largest_file_size: i64 = 0;
        let mut prioritized_files = Vec::new();

        // Find all file paths within extension directory and add them to a list.
        let mut read_counter: i64 = 0;
        while read_counter < self.max_files_to_read {
            let Some(full_path) = enumerator.next_file() else {
                break;
            };
            read_counter += 1;

            // Skip non-applicable type files.
            let priority = file_type_priority(&full_path);
            if priority == 0 {
                continue;
            }

            // Skip invalid and empty files.
            let Some(file_size) = fs::metadata(&full_path)
                .ok()
                .and_then(|m| i64::try_from(m.len()).ok())
            else {
                continue;
            };
            if file_size <= 0 {
                continue;
            }

            // Record largest file size observed.
            largest_file_size = largest_file_size.max(file_size);

            // Add file for processing if within size limit, otherwise, skip and record.
            if file_size <= self.max_file_size {
                prioritized_files.push(PrioritizedFilePath {
                    priority,
                    path: full_path,
                });
            } else {
                exceeded_file_size_counter += 1;
            }
        }

        record_largest_file_size_observed(&self.histograms, largest_file_size);
        record_num_files_over_size_limit(&self.histograms, exceeded_file_size_counter);
        sort_and_extract_paths(prioritized_files)
    }

    /// `ComputeHashes`: the hashes of the files, until `max_files_to_process` are
    /// in the result. A file that cannot be hashed does not use a place.
    fn compute_hashes(&self, root_dir: &Path, file_paths: &[PathBuf]) -> Dict {
        let mut extension_data = Dict::new();
        // `base::saturated_cast<size_t>`: a negative limit gives 0.
        let max_file_size =
            usize::try_from(self.max_file_size).unwrap_or(if self.max_file_size < 0 {
                0
            } else {
                usize::MAX
            });
        let mut num_files_over_limit: usize = 0;

        for (i, file_path) in file_paths.iter().enumerate() {
            if extension_data.len() >= self.max_files_to_process {
                num_files_over_limit = file_paths.len() - i;
                break;
            }

            let Some(hashed_file) =
                hash_extension_file(self.primitives.as_ref(), root_dir, file_path, max_file_size)
            else {
                continue;
            };

            extension_data.insert(hashed_file.key, Value::String(hashed_file.hash));
            record_processed_file_size(&self.histograms, hashed_file.size as i64);
        }

        record_num_files_over_processing_limit(&self.histograms, num_files_over_limit as i64);
        extension_data
    }

    /// `SetMaxFilesToProcessForTest`.
    pub fn set_max_files_to_process_for_test(&mut self, max_files_to_process: usize) {
        self.max_files_to_process = max_files_to_process;
    }

    /// `SetMaxFileSizeBytesForTest`.
    pub fn set_max_file_size_bytes_for_test(&mut self, max_file_size: i64) {
        self.max_file_size = max_file_size;
    }

    /// `SetMaxFilesToReadForTest`.
    pub fn set_max_files_to_read_for_test(&mut self, max_files_to_read: i64) {
        self.max_files_to_read = max_files_to_read;
    }
}

/// `base::saturated_cast<int>`, as the `int` histogram value of the C++.
fn saturated_int(value: i64) -> i64 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))
}

/// `RecordLargestFileSizeObserved`.
fn record_largest_file_size_observed(histograms: &Histograms, size: i64) {
    histograms.record(HISTOGRAM_LARGEST_FILE_SIZE_OBSERVED, saturated_int(size));
}

/// `RecordNumFilesFound`.
fn record_num_files_found(histograms: &Histograms, count: i64) {
    histograms.record(HISTOGRAM_NUM_FILES_FOUND, count);
}

/// `RecordNumFilesOverProcessingLimit`.
fn record_num_files_over_processing_limit(histograms: &Histograms, count: i64) {
    histograms.record(HISTOGRAM_NUM_FILES_OVER_PROCESSING_LIMIT, count);
}

/// `RecordNumFilesOverSizeLimit`.
fn record_num_files_over_size_limit(histograms: &Histograms, count: i64) {
    histograms.record(HISTOGRAM_NUM_FILES_OVER_SIZE_LIMIT, count);
}

/// `RecordNumFilesProcessed`.
fn record_num_files_processed(histograms: &Histograms, count: i64) {
    histograms.record(HISTOGRAM_NUM_FILES_PROCESSED, count);
}

/// `RecordProcessedFileSize`.
fn record_processed_file_size(histograms: &Histograms, size: i64) {
    histograms.record(HISTOGRAM_PROCESSED_FILE_SIZE, saturated_int(size));
}

/// `RecordValidExtension`.
fn record_valid_extension(histograms: &Histograms, valid: bool) {
    histograms.record(HISTOGRAM_VALID_EXTENSION, i64::from(valid));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const EXTENSION_ID: &str = "abcdefghijklmnopabcdefghijklmnop";
    const EXTENSION_SUB_DIR: &str = "folder";
    const MANIFEST_FILE: &str = "manifest.json";
    const JAVASCRIPT_FILE_1: &str = "js_file_1.js";
    const JAVASCRIPT_FILE_2: &str = "js_file_2.js";
    const HTML_FILE_1: &str = "html_file_1.html";
    const HTML_FILE_2: &str = "html_file_2.html";
    const CSS_FILE_1: &str = "css_file_1.css";
    const CSS_FILE_2: &str = "css_file_2.css";
    const EXTENSION_SUB_DIR_HTML_FILE_1: &str = "folder/html_file_1.html";
    const EXTENSION_SUB_DIR_HTML_FILE_2: &str = "folder/html_file_2.html";
    const EXTENSION_SUB_DIR_CSS_FILE_1: &str = "folder/css_file_1.css";
    const EXTENSION_SUB_DIR_CSS_FILE_2: &str = "folder/css_file_2.css";

    const HISTOGRAM_VALID_EXTENSION_NAME: &str = HISTOGRAM_VALID_EXTENSION;
    const HISTOGRAM_OVER_PROCESSING_LIMIT: &str = HISTOGRAM_NUM_FILES_OVER_PROCESSING_LIMIT;

    fn hash_content(content: &str) -> Value {
        Value::String(hex_encode(&sha256_hash(
            &ReferencePrimitives,
            content.as_bytes(),
        )))
    }

    /// A `base::DictValue` with the given `<key, value>` entries.
    fn expected_dict(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), value.clone()))
            .collect()
    }

    /// `ScopedTempDir`: a directory that is deleted when it is dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn create() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "extension-telemetry-file-processor-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create the temporary directory");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct Fixture {
        _temp_dir: TempDir,
        extension_root_dir: PathBuf,
        extension_sub_dir: PathBuf,
        histograms: Histograms,
        processor: ExtensionTelemetryFileProcessor,
    }

    impl Fixture {
        fn new() -> Self {
            let temp_dir = TempDir::create();
            let extension_root_dir = temp_dir.0.join(EXTENSION_ID);
            fs::create_dir_all(&extension_root_dir).expect("create the extension directory");
            let histograms = Histograms::default();
            let processor = ExtensionTelemetryFileProcessor::new(
                Rc::new(ReferencePrimitives),
                histograms.clone(),
            );
            let extension_sub_dir = extension_root_dir.join(EXTENSION_SUB_DIR);
            Self {
                _temp_dir: temp_dir,
                extension_root_dir,
                extension_sub_dir,
                histograms,
                processor,
            }
        }

        /// The directory structure of the extension:
        /// |- folder
        ///     |- html_file_1.html
        ///     |- html_file_2.html
        ///     |- css_file_1.css
        ///     |- css_file_2.css
        /// |- manifest.json
        /// |- js_file_1.js
        /// |- js_file_2.js
        fn set_up_extension_files(&self) {
            write_extension_file(&self.extension_root_dir, MANIFEST_FILE, MANIFEST_FILE);
            write_extension_file(
                &self.extension_root_dir,
                JAVASCRIPT_FILE_1,
                JAVASCRIPT_FILE_1,
            );
            write_extension_file(
                &self.extension_root_dir,
                JAVASCRIPT_FILE_2,
                JAVASCRIPT_FILE_2,
            );
            fs::create_dir_all(&self.extension_sub_dir).expect("create the sub directory");
            write_extension_file(&self.extension_sub_dir, HTML_FILE_1, HTML_FILE_1);
            write_extension_file(&self.extension_sub_dir, HTML_FILE_2, HTML_FILE_2);
            write_extension_file(&self.extension_sub_dir, CSS_FILE_1, CSS_FILE_1);
            write_extension_file(&self.extension_sub_dir, CSS_FILE_2, CSS_FILE_2);
        }

        fn process(&self) -> Dict {
            self.processor.process_extension(&self.extension_root_dir)
        }

        /// `ExpectUniqueSample`: the histogram has one sample, with this value.
        fn expect_unique_sample(&self, name: &str, sample: i64) {
            assert_eq!(self.histograms.samples(name), vec![sample], "{name}");
        }
    }

    fn write_extension_file(dir: &Path, file_name: &str, content: &str) {
        fs::write(dir.join(file_name), content).expect("write an extension file");
    }

    fn write_empty_file(dir: &Path, file_name: &str) {
        let file_path = dir.join(file_name);
        fs::write(&file_path, b"").expect("write an empty file");
        let size = fs::metadata(&file_path).expect("stat the empty file").len();
        assert_eq!(size, 0);
    }

    /// The full expected result of a processed set-up: the files of
    /// `set_up_extension_files`, with the manifest.
    fn full_expected_dict() -> Dict {
        expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            (JAVASCRIPT_FILE_1, hash_content(JAVASCRIPT_FILE_1)),
            (JAVASCRIPT_FILE_2, hash_content(JAVASCRIPT_FILE_2)),
            (EXTENSION_SUB_DIR_HTML_FILE_1, hash_content(HTML_FILE_1)),
            (EXTENSION_SUB_DIR_HTML_FILE_2, hash_content(HTML_FILE_2)),
            (EXTENSION_SUB_DIR_CSS_FILE_1, hash_content(CSS_FILE_1)),
            (EXTENSION_SUB_DIR_CSS_FILE_2, hash_content(CSS_FILE_2)),
        ])
    }

    #[test]
    fn processes_extension() {
        let fixture = Fixture::new();
        fixture.set_up_extension_files();
        assert_eq!(fixture.process(), full_expected_dict());
    }

    #[test]
    fn ignores_extension_with_invalid_root_directory() {
        let fixture = Fixture::new();
        // Empty root path.
        let result = fixture.processor.process_extension(Path::new(""));
        assert_eq!(result, Dict::new());
    }

    #[test]
    fn ignores_extension_with_missing_manifest_file() {
        let fixture = Fixture::new();
        assert_eq!(fixture.process(), Dict::new());
    }

    #[test]
    fn ignores_extension_with_empty_manifest_file() {
        let fixture = Fixture::new();
        write_empty_file(&fixture.extension_root_dir, "manifest.json");
        assert_eq!(fixture.process(), Dict::new());
    }

    #[test]
    fn ignores_extension_with_non_utf8_manifest_file() {
        let fixture = Fixture::new();
        fs::write(fixture.extension_root_dir.join(MANIFEST_FILE), b"\xff\xfe")
            .expect("write the manifest");
        write_extension_file(
            &fixture.extension_root_dir,
            JAVASCRIPT_FILE_1,
            JAVASCRIPT_FILE_1,
        );
        assert_eq!(fixture.process(), Dict::new());
        fixture.expect_unique_sample(HISTOGRAM_VALID_EXTENSION_NAME, 0);
    }

    #[test]
    fn ignores_extension_with_oversized_manifest_file() {
        let fixture = Fixture::new();
        let oversized =
            "a".repeat(ExtensionTelemetryFileProcessor::MAX_MANIFEST_FILE_SIZE_BYTES + 1);
        write_extension_file(&fixture.extension_root_dir, MANIFEST_FILE, &oversized);
        write_extension_file(
            &fixture.extension_root_dir,
            JAVASCRIPT_FILE_1,
            JAVASCRIPT_FILE_1,
        );
        assert_eq!(fixture.process(), Dict::new());
        fixture.expect_unique_sample(HISTOGRAM_VALID_EXTENSION_NAME, 0);
    }

    #[test]
    fn processes_same_filenames_but_different_paths() {
        let fixture = Fixture::new();
        fixture.set_up_extension_files();
        // Add extension_root_dir/html_file_1.html file.
        write_extension_file(&fixture.extension_root_dir, HTML_FILE_1, HTML_FILE_1);
        let mut expected = full_expected_dict();
        expected.insert(HTML_FILE_1.to_string(), hash_content(HTML_FILE_1));
        assert_eq!(fixture.process(), expected);
    }

    #[test]
    fn ignores_empty_files() {
        let fixture = Fixture::new();
        fixture.set_up_extension_files();
        write_empty_file(&fixture.extension_root_dir, "empty_file_1.js");
        write_empty_file(&fixture.extension_root_dir, "empty_file_2.js");
        assert_eq!(fixture.process(), full_expected_dict());
    }

    #[test]
    fn ignores_unapplicable_files() {
        let fixture = Fixture::new();
        fixture.set_up_extension_files();
        write_extension_file(&fixture.extension_root_dir, "file.txt", "file.txt");
        write_extension_file(&fixture.extension_root_dir, "file.json", "file.json");
        write_extension_file(&fixture.extension_root_dir, "file", "file");
        assert_eq!(fixture.process(), full_expected_dict());
    }

    #[test]
    fn enforces_max_files_to_read_limit() {
        let mut fixture = Fixture::new();
        fixture.set_up_extension_files();
        // Set max_file_read limit to 3.
        fixture.processor.set_max_files_to_read_for_test(3);
        // Only 3 files are read.
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            (JAVASCRIPT_FILE_1, hash_content(JAVASCRIPT_FILE_1)),
            (JAVASCRIPT_FILE_2, hash_content(JAVASCRIPT_FILE_2)),
        ]);
        assert_eq!(fixture.process(), expected);
    }

    #[test]
    fn enforces_max_num_files_limit() {
        let mut fixture = Fixture::new();
        fixture.set_up_extension_files();
        // Set max_files_to_process to 4.
        fixture.processor.set_max_files_to_process_for_test(4);
        // JS/HTML type prioritized.
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            (JAVASCRIPT_FILE_1, hash_content(JAVASCRIPT_FILE_1)),
            (JAVASCRIPT_FILE_2, hash_content(JAVASCRIPT_FILE_2)),
            (EXTENSION_SUB_DIR_HTML_FILE_1, hash_content(HTML_FILE_1)),
            (EXTENSION_SUB_DIR_HTML_FILE_2, hash_content(HTML_FILE_2)),
        ]);
        assert_eq!(fixture.process(), expected);
    }

    #[test]
    fn enforces_max_file_size_limit() {
        let mut fixture = Fixture::new();
        fixture.set_up_extension_files();
        // Add in file over size limit.
        write_extension_file(
            &fixture.extension_root_dir,
            "over_sized_file.js",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        );
        // Set max_file_size to 50 bytes.
        let max_file_size: i64 = 50;
        fixture.processor.set_max_files_to_process_for_test(50);
        fixture
            .processor
            .set_max_file_size_bytes_for_test(max_file_size);
        let file_size = fs::metadata(fixture.extension_root_dir.join("over_sized_file.js"))
            .expect("stat the file")
            .len();
        assert!(i64::try_from(file_size).expect("small") > max_file_size);
        assert_eq!(fixture.process(), full_expected_dict());
    }

    #[test]
    fn processes_upper_case_file_extensions_correctly() {
        let fixture = Fixture::new();
        write_extension_file(&fixture.extension_root_dir, MANIFEST_FILE, MANIFEST_FILE);
        write_extension_file(&fixture.extension_root_dir, "file_1.Js", JAVASCRIPT_FILE_1);
        write_extension_file(&fixture.extension_root_dir, "file_2.cSS", CSS_FILE_2);
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            ("file_1.Js", hash_content(JAVASCRIPT_FILE_1)),
            ("file_2.cSS", hash_content(CSS_FILE_2)),
        ]);
        assert_eq!(fixture.process(), expected);
    }

    #[test]
    fn prioritizes_java_script_over_html_and_css() {
        let mut fixture = Fixture::new();
        fixture.set_up_extension_files();
        fixture.processor.set_max_files_to_process_for_test(2);
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            (JAVASCRIPT_FILE_1, hash_content(JAVASCRIPT_FILE_1)),
            (JAVASCRIPT_FILE_2, hash_content(JAVASCRIPT_FILE_2)),
        ]);
        assert_eq!(fixture.process(), expected);
        fixture.expect_unique_sample(HISTOGRAM_OVER_PROCESSING_LIMIT, 4);
    }

    #[test]
    fn sorts_files_deterministically_within_same_type() {
        let mut fixture = Fixture::new();
        write_extension_file(&fixture.extension_root_dir, MANIFEST_FILE, MANIFEST_FILE);
        write_extension_file(&fixture.extension_root_dir, "c_file.js", "c_file.js");
        write_extension_file(&fixture.extension_root_dir, "a_file.js", "a_file.js");
        write_extension_file(&fixture.extension_root_dir, "b_file.js", "b_file.js");
        fixture.processor.set_max_files_to_process_for_test(2);
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            ("a_file.js", hash_content("a_file.js")),
            ("b_file.js", hash_content("b_file.js")),
        ]);
        assert_eq!(fixture.process(), expected);
        fixture.expect_unique_sample(HISTOGRAM_OVER_PROCESSING_LIMIT, 1);
    }

    #[test]
    fn records_num_files_over_processing_limit_zero_when_below_limit() {
        let fixture = Fixture::new();
        fixture.set_up_extension_files();
        assert_eq!(fixture.process().len(), 7);
        fixture.expect_unique_sample(HISTOGRAM_OVER_PROCESSING_LIMIT, 0);
        fixture.expect_unique_sample(HISTOGRAM_NUM_FILES_FOUND, 7);
        fixture.expect_unique_sample(HISTOGRAM_NUM_FILES_PROCESSED, 7);
    }

    #[test]
    fn processes_double_extension_java_script_files() {
        let mut fixture = Fixture::new();
        let user_script_file = "script.user.js";
        write_extension_file(&fixture.extension_root_dir, MANIFEST_FILE, MANIFEST_FILE);
        write_extension_file(
            &fixture.extension_root_dir,
            user_script_file,
            user_script_file,
        );
        write_extension_file(&fixture.extension_root_dir, HTML_FILE_1, HTML_FILE_1);
        fixture.processor.set_max_files_to_process_for_test(1);
        // `script.user.js` is recognized as JS via FinalExtension() and prioritized
        // over `html_file_1.html` despite sorting later lexicographically.
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            (user_script_file, hash_content(user_script_file)),
        ]);
        assert_eq!(fixture.process(), expected);
        fixture.expect_unique_sample(HISTOGRAM_OVER_PROCESSING_LIMIT, 1);
    }

    /// Restores the permissions of a file when it goes out of scope.
    #[cfg(unix)]
    struct RestorePermissions(PathBuf);

    #[cfg(unix)]
    impl Drop for RestorePermissions {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o600));
        }
    }

    #[cfg(unix)]
    #[test]
    fn skips_unreadable_files() {
        use std::os::unix::fs::PermissionsExt;
        let mut fixture = Fixture::new();
        let unreadable_file = "a_unreadable.js";
        let java_script_file_3 = "js_file_3.js";
        write_extension_file(&fixture.extension_root_dir, MANIFEST_FILE, MANIFEST_FILE);
        write_extension_file(
            &fixture.extension_root_dir,
            unreadable_file,
            unreadable_file,
        );
        write_extension_file(
            &fixture.extension_root_dir,
            JAVASCRIPT_FILE_1,
            JAVASCRIPT_FILE_1,
        );
        write_extension_file(
            &fixture.extension_root_dir,
            JAVASCRIPT_FILE_2,
            JAVASCRIPT_FILE_2,
        );
        write_extension_file(
            &fixture.extension_root_dir,
            java_script_file_3,
            java_script_file_3,
        );
        let unreadable_path = fixture.extension_root_dir.join(unreadable_file);
        fs::set_permissions(&unreadable_path, fs::Permissions::from_mode(0o000))
            .expect("remove the permissions");
        let _restore = RestorePermissions(unreadable_path.clone());
        if fs::read(&unreadable_path).is_ok() {
            // The process can read a file with mode 000 (for example as root). The
            // test cannot make the file unreadable, so it does nothing more.
            eprintln!("skipped: the process can read mode 000 files");
            return;
        }
        fixture.processor.set_max_files_to_process_for_test(2);
        // `a_unreadable.js` sorts first and is skipped without consuming a slot;
        // `js_file_1.js` and `js_file_2.js` fill the limit, leaving `js_file_3.js`
        // counted as 1 file over the processing limit.
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            (JAVASCRIPT_FILE_1, hash_content(JAVASCRIPT_FILE_1)),
            (JAVASCRIPT_FILE_2, hash_content(JAVASCRIPT_FILE_2)),
        ]);
        assert_eq!(fixture.process(), expected);
        fixture.expect_unique_sample(HISTOGRAM_OVER_PROCESSING_LIMIT, 1);
    }

    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    #[test]
    fn skips_non_utf8_file_paths() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let mut fixture = Fixture::new();
        write_extension_file(&fixture.extension_root_dir, MANIFEST_FILE, MANIFEST_FILE);
        let non_utf8_path = fixture
            .extension_root_dir
            .join(OsStr::from_bytes(b"a_\xff.js"));
        if fs::write(&non_utf8_path, b"non_utf8_content").is_err() {
            // The file system rejects a name that is not UTF-8.
            eprintln!("skipped: the file system rejected a non-UTF-8 name");
            return;
        }
        write_extension_file(
            &fixture.extension_root_dir,
            JAVASCRIPT_FILE_1,
            JAVASCRIPT_FILE_1,
        );
        write_extension_file(
            &fixture.extension_root_dir,
            JAVASCRIPT_FILE_2,
            JAVASCRIPT_FILE_2,
        );
        fixture.processor.set_max_files_to_process_for_test(2);
        // `a_\xff.js` sorts first, but is skipped without crashing or consuming a
        // processing slot.
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            (JAVASCRIPT_FILE_1, hash_content(JAVASCRIPT_FILE_1)),
            (JAVASCRIPT_FILE_2, hash_content(JAVASCRIPT_FILE_2)),
        ]);
        assert_eq!(fixture.process(), expected);
        fixture.expect_unique_sample(HISTOGRAM_OVER_PROCESSING_LIMIT, 0);
    }

    /// The paths of one priority are sorted byte by byte, as `FilePath`
    /// compares them: `foo-bar.js` sorts before `foo/bar.js`, since `-` is
    /// smaller than `/`. Comparing components would put `foo/bar.js` first.
    #[test]
    fn sorts_paths_by_bytes_not_by_components() {
        let mut fixture = Fixture::new();
        write_extension_file(&fixture.extension_root_dir, MANIFEST_FILE, MANIFEST_FILE);
        let sub_dir = fixture.extension_root_dir.join("foo");
        fs::create_dir_all(&sub_dir).expect("create the sub directory");
        write_extension_file(&sub_dir, "bar.js", "bar.js");
        write_extension_file(&fixture.extension_root_dir, "foo-bar.js", "foo-bar.js");
        fixture.processor.set_max_files_to_process_for_test(1);
        let expected = expected_dict(&[
            (MANIFEST_FILE, Value::String(MANIFEST_FILE.to_string())),
            ("foo-bar.js", hash_content("foo-bar.js")),
        ]);
        assert_eq!(fixture.process(), expected);
        fixture.expect_unique_sample(HISTOGRAM_OVER_PROCESSING_LIMIT, 1);
    }
}
