// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/health/health_module_files.{h,cc}`.
//!
//! The files hold one hex-encoded `HealthDataHistory` per line. Their names are
//! the base name followed by a number, and the oldest file has the lowest
//! number. The storage used is kept below the maximum by removing the oldest
//! lines.
//!
//! Differences: `Create` takes the `Histograms` to record the data losses into,
//! in place of the global histogram call. The base name is matched as text, not
//! as a regular expression: the C++ pattern is `.*<base>([0-9]+).*`, which is
//! the same for a base name without regular expression characters. DVLOG is not
//! ported.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use chromium_base::metrics::Histograms;
use chromium_proto::components::reporting::proto::synced::health::{
    ERPHealthData, HealthDataHistory,
};
use chromium_proto::wire::Message;
use components_reporting_s1::status::{error, Status};
use components_reporting_s2::reporting_file::{
    append_line, maybe_read_file, remove_and_truncate_line, FileEnumerator,
};
use components_services_s2::reporting_errors::DataLossErrorReason;
use components_skills_s1::statusor::{ErrorStatus, StatusOr};

/// `max_file_storage_`: the size at which a new file is started.
const MAX_FILE_STORAGE: u32 = 10 * 1024;

/// `reporting::HealthModuleFiles`.
pub struct HealthModuleFiles {
    directory: PathBuf,
    file_base_name: String,
    max_storage_space: u32,
    storage_used: u32,
    /// The number of the newest file.
    max_file_header: u32,
    /// The files by number, the oldest first.
    files: BTreeMap<u32, PathBuf>,
    histograms: Histograms,
}

impl HealthModuleFiles {
    /// `Create`. Returns nothing when `max_storage_space` is zero. Files with
    /// an empty content are deleted, and the rest count as storage used.
    pub fn create(
        directory: &Path,
        file_base_name: &str,
        max_storage_space: u32,
        histograms: &Histograms,
    ) -> Option<Self> {
        if max_storage_space == 0 {
            return None;
        }
        let mut max_file_header = 0u32;
        let mut storage_used = 0u32;
        let mut files: BTreeMap<u32, PathBuf> = BTreeMap::new();
        for path in FileEnumerator::new(directory, false, FileEnumerator::FILES, Some("*")) {
            let Some(header) = match_file_header(file_base_name, &path) else {
                continue;
            };
            max_file_header = max_file_header.max(header);
            // `emplace` keeps an entry that is already there.
            files.entry(header).or_insert_with(|| path.clone());
            match file_size(histograms, &path) {
                Err(_) => continue,
                Ok(0) => {
                    let _ = fs::remove_file(&path);
                    files.remove(&header);
                }
                Ok(size) => storage_used = storage_used.wrapping_add(size),
            }
        }
        let mut health_files = Self {
            directory: directory.to_path_buf(),
            file_base_name: file_base_name.to_owned(),
            max_storage_space,
            storage_used,
            max_file_header,
            files,
            histograms: histograms.clone(),
        };
        // The status is only logged in C++.
        let _ = health_files.free_storage(0);
        Some(health_files)
    }

    /// `PopulateHistory`: adds the records of all files to `data`, oldest first.
    /// A file that cannot be read ends the walk.
    pub fn populate_history(&self, data: &mut ERPHealthData) {
        for path in self.files.values() {
            let Ok(contents) = maybe_read_file(path, 0, &self.histograms) else {
                return;
            };
            for record in contents
                .split(|byte| *byte == b'\n')
                .filter(|record| !record.is_empty())
            {
                let (bytes, _decoded) = hex_string_to_string(record);
                // `add_history()->ParseFromString(bytes)`: the entry is added even
                // when the bytes do not parse.
                let mut history = HealthDataHistory::default();
                let _ = history.merge_partial(&bytes);
                data.history.push(history);
            }
        }
    }

    /// `Write`: appends one line with `data` to the newest file, which is
    /// replaced by a new file when it would grow past the file size.
    pub fn write(&mut self, data: &[u8]) -> Status {
        // The size is a `uint32_t` in C++, so a longer value is truncated.
        let free_status = self.reserve_storage(data.len() as u32);
        if !free_status.ok() {
            return free_status;
        }
        let last = match self.files.values().next_back().cloned() {
            None => self.create_new_file(),
            Some(last) => match file_size(&self.histograms, &last) {
                Err(error) => return error.into_status(),
                Ok(size) => {
                    if u64::from(size) + data.len() as u64 > u64::from(MAX_FILE_STORAGE) {
                        self.create_new_file()
                    } else {
                        last
                    }
                }
            },
        };
        self.storage_used = self
            .storage_used
            .wrapping_add((data.len() as u64 + 1) as u32);
        append_line(&last, data, &self.histograms)
    }

