// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/hash_prefix_map_unittest.cc`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_proto::components::safe_browsing::core::browser::db::v4_store::V4StoreFileFormat;
use components_safe_browsing_s1::sb_store_file_format::SbStoreFileFormat;

use crate::hash_prefix_container::{get_path, HashPrefixContainer};
use crate::hash_prefix_map::{ApplyUpdateResult, HashPrefixMap};
use crate::task_runner::current_default;

/// A directory that is unique to one test, and removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "sb_hash_prefix_map_{}_{unique}",
            std::process::id()
        ));
        let _ignored = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("the test directory can be created");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ignored = fs::remove_dir_all(&self.0);
    }
}

/// A test fixture: the base path of the store in a fresh directory.
struct Fixture {
    dir: TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            dir: TempDir::new(),
        }
    }

    fn base_path(&self) -> PathBuf {
        self.dir.0.join("HashPrefixMapTest")
    }

    fn path(&self, extension: &str) -> PathBuf {
        get_path(&self.base_path(), extension)
    }

    fn contents(&self, extension: &str) -> Vec<u8> {
        fs::read(self.path(extension)).expect("the hash prefix file can be read")
    }

    fn write(&self, extension: &str, data: &[u8]) {
        fs::write(self.path(extension), data).expect("the test file can be written");
    }
}

/// A hash file entry of the V4 file format.
fn add_hash_file(
    file_format: &mut V4StoreFileFormat,
    prefix_size: i32,
    extension: &str,
    size: u64,
) {
    file_format.hash_files.push(
        chromium_proto::components::safe_browsing::core::browser::db::v4_store::HashFile {
            prefix_size: Some(prefix_size),
            extension: Some(extension.to_owned()),
            file_size: Some(size),
            unknown_fields: Vec::new(),
        },
    );
}

#[test]
fn write_file() {
    let fixture = Fixture::new();
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    map.append(4, b"fooo");
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_some());
    assert_eq!(map.is_valid(), ApplyUpdateResult::ApplyUpdateSuccess);
    assert_eq!(file_format.hash_files.len(), 1);
    let hash_file = &file_format.hash_files[0];
    assert_eq!(hash_file.prefix_size(), 4);
    assert_eq!(fixture.contents(hash_file.extension()), b"fooo");
    let view = map.view();
    assert_eq!(view.len(), 1);
    assert_eq!(view[&4], b"fooo");
}

#[test]
fn failed_write() {
    let fixture = Fixture::new();
    let store = fixture.base_path().join("bad_dir").join("some.store");
    let mut map = HashPrefixMap::new(&store, None, 512 * 1024);
    map.append(4, b"foo");
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_none());
    assert_eq!(map.is_valid(), ApplyUpdateResult::MmapFailure);
}

#[test]
fn write_multiple_files() {
    let fixture = Fixture::new();
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    map.append(4, b"fooo");
    map.append(2, b"ba");
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_some());
    assert_eq!(map.is_valid(), ApplyUpdateResult::ApplyUpdateSuccess);

    let mut hash_files = file_format.hash_files.clone();
    hash_files.sort_by_key(|hash_file| hash_file.prefix_size());
    assert_eq!(hash_files.len(), 2);
    assert_eq!(hash_files[0].prefix_size(), 2);
    assert_eq!(fixture.contents(hash_files[0].extension()), b"ba");
    assert_eq!(hash_files[1].prefix_size(), 4);
    assert_eq!(fixture.contents(hash_files[1].extension()), b"fooo");

    let view = map.view();
    assert_eq!(view.len(), 2);
    assert_eq!(view[&4], b"fooo");
    assert_eq!(view[&2], b"ba");
}

#[test]
fn buffers_writes() {
    let fixture = Fixture::new();
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 4);
    map.append(4, b"fooo");
    let extension = map.get_extension_for_testing(4).to_owned();
    assert_eq!(fixture.contents(&extension), b"");
    map.append(4, b"barr");
    assert_eq!(fixture.contents(&extension), b"fooo");
    map.append(4, b"somemore");
    assert_eq!(fixture.contents(&extension), b"fooobarrsomemore");

    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_some());
    assert_eq!(file_format.hash_files.len(), 1);
    let hash_file = &file_format.hash_files[0];
    assert_eq!(hash_file.prefix_size(), 4);
    assert_eq!(fixture.contents(hash_file.extension()), b"fooobarrsomemore");
}

#[test]
fn read_file() {
    let fixture = Fixture::new();
    fixture.write("foo", b"fooo");
    let mut file_format = V4StoreFileFormat::default();
    add_hash_file(&mut file_format, 4, "foo", 4);
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    let sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert_eq!(
        map.read_from_disk(&sb_file_format),
        ApplyUpdateResult::ApplyUpdateSuccess
    );
    assert_eq!(map.is_valid(), ApplyUpdateResult::ApplyUpdateSuccess);
    let view = map.view();
    assert_eq!(view.len(), 1);
    assert_eq!(view[&4], b"fooo");
}

