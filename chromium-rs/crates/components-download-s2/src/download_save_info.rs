// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/common/download_save_info.h` and
//! `download_save_info.cc`.

use std::path::PathBuf;

use crypto_s1::hash::Hasher;

/// `download::kInvalidRange`.
pub const INVALID_RANGE: i64 = -1;

/// `download::DownloadSaveInfo`. Its `Default` is the C++ default constructor.
pub struct DownloadSaveInfo {
    /// If non-empty, the full target path of the download, determined before the
    /// download started. This is a trusted path.
    pub file_path: PathBuf,
    /// If non-empty, an untrusted filename suggestion. It holds no path, only a
    /// filename, and it is used only when `file_path` is empty. UTF-16, as the
    /// C++ `std::u16string`.
    pub suggested_name: Vec<u16>,
    /// The source data stream for the file contents, if any. `None` is the C++
    /// invalid `base::File`.
    pub file: Option<std::fs::File>,
    /// The start of the HTTP range request. `INVALID_RANGE` when it is not used
    /// or the range is open-ended.
    pub range_request_from: i64,
    /// The end of the HTTP range request. `INVALID_RANGE` when it is not used.
    pub range_request_to: i64,
    /// The file offset to start receiving download data. It can differ from the
    /// network offset when a range request is used.
    pub offset: i64,
    /// The file offset to start writing to disk. A negative value means that the
    /// stream writes from `offset`.
    pub file_offset: i64,
    /// The state of the hash. If set, it indicates the state of the partial file
    /// for the first `offset` bytes.
    pub hash_state: Option<Hasher>,
    /// The SHA-256 hash of the first `offset` bytes of the file. Used only if
    /// `offset` is non-zero and a file holds those bytes. Empty means that no
    /// verification is done. A binary digest.
    pub hash_of_partial_file: Vec<u8>,
    /// If true and `file_path` is empty, the user is asked where to save the
    /// download.
    pub prompt_for_save_location: bool,
    /// Whether the file should be stored in memory.
    pub use_in_memory_file: bool,
    /// Whether the file contents need to be obfuscated.
    pub needs_obfuscation: bool,
    /// Whether opening, renaming or deleting this download must reject symbolic
    /// links on its parent storage directory.
    pub disallow_parent_symlinks: bool,
    /// The size of the response body. Zero when the Content-Length header is
    /// missing or cannot be parsed.
    pub total_bytes: i64,
    /// The HTTP Last-Modified header value of the downloaded file, if present.
    /// Header values are bytes.
    pub last_modified: Vec<u8>,
}

impl DownloadSaveInfo {
    /// `DownloadSaveInfo::kLengthFullContent`: the length used when the rest of
    /// the file is requested from `offset`.
    pub const LENGTH_FULL_CONTENT: i64 = 0;

    /// `GetStartingFileWriteOffset()`.
    pub fn get_starting_file_write_offset(&self) -> i64 {
        if self.file_offset >= 0 {
            self.file_offset
        } else {
            self.offset
        }
    }

    /// `IsArbitraryRangeRequest()`.
    pub fn is_arbitrary_range_request(&self) -> bool {
        self.range_request_from != INVALID_RANGE || self.range_request_to != INVALID_RANGE
    }
}

impl Default for DownloadSaveInfo {
    /// The C++ default constructor: every field at its initial value.
    fn default() -> Self {
        Self {
            file_path: PathBuf::new(),
            suggested_name: Vec::new(),
            file: None,
            range_request_from: INVALID_RANGE,
            range_request_to: INVALID_RANGE,
            offset: 0,
            file_offset: -1,
            hash_state: None,
            hash_of_partial_file: Vec::new(),
            prompt_for_save_location: false,
            use_in_memory_file: false,
            needs_obfuscation: false,
            disallow_parent_symlinks: false,
            total_bytes: 0,
            last_modified: Vec::new(),
        }
    }
}

impl DownloadSaveInfo {
    /// `DownloadSaveInfo()`, the same as `Default::default()`.
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_cpp() {
        let info = DownloadSaveInfo::new();
        assert_eq!(info.range_request_from, INVALID_RANGE);
        assert_eq!(info.range_request_to, INVALID_RANGE);
        assert_eq!(info.offset, 0);
        assert_eq!(info.file_offset, -1);
        assert_eq!(info.total_bytes, 0);
        assert!(info.file.is_none());
        assert!(!info.prompt_for_save_location);
        assert!(!info.use_in_memory_file);
        assert!(!info.needs_obfuscation);
        assert!(!info.disallow_parent_symlinks);
        assert!(info.hash_of_partial_file.is_empty());
        assert!(info.last_modified.is_empty());
        assert_eq!(DownloadSaveInfo::LENGTH_FULL_CONTENT, 0);
    }

    #[test]
    fn starting_write_offset_prefers_file_offset() {
        let mut info = DownloadSaveInfo::new();
        info.offset = 10;
        assert_eq!(info.get_starting_file_write_offset(), 10);
        info.file_offset = 4;
        assert_eq!(info.get_starting_file_write_offset(), 4);
        info.file_offset = 0;
        assert_eq!(info.get_starting_file_write_offset(), 0);
    }

    #[test]
    fn arbitrary_range_request_is_any_range_bound() {
        let mut info = DownloadSaveInfo::new();
        assert!(!info.is_arbitrary_range_request());
        info.range_request_from = 100;
        assert!(info.is_arbitrary_range_request());
        info.range_request_from = INVALID_RANGE;
        info.range_request_to = 0;
        assert!(info.is_arbitrary_range_request());
    }
}
