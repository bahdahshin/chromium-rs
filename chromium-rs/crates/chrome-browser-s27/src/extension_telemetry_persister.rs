// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/extension_telemetry/extension_telemetry_persister.{h,cc}`.
//!
//! The persister writes telemetry reports into files in a `CRXTelemetry`
//! folder below the profile path. It keeps at most `max_num_files` files and
//! then overwrites the oldest ones. The histograms are recorded through the
//! [`Histograms`] given to [`ExtensionTelemetryPersister::new`].

use chromium_base::metrics::Histograms;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A file older than this is deleted instead of read.
const MAX_FILE_AGE: Duration = Duration::from_secs(3 * 24 * 60 * 60);
/// The initial index for the write index.
const INITIAL_WRITE_INDEX: i32 = 0;
/// The initial index for the read index.
const INITIAL_READ_INDEX: i32 = -1;
const PERSISTED_FILE_NAME_PREFIX: &str = "CRXTelemetry_";
const PERSISTED_DIR_NAME: &str = "CRXTelemetry";
/// Sizes the UMA metric. There are no plans for the persister to have a cache
/// this large.
const MAX_CACHE_SIZE: i32 = 48;

/// Indicates when [`ExtensionTelemetryPersister::write_report`] is called. Used
/// to generate histogram suffixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteReportTrigger {
    AtWriteInterval = 0,
    AtShutdown = 1,
}

/// Stores data collected by the Extension Telemetry Service to disk.
pub struct ExtensionTelemetryPersister {
    /// The directory where the telemetry files are persisted. Before
    /// `persister_init` this is the profile path.
    dir_path: PathBuf,
    /// The maximum number of files that are stored on disk.
    max_num_files: i32,
    /// The index of which file is next for writing.
    write_index: i32,
    /// The index of which file is next for reading.
    read_index: i32,
    /// Set by `persister_init`. Writes and reads do nothing before it.
    initialization_complete: bool,
    histograms: Histograms,
}

fn record_write_result(histograms: &Histograms, success: bool, trigger: WriteReportTrigger) {
    let metric = "SafeBrowsing.ExtensionPersister.WriteResult";
    let suffix = match trigger {
        WriteReportTrigger::AtWriteInterval => ".AtWriteInterval",
        WriteReportTrigger::AtShutdown => ".AtShutdown",
    };
    histograms.record(metric, i64::from(success));
    histograms.record(&format!("{metric}{suffix}"), i64::from(success));
}

fn record_read_result(histograms: &Histograms, success: bool) {
    histograms.record(
        "SafeBrowsing.ExtensionPersister.ReadResult",
        i64::from(success),
    );
}

fn record_persisted_file_size(histograms: &Histograms, size: u64) {
    histograms.record(
        "SafeBrowsing.ExtensionPersister.PersistedFileSize",
        i64::try_from(size).unwrap_or(i64::MAX),
    );
}

fn record_number_of_files_in_cache_on_startup(histograms: &Histograms, cache_size: i32) {
    histograms.record(
        "SafeBrowsing.ExtensionPersister.CacheSize",
        i64::from(cache_size),
    );
}

fn record_aged_file_found(histograms: &Histograms, found: bool) {
    histograms.record(
        "SafeBrowsing.ExtensionPersister.AgedFileFound",
        i64::from(found),
    );
}

/// The size and creation time of a file, as `base::File::Info` has them. On
/// Linux the creation time is the change time of the inode.
struct FileInfo {
    creation_time: SystemTime,
    size: u64,
}

fn get_file_info(path: &Path) -> Option<FileInfo> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::metadata(path).ok()?;
    let seconds = u64::try_from(metadata.ctime()).ok()?;
    let nanos = u32::try_from(metadata.ctime_nsec()).ok()?;
    Some(FileInfo {
        creation_time: UNIX_EPOCH + Duration::new(seconds, nanos),
        size: metadata.len(),
    })
}

impl ExtensionTelemetryPersister {
    /// `profile_path` is used to construct where the persister saves its
    /// files. The persister creates a directory under
    /// `profile_path/CRXTelemetry` and saves files there.
    ///
    /// # Panics
    ///
    /// Panics if `max_num_files` is more than [`Self::max_files_supported`].
    pub fn new(max_num_files: i32, profile_path: PathBuf, histograms: Histograms) -> Self {
        assert!(
            max_num_files <= MAX_CACHE_SIZE,
            "max_num_files is larger than the cache"
        );
        Self {
            dir_path: profile_path,
            max_num_files,
            write_index: INITIAL_WRITE_INDEX,
            read_index: INITIAL_READ_INDEX,
            initialization_complete: false,
            histograms,
        }
    }

