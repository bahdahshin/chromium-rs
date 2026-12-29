// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `resource_cache_unittest.cc`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::ResourceCache;

const KEY1: &[u8] = b"key 1";
const KEY2: &[u8] = b"key 2";
const KEY3: &[u8] = b"key 3";
const SUB_A: &[u8] = b"a";
const SUB_B: &[u8] = b"bb";
const SUB_C: &[u8] = b"ccc";
const SUB_D: &[u8] = b"dddd";
const SUB_E: &[u8] = b"eeeee";
const DATA0: &[u8] = b"{ \"key\": \"value\" }";
const DATA1: &[u8] = b"{}";
const MAX_CACHE_SIZE: i64 = 1024 * 10;

/// A temporary directory that is removed when it goes out of scope.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "resource-cache-test-{}-{unique}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn load_all(cache: &ResourceCache, key: &[u8]) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut contents = BTreeMap::new();
    cache.load_all_subkeys(key, &mut contents);
    contents
}

#[test]
fn store_and_load() {
    let dir = TempDir::new();
    let mut cache = ResourceCache::new(dir.path().to_path_buf(), None);

    // No data initially.
    let mut data = Vec::new();
    assert!(cache.load(KEY1, SUB_A, &mut data).is_none());

    // Store some data and load it.
    let file_path = cache.store(KEY1, SUB_A, DATA0).expect("store");
    assert_eq!(fs::read(&file_path).expect("read"), DATA0);
    let file_path = cache.load(KEY1, SUB_A, &mut data).expect("load");
    assert_eq!(fs::read(&file_path).expect("read"), DATA0);
    assert_eq!(data, DATA0);

    // Store more data in another subkey.
    assert!(cache.store(KEY1, SUB_B, DATA1).is_some());

    // Write subkeys to two other keys.
    assert!(cache.store(KEY2, SUB_A, DATA0).is_some());
    assert!(cache.store(KEY2, SUB_B, DATA1).is_some());
    assert!(cache.store(KEY3, SUB_A, DATA0).is_some());
    assert!(cache.store(KEY3, SUB_B, DATA1).is_some());

    // Enumerate all the subkeys.
    let contents = load_all(&cache, KEY1);
    assert_eq!(contents.len(), 2);
    assert_eq!(contents[SUB_A], DATA0);
    assert_eq!(contents[SUB_B], DATA1);

    // Store more subkeys.
    assert!(cache.store(KEY1, SUB_C, DATA1).is_some());
    assert!(cache.store(KEY1, SUB_D, DATA1).is_some());
    assert!(cache.store(KEY1, SUB_E, DATA1).is_some());

    // Now purge some of them.
    let keep: BTreeSet<Vec<u8>> = [SUB_B.to_vec(), SUB_D.to_vec()].into_iter().collect();
    cache.purge_other_subkeys(KEY1, &keep);

    // Enumerate all the remaining subkeys.
    let contents = load_all(&cache, KEY1);
    assert_eq!(contents.len(), 2);
    assert_eq!(contents[SUB_B], DATA1);
    assert_eq!(contents[SUB_D], DATA1);

    // Delete subkeys directly.
    cache.delete(KEY1, SUB_B);
    cache.delete(KEY1, SUB_D);
    assert_eq!(load_all(&cache, KEY1).len(), 0);

    // The other two keys were not affected.
    let contents = load_all(&cache, KEY2);
    assert_eq!(contents.len(), 2);
    assert_eq!(contents[SUB_A], DATA0);
    assert_eq!(contents[SUB_B], DATA1);
    let contents = load_all(&cache, KEY3);
    assert_eq!(contents.len(), 2);
    assert_eq!(contents[SUB_A], DATA0);
    assert_eq!(contents[SUB_B], DATA1);

    // Now purge all keys except the third.
    let keep: BTreeSet<Vec<u8>> = [KEY3.to_vec()].into_iter().collect();
    cache.purge_other_keys(&keep);

    // The first two keys are empty.
    assert_eq!(load_all(&cache, KEY1).len(), 0);
    assert_eq!(load_all(&cache, KEY1).len(), 0);

    // The third key is unaffected.
    let contents = load_all(&cache, KEY3);
    assert_eq!(contents.len(), 2);
    assert_eq!(contents[SUB_A], DATA0);
    assert_eq!(contents[SUB_B], DATA1);
}

