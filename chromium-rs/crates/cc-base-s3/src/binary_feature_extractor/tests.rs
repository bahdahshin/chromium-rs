// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/safe_browsing/binary_feature_extractor_unittest.cc`.
//! The Windows-only test `ShareDeleteAllowsRenameOfOpenFile` is not compiled
//! here. The digests are real SHA-256 values, computed by the reference
//! primitives of `crypto-s1`.

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ClientDownloadRequest_Digests, ClientDownloadRequest_ImageHeaders,
};
use crypto_s1::reference::ReferencePrimitives;

use super::{BinaryFeatureExtractor, ExtractHeadersOption, ImageFeatureSource};

const BLOCK_SIZE: usize = 1 << 12;

/// A temporary directory of the test, removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "binary_feature_extractor_test_{}_{name}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("a test directory");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What the mock source answers for the data it is given.
type OnData = Box<dyn Fn(&[u8]) -> bool>;

/// A source that records the data it is given, and answers with `on_data`.
/// It is the mock of the C++ test, which expects one call.
struct MockSource {
    calls: Rc<Cell<usize>>,
    on_data: OnData,
}

impl ImageFeatureSource for MockSource {
    fn extract_image_features_from_data(
        &self,
        data: &[u8],
        _options: ExtractHeadersOption,
        _image_headers: &mut ClientDownloadRequest_ImageHeaders,
        _signed_data: Option<&mut Vec<Vec<u8>>>,
    ) -> bool {
        self.calls.set(self.calls.get() + 1);
        (self.on_data)(data)
    }
}

/// The fixture of `BinaryFeatureExtractorTest`.
struct Fixture {
    extractor: BinaryFeatureExtractor,
    temp_dir: TempDir,
    /// The path to a file that may be hashed.
    path: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp_dir = TempDir::new();
        let path = temp_dir.0.join("file.dll");
        Self {
            extractor: BinaryFeatureExtractor::new(Rc::new(ReferencePrimitives)),
            temp_dir,
            path,
        }
    }

    /// Writes `buffer` to `path`.
    fn write_file_to_hash(&self, buffer: &[u8]) {
        let mut file = File::options()
            .write(true)
            .create_new(true)
            .open(&self.path)
            .expect("a new file");
        file.write_all(buffer).expect("the data is written");
    }

    /// Verifies that `path` hashes to `digest`.
    fn expect_file_digest_eq(&self, digest: &[u8]) {
        let mut digests = ClientDownloadRequest_Digests::default();
        self.extractor.extract_digest(&self.path, &mut digests);
        assert!(digests.has_sha256());
        assert_eq!(digest, digests.sha256());
    }

    fn extractor_with_source(&self, source: MockSource) -> BinaryFeatureExtractor {
        BinaryFeatureExtractor::with_source(
            Box::new(source),
            Rc::new(ReferencePrimitives),
            Some(std::env::temp_dir()),
        )
    }
}

#[test]
fn extract_digest_no_file() {
    let f = Fixture::new();
    let no_file = f.temp_dir.0.join("does_not_exist.dll");
    let mut digests = ClientDownloadRequest_Digests::default();
    f.extractor.extract_digest(&no_file, &mut digests);
    assert!(!digests.has_sha256());
}

// Hash a file that is less than 1 4k block.
#[test]
fn extract_small_digest() {
    let digest: [u8; 32] = [
        0x70, 0x27, 0x7b, 0xad, 0xfc, 0xb9, 0x97, 0x6b, 0x24, 0xf9, 0x80, 0x22, 0x26, 0x2c, 0x31,
        0xea, 0x8f, 0xb2, 0x1f, 0x54, 0x93, 0x6b, 0x69, 0x8b, 0x5d, 0x54, 0xd4, 0xd4, 0x21, 0x0b,
        0x98, 0xb7,
    ];
    let file_data = "The mountains are robotic.";
    let f = Fixture::new();
    f.write_file_to_hash(file_data.as_bytes());
    f.expect_file_digest_eq(&digest);
}

