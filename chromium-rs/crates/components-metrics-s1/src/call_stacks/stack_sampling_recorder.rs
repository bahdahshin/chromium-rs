// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/call_stacks/stack_sampling_recorder.{h,cc}`.
//!
//! The C++ writes a `StackSampledMetricsStatus` protobuf from the
//! `cros_system_api` tree, which is not in this tree. The caller supplies the
//! encoding through [`StatusEncoder`]. The counts come from
//! [`SuccessfulCountsSource`], which [`ProfileStore`] implements.
//!
//! The C++ runs on `ThreadPool` and locks with `flock`. Here a background
//! thread writes once a second, and [`std::fs::File::lock`] is the exclusive
//! lock.

use crate::call_stacks::call_stack_profile_metrics_provider::{ProcessThreadCount, ProfileStore};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// `kRecordStackSamplingDataSwitch`.
pub const RECORD_STACK_SAMPLING_DATA_SWITCH: &str = "record-stack-sampling-data";

/// `kDefaultFilePath`.
pub const DEFAULT_FILE_PATH: &str = "/tmp/stack-sampling-data";

/// `kTimeBetweenWrites`.
pub const TIME_BETWEEN_WRITES: Duration = Duration::from_secs(1);

/// `O_NOFOLLOW` on Linux. Arm, AArch64 and PowerPC have their own value.
#[cfg(unix)]
const O_NOFOLLOW: i32 = if cfg!(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)) {
    0o100000
} else {
    0o400000
};

/// Gives the counts of the profiles that were successfully collected.
/// `GetSuccessfullyCollectedCounts()` of the C++ class.
pub trait SuccessfulCountsSource: Send + Sync {
    fn successfully_collected_counts(&self) -> ProcessThreadCount;
}

impl SuccessfulCountsSource for ProfileStore {
    fn successfully_collected_counts(&self) -> ProcessThreadCount {
        ProfileStore::successfully_collected_counts(self)
    }
}

/// Encodes the counts as the `StackSampledMetricsStatus` message. That message
/// is in the `cros_system_api` tree, which is not in this tree.
pub trait StatusEncoder: Send + Sync {
    fn encode(&self, counts: &ProcessThreadCount) -> Vec<u8>;
}

/// The effective user ID of this process, read from `/proc/self/status`.
/// `None` if that cannot be read. The C++ `geteuid()` is not in `std`.
pub fn default_effective_uid() -> Option<u32> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("Uid:"))?;
    // The fields are the real, effective, saved and filesystem IDs.
    line.split_whitespace().nth(2)?.parse().ok()
}

/// Writes the counts of the successfully collected profiles to a file.
pub struct StackSamplingRecorder {
    file_path: PathBuf,
    counts: Arc<dyn SuccessfulCountsSource>,
    encoder: Arc<dyn StatusEncoder>,
    /// The user that the output file must belong to. `None` means that the
    /// file is never written.
    effective_uid: Option<u32>,
}

impl StackSamplingRecorder {
    /// Creates a recorder that writes to `file_path`. `effective_uid` is the
    /// user that must own the file; see [`default_effective_uid`].
    pub fn new(
        file_path: impl Into<PathBuf>,
        counts: Arc<dyn SuccessfulCountsSource>,
        encoder: Arc<dyn StatusEncoder>,
        effective_uid: Option<u32>,
    ) -> Self {
        Self {
            file_path: file_path.into(),
            counts,
            encoder,
            effective_uid,
        }
    }

    /// The path that the stack sampling data is written to.
    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    /// `StackSamplingRecorder::Start`: writes the file once a second, from a
    /// background thread, for the rest of the process.
    pub fn start(self: &Arc<Self>) {
        let recorder = self.clone();
        // If the thread cannot start, no data is written. The C++ has the same
        // outcome when its delayed task cannot run.
        let _ = std::thread::Builder::new()
            .name("stack-sampling-recorder".to_owned())
            .spawn(move || loop {
                std::thread::sleep(TIME_BETWEEN_WRITES);
                recorder.write_file_helper();
            });
    }

    /// `StackSamplingRecorder::WriteFileHelper`: replaces the content of the
    /// output file with the encoded counts. Does nothing if the file cannot be
    /// opened, is not a regular file owned by the user, is writable by the
    /// group or others, or cannot be locked.
    pub fn write_file_helper(&self) {
        // The message is built before the file is locked, to keep the lock short.
        let counts = self.counts.successfully_collected_counts();
        let encoded = self.encoder.encode(&counts);

        let Ok(mut file) = open_output_file(&self.file_path) else {
            return;
        };
        if !self.is_safe_output_file(&file) {
            return;
        }
        // Blocks until the lock is free. The lock is released when the file is
        // closed.
        if file.lock().is_err() {
            return;
        }
        // The file is not truncated on open, since that must wait for the lock.
        if file.set_len(0).is_err() {
            return;
        }
        let _ = file.write_all(&encoded);
    }

    /// `IsSafeOutputFile`: a regular file owned by the effective user, which is
    /// not writable by the group or by others.
    fn is_safe_output_file(&self, file: &File) -> bool {
        let Some(effective_uid) = self.effective_uid else {
            return false;
        };
        let Ok(metadata) = file.metadata() else {
            return false;
        };
        if !metadata.is_file() {
            return false;
        }
        is_owned_and_not_group_or_world_writable(&metadata, effective_uid)
    }
}

/// Opens or creates the output file without truncating it, and without
/// following a symbolic link in the world-writable `/tmp`.
#[cfg(unix)]
fn open_output_file(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(O_NOFOLLOW)
        .open(path)
}

#[cfg(not(unix))]
fn open_output_file(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

#[cfg(unix)]
fn is_owned_and_not_group_or_world_writable(metadata: &fs::Metadata, uid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.uid() == uid && metadata.mode() & 0o022 == 0
}

#[cfg(not(unix))]
fn is_owned_and_not_group_or_world_writable(_metadata: &fs::Metadata, _uid: u32) -> bool {
    true
}

#[cfg(test)]
mod tests;