#[test]
fn read_multiple_files() {
    let fixture = Fixture::new();
    fixture.write("foo", b"fooo");
    fixture.write("bar", b"barr");
    let mut file_format = V4StoreFileFormat::default();
    add_hash_file(&mut file_format, 4, "foo", 4);
    add_hash_file(&mut file_format, 2, "bar", 4);
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    let sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert_eq!(
        map.read_from_disk(&sb_file_format),
        ApplyUpdateResult::ApplyUpdateSuccess
    );
    assert_eq!(map.is_valid(), ApplyUpdateResult::ApplyUpdateSuccess);
    let view = map.view();
    assert_eq!(view.len(), 2);
    assert_eq!(view[&4], b"fooo");
    assert_eq!(view[&2], b"barr");
}

#[test]
fn read_file_invalid() {
    // No file has been created.
    let fixture = Fixture::new();
    let mut file_format = V4StoreFileFormat::default();
    add_hash_file(&mut file_format, 4, "foo", 4);
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    let sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert_eq!(
        map.read_from_disk(&sb_file_format),
        ApplyUpdateResult::MmapFailure
    );
    assert_eq!(map.is_valid(), ApplyUpdateResult::MmapFailure);
}

#[test]
fn read_file_wrong_size() {
    let fixture = Fixture::new();
    fixture.write("foo", b"");
    let mut file_format = V4StoreFileFormat::default();
    add_hash_file(&mut file_format, 4, "foo", 4);
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    let sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert_eq!(
        map.read_from_disk(&sb_file_format),
        ApplyUpdateResult::MmapFailure
    );
}

#[test]
fn read_file_invalid_size() {
    // The file size must be a multiple of the prefix size.
    let fixture = Fixture::new();
    fixture.write("foo", b"foo");
    let mut file_format = V4StoreFileFormat::default();
    add_hash_file(&mut file_format, 4, "foo", 3);
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    let sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert_eq!(
        map.read_from_disk(&sb_file_format),
        ApplyUpdateResult::AdditionsSizeUnexpectedFailure
    );
}

#[test]
fn write_and_read_file() {
    let fixture = Fixture::new();
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    map.append(4, b"fooo");
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_some());
    assert_eq!(map.is_valid(), ApplyUpdateResult::ApplyUpdateSuccess);

    let mut map_read = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    let sb_file_format_read = SbStoreFileFormat::from_v4(&mut file_format);
    assert_eq!(
        map_read.read_from_disk(&sb_file_format_read),
        ApplyUpdateResult::ApplyUpdateSuccess
    );
    assert_eq!(map_read.is_valid(), ApplyUpdateResult::ApplyUpdateSuccess);
    let view = map_read.view();
    assert_eq!(view.len(), 1);
    assert_eq!(view[&4], b"fooo");
}

#[test]
fn clearing_map_before_write_deletes_file() {
    let fixture = Fixture::new();
    let mut map = HashPrefixMap::new(&fixture.base_path(), Some(current_default()), 1);
    map.append(4, b"foo");
    let extension = map.get_extension_for_testing(4).to_owned();
    assert_eq!(fixture.contents(&extension), b"foo");
    map.clear_and_wait_for_testing();
    assert!(!fixture.path(&extension).exists());
}

#[test]
fn get_matching_hash_prefix() {
    let fixture = Fixture::new();
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    let s = b"abcd";
    map.append(4, s);
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_some());
    assert_eq!(map.is_valid(), ApplyUpdateResult::ApplyUpdateSuccess);
    assert_eq!(file_format.hash_files.len(), 1);
    assert_eq!(map.get_matching_hash_prefix(s), s);
    assert_eq!(map.get_matching_hash_prefix(b"abcdfoobar"), s);
    assert_eq!(map.get_matching_hash_prefix(b"blah"), b"");
}

/// The data of a map is still valid after writing it.
#[test]
fn valid_after_write() {
    let fixture = Fixture::new();
    let mut hash_prefix_map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    hash_prefix_map.append(4, b"fooo");
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(hash_prefix_map.write_to_disk(&mut sb_file_format).is_some());
    let view = hash_prefix_map.view();
    assert_eq!(view.len(), 1);
    assert_eq!(view[&4], b"fooo");
}

#[test]
fn extension_format() {
    let fixture = Fixture::new();
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    map.append(4, b"fooo");
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_some());
    assert_eq!(ApplyUpdateResult::ApplyUpdateSuccess, map.is_valid());
    assert_eq!(file_format.hash_files.len(), 1);
    let extension = &file_format.hash_files[0].extension();

    // The extension is "{prefix_size}_{timestamp_in_microseconds}".
    assert!(extension.starts_with("4_"));
    let numeric_part = &extension[2..];
    assert!(numeric_part.parse::<u64>().is_ok());
}

#[test]
fn get_paths() {
    let fixture = Fixture::new();
    let mut map = HashPrefixMap::new(&fixture.base_path(), None, 512 * 1024);
    // Before any file is added, there are no paths.
    assert!(map.get_paths().is_empty());
    map.append(4, b"fooo");
    map.append(2, b"ba");
    // Before the write, the files are created for writing, not for reading.
    assert!(map.get_paths().is_empty());
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_some());
    // After the write, the files are readable.
    let expected: BTreeSet<PathBuf> = file_format
        .hash_files
        .iter()
        .map(|hash_file| fixture.path(hash_file.extension()))
        .collect();
    let actual: BTreeSet<PathBuf> = map.get_paths().into_iter().collect();
    assert_eq!(actual, expected);
}
