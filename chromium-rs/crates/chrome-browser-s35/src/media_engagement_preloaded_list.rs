// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/media_engagement_preloaded_list.{h,cc}`.
//!
//! The list holds a DAFSA (a compact set of strings) of the origins with a
//! high media engagement. The list is read from a protocol buffer file
//! (`chrome/browser/media/media_engagement_preload.proto`). That message is not
//! in `chromium-proto`, so [`PreloadedData`] is written here with the same
//! field: `optional bytes dafsa = 1`.
//!
//! The C++ `NoDestructor` singleton is [`get_instance`], per thread. The
//! sequence checks are not ported: the Rust type has no sequence identity.
//!
//! The C++ `DafsaResult` is [`DafsaResult`]. Its values are the C++ values.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::LazyLock;

use chromium_proto::wire::{self, Message};
use net_base_s1::lookup_string_in_fixed_set::lookup_string_in_fixed_set;
use url_s3::origin::Origin;
use url_s3::url_canon_stdurl::default_port_for_scheme;

/// `chrome_browser_media::PreloadedData`: the preloaded DAFSA data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreloadedData {
    /// `dafsa`: the data in DAFSA format.
    pub dafsa: Option<Vec<u8>>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl PreloadedData {
    /// `dafsa()`: the data, or nothing if it is not set.
    pub fn dafsa(&self) -> &[u8] {
        self.dafsa.as_deref().unwrap_or(&[])
    }
}

impl Message for PreloadedData {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => {
                wire::get_opt::<wire::Bytes>(&mut self.dafsa, 1, wire, r, &mut self.unknown_fields)
            }
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Bytes>(w, 1, &self.dafsa);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<PreloadedData> =
            LazyLock::new(<PreloadedData as Default>::default);
        &DEFAULT
    }
}

/// `MediaEngagementPreloadedList::DafsaResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DafsaResult {
    /// `kNotFound`: the string was not found.
    NotFound = -1,
    /// `kFoundHttpsOnly`: the string was found. Only HTTPS is allowed.
    FoundHttpsOnly = 0,
    /// `kFoundHttpOrHttps`: the string was found, and both HTTP and HTTPS are
    /// allowed.
    FoundHttpOrHttps = 1,
}

impl DafsaResult {
    /// Converts the value that the DAFSA lookup returns. Unknown values are
    /// not found, as the C++ `value_or(kNotFound)` does for no value.
    fn from_lookup(value: Option<i32>) -> Self {
        match value {
            Some(0) => Self::FoundHttpsOnly,
            Some(1) => Self::FoundHttpOrHttps,
            _ => Self::NotFound,
        }
    }
}

/// `MediaEngagementPreloadedList`: the preloaded origins with high media
/// engagement.
#[derive(Default)]
pub struct MediaEngagementPreloadedList {
    /// The preloaded data in DAFSA format.
    dafsa: RefCell<Vec<u8>>,
    /// True once a list has been loaded.
    is_loaded: Cell<bool>,
}

thread_local! {
    /// The singleton of [`get_instance`].
    static INSTANCE: Rc<MediaEngagementPreloadedList> =
        Rc::new(MediaEngagementPreloadedList::new());
}

/// `MediaEngagementPreloadedList::GetInstance()`: the list of this thread.
pub fn get_instance() -> Rc<MediaEngagementPreloadedList> {
    INSTANCE.with(Rc::clone)
}

/// `MediaEngagementPreloadedList::ParseFromFile(path)`: reads the DAFSA data
/// from the file at `path`. Returns `None` if the file is missing, cannot be
/// read, or is not a valid message.
pub fn parse_from_file(path: &Path) -> Option<Vec<u8>> {
    if !path.exists() {
        return None;
    }
    let file_data = std::fs::read(path).ok()?;
    let message = PreloadedData::decode(&file_data).ok()?;
    Some(message.dafsa().to_vec())
}

impl MediaEngagementPreloadedList {
    /// `MediaEngagementPreloadedList()`: an empty list that is not loaded.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loaded()`: true if a list has been loaded.
    pub fn loaded(&self) -> bool {
        self.is_loaded.get()
    }

    /// `empty()`: true if the loaded list has no data.
    pub fn empty(&self) -> bool {
        self.dafsa.borrow().is_empty()
    }

    /// `GetWeakPtr()`: a weak handle to this list. The list must be in an `Rc`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `LoadFromFile(path)`: loads the DAFSA data from `path`. Returns false if
    /// that fails, and then the list is not changed.
    pub fn load_from_file(&self, path: &Path) -> bool {
        match parse_from_file(path) {
            Some(dafsa) => {
                self.load_from_data(dafsa);
                true
            }
            None => false,
        }
    }

    /// `LoadFromData(dafsa)`: replaces the DAFSA data, and marks the list as
    /// loaded.
    pub fn load_from_data(&self, dafsa: Vec<u8>) {
        // The old data is dropped after the borrow ends.
        let previous = self.dafsa.replace(dafsa);
        drop(previous);
        self.is_loaded.set(true);
    }

