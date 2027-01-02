// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/driver_entry.h`
//! and `driver_entry.cc`.
//!
//! `scoped_refptr` fields are `Option<Rc<_>>`: a null pointer is `None`.
//! `base::Time()` (the null time) is `None`. `base::FilePath()` is an empty
//! `PathBuf`.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;

/// `DriverEntry::State`: the states of a download, mostly the same as
/// `download::DownloadItem::DownloadState`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    InProgress = 0,
    Complete = 1,
    Cancelled = 2,
    Interrupted = 3,
    /// Not created from a download item object.
    Unknown = 4,
}

/// `download::DriverEntry`: what the download driver reports about a download.
#[derive(Clone)]
pub struct DriverEntry {
    /// The unique identifier of the download.
    pub guid: String,
    /// The current state of the download.
    pub state: State,
    /// Whether the download is paused.
    pub paused: bool,
    /// Whether the download is done.
    pub done: bool,
    /// Whether the download is resumable.
    pub can_resume: bool,
    /// The number of bytes downloaded.
    pub bytes_downloaded: u64,
    /// The expected total size of the download, 0 if unknown.
    pub expected_total_size: u64,
    /// The physical file path of the download. Empty in incognito mode.
    pub current_file_path: PathBuf,
    /// The in-memory download data, available after the download completes in
    /// incognito mode.
    pub in_memory_data: Option<Rc<Vec<u8>>>,
    /// When the download was marked complete. `None` if it is not complete.
    pub completion_time: Option<SystemTime>,
    /// The response headers for the most recent download request.
    pub response_headers: Option<Rc<HttpResponseHeaders>>,
    /// The URL chain of the download, ending with the URL that served it.
    pub url_chain: Vec<GURL>,
    /// The hex-encoded SHA-256 of the file contents, empty if there is none.
    pub hash256: String,
}

impl Default for DriverEntry {
    fn default() -> Self {
        Self {
            guid: String::new(),
            state: State::Unknown,
            paused: false,
            done: false,
            can_resume: true,
            bytes_downloaded: 0,
            expected_total_size: 0,
            current_file_path: PathBuf::new(),
            in_memory_data: None,
            completion_time: None,
            response_headers: None,
            url_chain: Vec::new(),
            hash256: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_match_the_constructor() {
        let entry = DriverEntry::default();
        assert_eq!(entry.guid, "");
        assert_eq!(entry.state, State::Unknown);
        assert!(!entry.paused);
        assert!(!entry.done);
        assert!(entry.can_resume);
        assert_eq!(entry.bytes_downloaded, 0);
        assert_eq!(entry.expected_total_size, 0);
        assert_eq!(entry.current_file_path, PathBuf::new());
        assert!(entry.in_memory_data.is_none());
        assert!(entry.completion_time.is_none());
        assert!(entry.response_headers.is_none());
        assert!(entry.url_chain.is_empty());
        assert_eq!(entry.hash256, "");
    }

    #[test]
    fn state_values_match_the_cpp_enum() {
        assert_eq!(State::InProgress as i32, 0);
        assert_eq!(State::Complete as i32, 1);
        assert_eq!(State::Cancelled as i32, 2);
        assert_eq!(State::Interrupted as i32, 3);
        assert_eq!(State::Unknown as i32, 4);
    }

    #[test]
    fn copy_shares_the_in_memory_data() {
        let data = Rc::new(vec![1, 2, 3]);
        let entry = DriverEntry {
            guid: "guid".to_owned(),
            in_memory_data: Some(Rc::clone(&data)),
            ..DriverEntry::default()
        };
        let copy = entry.clone();
        assert_eq!(copy.guid, "guid");
        let copied = copy.in_memory_data.expect("copy keeps the data");
        assert!(Rc::ptr_eq(&copied, &data));
    }
}