// Hash a file that is exactly 1 4k block.
#[test]
fn extract_one_block_digest() {
    let digest: [u8; 32] = [
        0x4f, 0x93, 0x6e, 0xee, 0x89, 0x55, 0xa5, 0xe7, 0x46, 0xd0, 0x61, 0x43, 0x54, 0x5f, 0x33,
        0x7b, 0xdc, 0x30, 0x3a, 0x4b, 0x18, 0xb4, 0x82, 0x20, 0xe3, 0x93, 0x4c, 0x65, 0xe0, 0xc1,
        0xc0, 0x19,
    ];
    let data = vec![71_u8; BLOCK_SIZE];
    let f = Fixture::new();
    f.write_file_to_hash(&data);
    f.expect_file_digest_eq(&digest);
}

// Hash a file that is larger than 1 4k block.
#[test]
fn extract_big_block_digest() {
    let digest: [u8; 32] = [
        0xda, 0xae, 0xa0, 0xd5, 0x3b, 0xce, 0x0b, 0x4e, 0x5f, 0x5d, 0x0b, 0xc7, 0x6a, 0x69, 0x0e,
        0xf1, 0x8b, 0x2d, 0x20, 0xcd, 0xf2, 0x6d, 0x33, 0xa7, 0x70, 0xf3, 0x6b, 0x85, 0xbf, 0xce,
        0x9d, 0x5c,
    ];
    let data = vec![71_u8; BLOCK_SIZE + 1];
    let f = Fixture::new();
    f.write_file_to_hash(&data);
    f.expect_file_digest_eq(&digest);
}

#[test]
fn can_remove_file_during_execution() {
    // mmap fails if the length parameter is 0, so we need a non-empty file.
    let f = Fixture::new();
    f.write_file_to_hash(b" ");

    let calls = Rc::new(Cell::new(0));
    let deleted = Rc::new(Cell::new(false));
    let path = f.path.clone();
    let deleted_in_call = deleted.clone();
    let extractor = f.extractor_with_source(MockSource {
        calls: calls.clone(),
        on_data: Box::new(move |_data| {
            deleted_in_call.set(fs::remove_file(&path).is_ok());
            true
        }),
    });
    let mut image_headers = ClientDownloadRequest_ImageHeaders::default();
    extractor.extract_image_features(
        &f.path,
        BinaryFeatureExtractor::DEFAULT_OPTIONS,
        &mut image_headers,
        None,
    );
    assert!(deleted.get());
    assert_eq!(1, calls.get());
}

#[test]
fn extract_image_features_content_match() {
    let test_data = "Safe copy of interesting binary content";
    let f = Fixture::new();
    f.write_file_to_hash(test_data.as_bytes());

    let calls = Rc::new(Cell::new(0));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let seen_in_call = seen.clone();
    let extractor = f.extractor_with_source(MockSource {
        calls: calls.clone(),
        on_data: Box::new(move |data| {
            seen_in_call.borrow_mut().extend_from_slice(data);
            true
        }),
    });
    let mut image_headers = ClientDownloadRequest_ImageHeaders::default();
    assert!(extractor.extract_image_features(
        &f.path,
        BinaryFeatureExtractor::DEFAULT_OPTIONS,
        &mut image_headers,
        None,
    ));
    assert_eq!(1, calls.get());
    assert_eq!(test_data.as_bytes(), seen.borrow().as_slice());
}

#[test]
fn temp_file_deleted_on_success() {
    let test_data = "Temp file deletion test";
    let f = Fixture::new();
    f.write_file_to_hash(test_data.as_bytes());

    // The temporary directory is the directory of the test, as DIR_TEMP is
    // overridden in the C++ test.
    let calls = Rc::new(Cell::new(0));
    let extractor = BinaryFeatureExtractor::with_source(
        Box::new(MockSource {
            calls: calls.clone(),
            on_data: Box::new(|_data| true),
        }),
        Rc::new(ReferencePrimitives),
        Some(f.temp_dir.0.clone()),
    );
    let mut image_headers = ClientDownloadRequest_ImageHeaders::default();
    assert!(extractor.extract_image_features(
        &f.path,
        BinaryFeatureExtractor::DEFAULT_OPTIONS,
        &mut image_headers,
        None,
    ));
    assert_eq!(1, calls.get());

    let names = files_in(&f.temp_dir.0);
    assert_eq!(vec![PathBuf::from("file.dll")], names);
}

/// The names of the files (not directories) in `dir`, without the directory.
fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut names: Vec<PathBuf> = fs::read_dir(dir)
        .expect("a directory")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| PathBuf::from(entry.file_name()))
        .collect();
    names.sort();
    names
}