    /// `CheckOriginIsPresent(origin)`: true if the origin has a high global
    /// engagement and is in the preloaded list.
    pub fn check_origin_is_present(&self, origin: &Origin) -> bool {
        // Check if we have loaded the data.
        if !self.loaded() {
            return false;
        }

        // Check if the data is empty.
        if self.empty() {
            return false;
        }

        // By default we are just searching for the hostname.
        let mut location = origin.host().to_vec();

        // Add :<port> if we use a non-default port.
        if i32::from(origin.port()) != default_port_for_scheme(origin.scheme()) {
            location.push(b':');
            location.extend_from_slice(origin.port().to_string().as_bytes());
        }

        // The list holds ASCII text only, so a location that is not UTF-8 is
        // not in it.
        let Ok(location) = std::str::from_utf8(&location) else {
            return false;
        };

        // Check the string is present and check the scheme matches.
        match self.check_string_is_present(location) {
            // Only HTTPS is allowed by default.
            DafsaResult::FoundHttpsOnly => origin.scheme() == b"https",
            // Allow either HTTP or HTTPS.
            DafsaResult::FoundHttpOrHttps => {
                origin.scheme() == b"http" || origin.scheme() == b"https"
            }
            DafsaResult::NotFound => false,
        }
    }

    /// `CheckStringIsPresent(input)`: looks `input` up in the preloaded data.
    pub fn check_string_is_present(&self, input: &str) -> DafsaResult {
        let dafsa = self.dafsa.borrow();
        DafsaResult::from_lookup(lookup_string_in_fixed_set(&dafsa, input))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in a temporary folder, removed when dropped.
    struct TempFile {
        path: std::path::PathBuf,
    }

    impl TempFile {
        fn new(name: &str, contents: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "media_engagement_preloaded_list_{}_{name}",
                std::process::id()
            ));
            std::fs::write(&path, contents).unwrap_or_else(|_| panic!("write {path:?}"));
            Self { path }
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    #[test]
    fn load_missing_file() {
        let list = MediaEngagementPreloadedList::new();
        let missing = std::env::temp_dir().join("media_engagement_missing_file.pb");
        assert!(!list.load_from_file(&missing));
        assert!(!list.loaded());
        assert!(list.empty());
    }

    #[test]
    fn load_file_read_failed() {
        // A directory exists, but it cannot be read as a file.
        let list = MediaEngagementPreloadedList::new();
        assert!(!list.load_from_file(Path::new("..")));
        assert!(!list.loaded());
        assert!(list.empty());

        let origin =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"example.com".to_vec(), 443);
        assert!(!list.check_origin_is_present(&origin));
    }

    #[test]
    fn load_bad_format_file() {
        // Bytes that are not a valid message: a field with a truncated length.
        let bad = TempFile::new("bad_format.pb", &[0x0a, 0xff, 0xff]);
        let list = MediaEngagementPreloadedList::new();
        assert!(!list.load_from_file(&bad.path));
        assert!(!list.loaded());
        assert!(list.empty());

        let origin =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"example.com".to_vec(), 443);
        assert!(!list.check_origin_is_present(&origin));
    }

    #[test]
    fn load_empty_file() {
        let empty = TempFile::new("empty.pb", b"");
        let list = MediaEngagementPreloadedList::new();
        assert!(list.load_from_file(&empty.path));
        assert!(list.loaded());
        assert!(list.empty());
    }

    #[test]
    fn parse_from_file_and_load_from_data() {
        let missing = std::env::temp_dir().join("media_engagement_missing_file.pb");
        assert!(parse_from_file(&missing).is_none());
        let bad = TempFile::new("bad_format_parse.pb", &[0x0a, 0xff, 0xff]);
        assert!(parse_from_file(&bad.path).is_none());
        assert!(parse_from_file(Path::new("..")).is_none());

        let empty = TempFile::new("empty_parse.pb", b"");
        let empty_dafsa = parse_from_file(&empty.path);
        assert_eq!(empty_dafsa.as_deref(), Some(&[][..]));

        // A message with the field set to three bytes.
        let with_data = TempFile::new("with_data.pb", &[0x0a, 0x03, 0x01, 0x02, 0x03]);
        assert_eq!(parse_from_file(&with_data.path), Some(vec![1, 2, 3]));

        let list = MediaEngagementPreloadedList::new();
        list.load_from_data(vec![1, 2, 3]);
        assert!(list.loaded());
        assert!(!list.empty());
        list.load_from_data(empty_dafsa.unwrap_or_default());
        assert!(list.loaded());
        assert!(list.empty());
        assert_eq!(
            list.check_string_is_present("example.com"),
            DafsaResult::NotFound
        );
    }

    #[test]
    fn dafsa_result_values_match_the_cpp() {
        assert_eq!(DafsaResult::NotFound as i32, -1);
        assert_eq!(DafsaResult::FoundHttpsOnly as i32, 0);
        assert_eq!(DafsaResult::FoundHttpOrHttps as i32, 1);
    }

    #[test]
    fn get_instance_is_one_list_per_thread() {
        let first = get_instance();
        let second = get_instance();
        assert!(Rc::ptr_eq(&first, &second));
        assert!(!first.loaded());
    }
}