    /// Determines if there are any existing telemetry reports on disk and
    /// initializes `read_index` and `write_index` for read and write operations.
    pub fn persister_init(&mut self) {
        self.write_index = INITIAL_WRITE_INDEX;
        self.read_index = INITIAL_READ_INDEX;
        self.dir_path = self.dir_path.join(PERSISTED_DIR_NAME);
        if !self.dir_path.is_dir() {
            let _ = fs::create_dir_all(&self.dir_path);
        }
        while self.file_path(self.read_index + 1).exists()
            && self.read_index < self.max_num_files - 1
        {
            self.read_index += 1;
        }
        self.write_index = (self.read_index + 1)
            .checked_rem(self.max_num_files)
            .unwrap_or(0);
        self.initialization_complete = true;
        record_number_of_files_in_cache_on_startup(&self.histograms, self.read_index);
    }

    /// Writes a telemetry report to a file on disk. The filename is determined
    /// by `write_index`. `trigger` indicates when the caller calls this
    /// function, used for logging histograms.
    pub fn write_report(&mut self, write_string: &[u8], trigger: WriteReportTrigger) {
        if !self.initialization_complete {
            return;
        }
        if !self.dir_path.is_dir() {
            let _ = fs::create_dir_all(&self.dir_path);
            self.write_index = INITIAL_WRITE_INDEX;
            self.read_index = INITIAL_READ_INDEX;
        }
        let path = self.file_path(self.write_index);
        let success = fs::write(&path, write_string).is_ok();
        if success {
            self.write_index += 1;
            if self.write_index - 1 > self.read_index {
                self.read_index = self.write_index - 1;
            }
            if self.write_index >= self.max_num_files {
                self.write_index = 0;
            }
        }
        record_write_result(&self.histograms, success, trigger);
    }

    /// Reads a telemetry report from a file on disk. The file is deleted
    /// regardless of whether the read was successful. Returns the bytes of the
    /// file read, or an empty vector if the read failed.
    pub fn read_report(&mut self) -> Vec<u8> {
        if !self.initialization_complete || self.read_index <= INITIAL_READ_INDEX {
            return Vec::new();
        }
        let mut read_success = false;
        let mut persisted_report = Vec::new();
        // Kept across iterations, as in C++: a failed lookup leaves the last
        // values in place.
        let mut info = FileInfo {
            creation_time: UNIX_EPOCH,
            size: 0,
        };
        let mut path = self.file_path(self.read_index);
        // Check the file to see if it is older than MAX_FILE_AGE. If so, delete
        // it and look for another file.
        while path.exists() && self.dir_path.is_dir() {
            // After a read, `write_index` is `read_index` + 1, so that the space
            // made by the read is the next place to write to.
            self.read_index -= 1;
            self.write_index = self.read_index + 1;
            if let Some(found) = get_file_info(&path) {
                info = found;
            }
            if info.creation_time + MAX_FILE_AGE > SystemTime::now() {
                record_aged_file_found(&self.histograms, false);
                if let Ok(data) = fs::read(&path) {
                    persisted_report = data;
                    read_success = true;
                }
                record_persisted_file_size(&self.histograms, info.size);
                // Delete the file regardless of age or read success.
                self.delete_file(&path);
                break;
            }
            self.delete_file(&path);
            record_aged_file_found(&self.histograms, true);
            path = self.file_path(self.read_index);
        }
        record_read_result(&self.histograms, read_success);
        persisted_report
    }

    /// Deletes the `CRXTelemetry` directory.
    pub fn clear_persisted_files(&mut self) {
        self.write_index = INITIAL_WRITE_INDEX;
        self.read_index = INITIAL_READ_INDEX;
        let _ = fs::remove_dir_all(&self.dir_path);
    }

    /// Returns the max size the persister cache can be.
    pub fn max_files_supported() -> i32 {
        MAX_CACHE_SIZE
    }

    /// Deletes the file at `path`. Returns true if the file is deleted.
    fn delete_file(&self, path: &Path) -> bool {
        path.exists() && fs::remove_file(path).is_ok()
    }

