// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/common/file_system/file_system_mount_option.h`.

/// `storage::FlushPolicy`: whether a write is flushed to disk when it completes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlushPolicy {
    /// Flushing (with `FlushMode::kEndOfFile`) is required in order to commit
    /// written data.
    ///
    /// Syncing is only invoked via `FileStreamWriter::Flush()` and via
    /// `base::File::Flush()` for native files. Hence, syncing is not performed for
    /// copying within non-native file systems, nor for non-native copies performed
    /// with snapshots.
    FlushOnCompletion,

    /// No flushing is required after a writing operation is completed.
    NoFlushOnCompletion,
}

/// `storage::FileSystemMountOption`: the options of a mounted file system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileSystemMountOption {
    flush_policy: FlushPolicy,
}

impl Default for FileSystemMountOption {
    /// The default options: no flushing after a write.
    fn default() -> Self {
        Self {
            flush_policy: FlushPolicy::NoFlushOnCompletion,
        }
    }
}

impl FileSystemMountOption {
    /// `FileSystemMountOption(FlushPolicy)`: options with the given flush policy.
    pub fn new(flush_policy: FlushPolicy) -> Self {
        Self { flush_policy }
    }

    /// `flush_policy()`: the flush policy.
    pub fn flush_policy(&self) -> FlushPolicy {
        self.flush_policy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_does_not_flush() {
        let option = FileSystemMountOption::default();
        assert_eq!(option.flush_policy(), FlushPolicy::NoFlushOnCompletion);
    }

    #[test]
    fn explicit_policy_is_kept() {
        let option = FileSystemMountOption::new(FlushPolicy::FlushOnCompletion);
        assert_eq!(option.flush_policy(), FlushPolicy::FlushOnCompletion);
    }
}