#[test]
fn filter_subkeys() {
    let dir = TempDir::new();
    let mut cache = ResourceCache::new(dir.path().to_path_buf(), None);

    // Store some data.
    assert!(cache.store(KEY1, SUB_A, DATA0).is_some());
    assert!(cache.store(KEY1, SUB_B, DATA1).is_some());
    assert!(cache.store(KEY1, SUB_C, DATA0).is_some());
    assert!(cache.store(KEY2, SUB_A, DATA0).is_some());
    assert!(cache.store(KEY2, SUB_B, DATA1).is_some());
    assert!(cache.store(KEY3, SUB_A, DATA0).is_some());
    assert!(cache.store(KEY3, SUB_B, DATA1).is_some());

    // Check the contents of KEY1.
    let contents = load_all(&cache, KEY1);
    assert_eq!(contents.len(), 3);
    assert_eq!(contents[SUB_A], DATA0);
    assert_eq!(contents[SUB_B], DATA1);
    assert_eq!(contents[SUB_C], DATA0);

    // Filter some subkeys.
    cache.filter_subkeys(KEY1, &|subkey: &[u8]| subkey == SUB_A);

    // Check the contents of KEY1 again.
    let contents = load_all(&cache, KEY1);
    assert_eq!(contents.len(), 2);
    assert_eq!(contents[SUB_B], DATA1);
    assert_eq!(contents[SUB_C], DATA0);

    // Other keys were not affected.
    assert_eq!(load_all(&cache, KEY2).len(), 2);
    assert_eq!(load_all(&cache, KEY3).len(), 2);
}

#[test]
fn store_with_enabled_cache_limit() {
    let dir = TempDir::new();
    let mut cache = ResourceCache::new(dir.path().to_path_buf(), Some(MAX_CACHE_SIZE));
    let data_1kb = vec![b' '; 1024];
    let data_2kb = vec![b' '; 1024 * 2];
    let data_9kb = vec![b' '; 1024 * 9];
    let data_9kb_updated = vec![b'*'; 1024 * 9];

    // Put first subkey with 9Kb data in cache.
    assert!(cache.store(KEY1, SUB_A, &data_9kb).is_some());

    // Try to put second subkey with 2Kb data in cache, expected to fail while
    // total size exceeds 10Kb.
    assert!(cache.store(KEY2, SUB_B, &data_2kb).is_none());

    // Put second subkey with 1Kb data in cache.
    assert!(cache.store(KEY2, SUB_C, &data_1kb).is_some());

    // Try to put third subkey with 2 bytes data in cache, expected to fail while
    // total size exceeds 10Kb.
    assert!(cache.store(KEY1, SUB_B, DATA1).is_none());

    // Remove keys with all subkeys.
    cache.clear(KEY1);
    cache.clear(KEY2);

    // Put first subkey with 9Kb data in cache.
    assert!(cache.store(KEY3, SUB_A, &data_9kb).is_some());

    // Put second subkey with 1Kb data in cache.
    assert!(cache.store(KEY3, SUB_B, &data_1kb).is_some());

    // Try to put third subkey with 2 bytes data in cache, expected to fail while
    // total size exceeds 10Kb.
    assert!(cache.store(KEY1, SUB_B, DATA1).is_none());

    // Replace data in first subkey with another 9Kb data.
    assert!(cache.store(KEY3, SUB_A, &data_9kb_updated).is_some());

    // Remove this key with 9Kb data.
    cache.delete(KEY3, SUB_A);

    // Put second subkey with 2 bytes data in cache.
    assert!(cache.store(KEY1, SUB_B, DATA1).is_some());
}

#[cfg(unix)]
#[test]
fn store_in_directory_with_cycle_symlinks() {
    let dir = TempDir::new();
    let inner_dir = dir.path().join("inner");
    fs::create_dir_all(&inner_dir).expect("create inner");
    let symlink_to_parent = inner_dir.join("symlink");
    std::os::unix::fs::symlink(dir.path(), &symlink_to_parent).expect("symlink");
    let data_10kb = vec![b' '; 1024 * 10];
    let mut cache = ResourceCache::new(dir.path().to_path_buf(), Some(MAX_CACHE_SIZE));

    // Check if the cache is empty.
    assert!(cache.store(KEY1, SUB_A, &data_10kb).is_some());
}

#[cfg(unix)]
#[test]
fn store_in_directory_with_symlink_to_root() {
    let dir = TempDir::new();
    let inner_dir = dir.path().join("inner");
    fs::create_dir_all(&inner_dir).expect("create inner");
    let symlink_to_root = dir.path().join("symlink");
    std::os::unix::fs::symlink("/", &symlink_to_root).expect("symlink");
    let data_10kb = vec![b' '; 1024 * 10];
    let mut cache = ResourceCache::new(dir.path().to_path_buf(), Some(MAX_CACHE_SIZE));

    // Check if the cache is empty.
    assert!(cache.store(KEY1, SUB_A, &data_10kb).is_some());
}
