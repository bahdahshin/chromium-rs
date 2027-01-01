// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `extension_paths`. The C++ file has no unit test.

use std::path::PathBuf;

use crate::extension_paths::{
    path_provider, register_path_provider, PathLookup, PathProvider, PathProviderRegistry,
    DIR_TEST_DATA, PATH_END, PATH_START,
};

struct FakeLookup(Option<PathBuf>);

impl PathLookup for FakeLookup {
    fn src_test_data_root(&self) -> Option<PathBuf> {
        self.0.clone()
    }
}

fn unique_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "components-services-s5-{}-{}",
        name,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the test directory");
    dir
}

#[test]
fn key_values() {
    assert_eq!(PATH_START, 6000);
    assert_eq!(DIR_TEST_DATA, 6001);
    assert_eq!(PATH_END, 6002);
}

#[test]
fn other_keys_are_not_provided() {
    let root = unique_dir("other-keys");
    let lookup = FakeLookup(Some(root.clone()));
    assert_eq!(path_provider(PATH_START, &lookup), None);
    assert_eq!(path_provider(PATH_END, &lookup), None);
    assert_eq!(path_provider(DIR_TEST_DATA - 1, &lookup), None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn missing_root_is_not_provided() {
    let lookup = FakeLookup(None);
    assert_eq!(path_provider(DIR_TEST_DATA, &lookup), None);
}

#[test]
fn missing_directory_is_not_created() {
    let root = unique_dir("missing-dir");
    let lookup = FakeLookup(Some(root.clone()));
    assert_eq!(path_provider(DIR_TEST_DATA, &lookup), None);
    assert!(!root.join("extensions").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn existing_directory_is_provided() {
    let root = unique_dir("existing-dir");
    let data = root.join("extensions").join("test").join("data");
    std::fs::create_dir_all(&data).expect("create the data directory");
    let lookup = FakeLookup(Some(root.clone()));
    assert_eq!(path_provider(DIR_TEST_DATA, &lookup), Some(data));
    let _ = std::fs::remove_dir_all(&root);
}

#[derive(Default)]
struct FakeRegistry {
    calls: Vec<(i32, i32)>,
    provider_ok: bool,
}

impl PathProviderRegistry for FakeRegistry {
    fn register_provider(&mut self, provider: PathProvider, start: i32, end: i32) {
        self.provider_ok = provider(DIR_TEST_DATA, &FakeLookup(None)).is_none();
        self.calls.push((start, end));
    }
}

#[test]
fn register_path_provider_registers_the_range_once() {
    let mut registry = FakeRegistry::default();
    register_path_provider(&mut registry);
    assert_eq!(registry.calls, vec![(PATH_START, PATH_END)]);
    assert!(registry.provider_ok);
}