    fn file_path(&self, index: i32) -> PathBuf {
        self.dir_path
            .join(format!("{PERSISTED_FILE_NAME_PREFIX}{index}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::TempProfile;

    fn persister(profile: &TempProfile, max: i32) -> (ExtensionTelemetryPersister, Histograms) {
        let histograms = Histograms::default();
        let mut persister =
            ExtensionTelemetryPersister::new(max, profile.path().to_path_buf(), histograms.clone());
        persister.persister_init();
        (persister, histograms)
    }

    const MAX_NUM_FILES_PERSISTED: i32 = 10;
    const WRITE: WriteReportTrigger = WriteReportTrigger::AtWriteInterval;

    #[test]
    fn write_read_check() {
        let profile = TempProfile::new("write_read_check");
        let (mut p, _) = persister(&profile, MAX_NUM_FILES_PERSISTED);
        let written_string = b"Test String 1";
        p.write_report(written_string, WRITE);
        assert_eq!(written_string.to_vec(), p.read_report());
    }

    #[test]
    fn write_past_full_cache_check() {
        let profile = TempProfile::new("write_past_full_cache_check");
        let (mut p, _) = persister(&profile, MAX_NUM_FILES_PERSISTED);
        let written_string = b"Test String 1";
        for _ in 0..12 {
            p.write_report(written_string, WRITE);
        }
        p.clear_persisted_files();
        // After a clear no file should be there to read from.
        assert_ne!(written_string.to_vec(), p.read_report());
    }

    #[test]
    fn read_full_cache() {
        let profile = TempProfile::new("read_full_cache");
        let (mut p, _) = persister(&profile, MAX_NUM_FILES_PERSISTED);
        // Fully load the persisted cache.
        for _ in 0..10 {
            p.write_report(b"Test String 1", WRITE);
        }
        // Overwrite the first 5 files.
        for _ in 0..5 {
            p.write_report(b"Test String 2", WRITE);
        }
        // Read should start at the highest numbered file.
        for _ in 0..5 {
            assert_eq!(b"Test String 1".to_vec(), p.read_report());
        }
        // Files 0-4 should be different.
        for _ in 0..5 {
            assert_eq!(b"Test String 2".to_vec(), p.read_report());
        }
        // The last read should not happen, as all files have been read.
        assert_eq!(Vec::<u8>::new(), p.read_report());
    }

    #[test]
    fn multi_profile() {
        let profile = TempProfile::new("multi_profile_1");
        let profile_2 = TempProfile::new("multi_profile_2");
        let (mut p, _) = persister(&profile, MAX_NUM_FILES_PERSISTED);
        let (mut p2, _) = persister(&profile_2, MAX_NUM_FILES_PERSISTED);
        // Perform a simple read write test on two separate profiles.
        let written_string: &[u8] = b"Test String 1";
        let written_string_2: &[u8] = b"Test String 2";
        p.write_report(written_string, WRITE);
        p.write_report(written_string, WRITE);
        p2.write_report(written_string_2, WRITE);
        p2.write_report(written_string_2, WRITE);
        // Read through the two persisted files of profile one.
        for _ in 0..2 {
            assert_eq!(written_string.to_vec(), p.read_report());
        }
        // The last file read should fail, since two files were written.
        assert_eq!(Vec::<u8>::new(), p.read_report());
        // Repeat the process for profile 2.
        for _ in 0..2 {
            assert_eq!(written_string_2.to_vec(), p2.read_report());
        }
        assert_eq!(Vec::<u8>::new(), p2.read_report());
    }

    #[test]
    fn verify_write_result_histograms() {
        let profile = TempProfile::new("verify_write_result_histograms");
        let (mut p, histograms) = persister(&profile, MAX_NUM_FILES_PERSISTED);
        let written_string = b"Test String 1";
        p.write_report(written_string, WRITE);
        p.write_report(written_string, WriteReportTrigger::AtShutdown);
        assert_eq!(
            2,
            histograms.total("SafeBrowsing.ExtensionPersister.WriteResult")
        );
        assert_eq!(
            2,
            histograms.count("SafeBrowsing.ExtensionPersister.WriteResult", 1)
        );
        assert_eq!(
            1,
            histograms.total("SafeBrowsing.ExtensionPersister.WriteResult.AtWriteInterval")
        );
        assert_eq!(
            1,
            histograms.count(
                "SafeBrowsing.ExtensionPersister.WriteResult.AtWriteInterval",
                1
            )
        );
        assert_eq!(
            1,
            histograms.total("SafeBrowsing.ExtensionPersister.WriteResult.AtShutdown")
        );
        assert_eq!(
            1,
            histograms.count("SafeBrowsing.ExtensionPersister.WriteResult.AtShutdown", 1)
        );
    }

    #[test]
    fn max_files_supported_is_the_cache_size() {
        assert_eq!(48, ExtensionTelemetryPersister::max_files_supported());
    }

    #[test]
    #[should_panic]
    fn too_many_files_panics() {
        let profile = TempProfile::new("too_many_files_panics");
        let _ = ExtensionTelemetryPersister::new(
            MAX_CACHE_SIZE + 1,
            profile.path().to_path_buf(),
            Histograms::default(),
        );
    }
}