    /// `FreeStorage`: removes the oldest data until `storage` more bytes fit.
    fn free_storage(&mut self, storage: u32) -> Status {
        if self.storage_used.wrapping_add(storage) <= self.max_storage_space {
            return Status::status_ok().clone();
        }
        let storage_to_remove = self
            .storage_used
            .wrapping_add(storage)
            .wrapping_sub(self.max_storage_space);
        let mut storage_removed: u32 = 0;
        while !self.files.is_empty() && storage_to_remove > storage_removed {
            let Some(first_path) = self.files.values().next().cloned() else {
                break;
            };
            let file_size = match file_size(&self.histograms, &first_path) {
                Ok(size) => size,
                Err(error) => return error.into_status(),
            };
            let remaining = storage_to_remove - storage_removed;
            if file_size == 0 || file_size <= remaining {
                self.delete_oldest_file();
                storage_removed = storage_removed.wrapping_add(file_size);
            } else {
                let removed =
                    match remove_and_truncate_line(&first_path, remaining - 1, &self.histograms) {
                        Ok(removed) => removed,
                        Err(error) => return error.into_status(),
                    };
                storage_removed = storage_removed.wrapping_add(removed);
            }
        }
        assert!(self.storage_used >= storage_removed, "CHECK_GE failed");
        self.storage_used -= storage_removed;
        Status::status_ok().clone()
    }

    /// `ReserveStorage`: makes room for `storage` bytes and a newline.
    fn reserve_storage(&mut self, storage: u32) -> Status {
        let actual_storage = storage.wrapping_add(1);
        if actual_storage > self.max_storage_space {
            return Status::new(
                error::RESOURCE_EXHAUSTED,
                "Requested storage space is larger than max allowed storage",
            );
        }
        if self.max_storage_space >= actual_storage.wrapping_add(self.storage_used) {
            return Status::status_ok().clone();
        }
        self.free_storage(actual_storage)
    }

    /// `CreateNewFile`: the next number, which is the newest file. The file is
    /// created when it is first written.
    fn create_new_file(&mut self) -> PathBuf {
        self.max_file_header = self.max_file_header.wrapping_add(1);
        let file_path = self
            .directory
            .join(format!("{}{}", self.file_base_name, self.max_file_header));
        self.files
            .entry(self.max_file_header)
            .or_insert_with(|| file_path.clone());
        file_path
    }

    /// `DeleteOldestFile`.
    fn delete_oldest_file(&mut self) {
        if let Some((_, path)) = self.files.pop_first() {
            let _ = fs::remove_file(&path);
        }
    }
}

/// `FileSize`: the size of an existing file. A file that cannot be opened or
/// whose information cannot be read is a data loss.
fn file_size(histograms: &Histograms, file_path: &Path) -> StatusOr<u32> {
    let info = File::open(file_path).and_then(|file| file.metadata());
    match info {
        // The C++ size is an int64 that is stored into a uint32.
        Ok(info) => Ok(info.len() as u32),
        Err(_) => {
            histograms.record(
                components_services_s2::reporting_errors::UMA_DATA_LOSS_ERROR_REASON,
                i64::from(DataLossErrorReason::FailedToReadHealthData as i32),
            );
            Err(ErrorStatus::new(Status::new(
                error::DATA_LOSS,
                format!(
                    "Failed to read health data file info {}",
                    file_path.display()
                ),
            )))
        }
    }
}

/// The number in `file_base_name` followed by digits, as in the pattern
/// `.*<base>([0-9]+).*` of RE2. The last such occurrence is taken, as the
/// leading `.*` is greedy. A number that does not fit in a `uint32` is no match.
/// Paths that are not ASCII do not match, as `MaybeAsASCII` gives an empty text.
fn match_file_header(file_base_name: &str, path: &Path) -> Option<u32> {
    let text = path.to_str()?;
    if !text.is_ascii() {
        return None;
    }
    let bytes = text.as_bytes();
    let base = file_base_name.as_bytes();
    for start in (0..=bytes.len()).rev() {
        if !bytes[start..].starts_with(base) {
            continue;
        }
        let digits_start = start + base.len();
        let digits = bytes[digits_start..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digits == 0 {
            continue;
        }
        return text[digits_start..digits_start + digits]
            .parse::<u32>()
            .ok();
    }
    None
}

/// `base::HexStringToString`. The input must have an even, non-zero length.
/// The bytes decoded before an invalid pair are kept, as in C++. Returns them
/// with whether the whole input decoded.
fn hex_string_to_string(input: &[u8]) -> (Vec<u8>, bool) {
    let mut output = Vec::new();
    if input.is_empty() || !input.len().is_multiple_of(2) {
        return (output, false);
    }
    for pair in input.chunks_exact(2) {
        let (Some(high), Some(low)) = (hex_digit(pair[0]), hex_digit(pair[1])) else {
            return (output, false);
        };
        output.push((high << 4) | low);
    }
    (output, true)
}

/// `CharToDigit<16>`: either case.
fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
