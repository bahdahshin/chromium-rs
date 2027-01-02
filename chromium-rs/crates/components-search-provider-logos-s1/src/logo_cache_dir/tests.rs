// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/search_provider_logos/logo_cache_dir_unittest.cc`.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::LogoCacheDir;

const TEST_FILE_NAME: &str = "test_file";

/// A temporary directory that is removed when dropped (`base::ScopedTempDir`).
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "logo_cache_dir_test_{}_{}",
            std::process::id(),
            unique
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        TempDir(path)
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

struct Fixture {
    parent_dir: TempDir,
    external_dir: TempDir,
    cache_dir_path: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let parent_dir = TempDir::new();
        let external_dir = TempDir::new();
        let cache_dir_path = parent_dir.path().join("cache");
        Fixture {
            parent_dir,
            external_dir,
            cache_dir_path,
        }
    }
}

fn write_string(dir: &LogoCacheDir, data: &str) -> bool {
    dir.write_file(OsStr::new(TEST_FILE_NAME), data.as_bytes())
}

fn read_file(dir: &LogoCacheDir) -> Option<Vec<u8>> {
    let mut contents = Vec::new();
    dir.read_file(OsStr::new(TEST_FILE_NAME), &mut contents)
        .then_some(contents)
}

fn read_external(path: &Path) -> Vec<u8> {
    fs::read(path).expect("read external file")
}

#[test]
fn open_read_write_remove() {
    let fixture = Fixture::new();
    assert!(!LogoCacheDir::open(Path::new(""), true).is_valid());
    assert!(!LogoCacheDir::open(&fixture.cache_dir_path, false).is_valid());

    let dir = LogoCacheDir::open(&fixture.cache_dir_path, true);
    assert!(dir.is_valid());
    assert!(fixture.cache_dir_path.is_dir());

    assert!(read_file(&dir).is_none());
    assert!(dir.remove_file(OsStr::new(TEST_FILE_NAME)));

    assert!(write_string(&dir, "hello"));
    assert_eq!(read_file(&dir).as_deref(), Some(&b"hello"[..]));

    assert!(write_string(&dir, "world"));
    assert_eq!(read_file(&dir).as_deref(), Some(&b"world"[..]));

    assert!(dir.remove_file(OsStr::new(TEST_FILE_NAME)));
    assert!(read_file(&dir).is_none());
}

#[test]
fn rejects_directory_at_file_path() {
    let fixture = Fixture::new();
    let dir = LogoCacheDir::open(&fixture.cache_dir_path, true);
    assert!(dir.is_valid());

    let file_as_dir = fixture.cache_dir_path.join(TEST_FILE_NAME);
    fs::create_dir_all(&file_as_dir).expect("create directory");

    assert!(read_file(&dir).is_none());
    assert!(file_as_dir.is_dir());

    // Writing over a non-empty directory must fail and preserve its contents.
    let nested = file_as_dir.join("nested_file");
    fs::write(&nested, "keep").expect("write nested");
    assert!(!write_string(&dir, "overwrite"));
    assert!(nested.exists());
}

#[test]
fn write_does_not_modify_hard_link_target() {
    let fixture = Fixture::new();
    fs::create_dir_all(&fixture.cache_dir_path).expect("create cache dir");
    let existing_target = fixture.parent_dir.path().join("existing_target");
    fs::write(&existing_target, "original").expect("write target");
    fs::hard_link(
        &existing_target,
        fixture.cache_dir_path.join(TEST_FILE_NAME),
    )
    .expect("create hard link");

    let dir = LogoCacheDir::open(&fixture.cache_dir_path, false);
    assert!(dir.is_valid());
    assert!(write_string(&dir, "new_data"));
    assert_eq!(read_external(&existing_target), b"original");

    assert_eq!(read_file(&dir).as_deref(), Some(&b"new_data"[..]));
}

#[test]
fn does_not_follow_file_symlinks() {
    let fixture = Fixture::new();
    let dir = LogoCacheDir::open(&fixture.cache_dir_path, true);
    assert!(dir.is_valid());

    let existing_target = fixture.external_dir.path().join("existing_target");
    fs::write(&existing_target, "original").expect("write target");
    let link_path = fixture.cache_dir_path.join(TEST_FILE_NAME);
    symlink(&existing_target, &link_path).expect("create symlink");

    assert!(read_file(&dir).is_none());
    assert!(write_string(&dir, "new_data"));
    assert_eq!(read_external(&existing_target), b"original");
    assert!(!link_path.is_symlink());

    let non_existent_target = fixture.external_dir.path().join("non_existent_target");
    fs::remove_file(&link_path).expect("remove link");
    symlink(&non_existent_target, &link_path).expect("create dangling symlink");
    assert!(write_string(&dir, "new_data"));
    assert!(!non_existent_target.exists());
    assert!(!link_path.is_symlink());
}

#[test]
fn rejects_symlinked_directory_and_parent() {
    let fixture = Fixture::new();

    // Symlinked cache directory (both bare and with trailing separator).
    symlink(fixture.external_dir.path(), &fixture.cache_dir_path).expect("create symlink");
    assert!(!LogoCacheDir::open(&fixture.cache_dir_path, false).is_valid());
    assert!(!LogoCacheDir::open(&fixture.cache_dir_path, true).is_valid());
    let with_trailing_sep = PathBuf::from(format!("{}/", fixture.cache_dir_path.display()));
    assert!(!LogoCacheDir::open(&with_trailing_sep, true).is_valid());

    // Dangling symlink at cache directory must not create target.
    fs::remove_file(&fixture.cache_dir_path).expect("remove symlink");
    let non_existent_dir = fixture.external_dir.path().join("non_existent_dir");
    symlink(&non_existent_dir, &fixture.cache_dir_path).expect("create dangling symlink");
    assert!(!LogoCacheDir::open(&fixture.cache_dir_path, true).is_valid());
    assert!(!non_existent_dir.exists());

    // Symlinked parent directory must not allow creating nested cache dir.
    fs::remove_file(&fixture.cache_dir_path).expect("remove symlink");
    let symlink_parent = fixture.parent_dir.path().join("symlink_parent");
    symlink(fixture.external_dir.path(), &symlink_parent).expect("create parent symlink");
    let nested_cache = symlink_parent.join("nested_cache");
    assert!(!LogoCacheDir::open(&nested_cache, true).is_valid());
    assert!(!fixture.external_dir.path().join("nested_cache").exists());
}

#[test]
fn directory_swap_after_open_does_not_redirect_operations() {
    let fixture = Fixture::new();
    let external_file = fixture.external_dir.path().join(TEST_FILE_NAME);
    fs::write(&external_file, "external_secret").expect("write external file");

    let dir = LogoCacheDir::open(&fixture.cache_dir_path, true);
    assert!(dir.is_valid());
    assert!(write_string(&dir, "initial"));

    // Swap `cache_dir_path` for a symlink to `external_dir` while `dir` is
    // open.
    let moved_dir = fixture.parent_dir.path().join("moved_cache");
    fs::rename(&fixture.cache_dir_path, &moved_dir).expect("move cache dir");
    symlink(fixture.external_dir.path(), &fixture.cache_dir_path).expect("create symlink");

    // Operations on the already-open handle remain bound to the original inode
    // and must not read, overwrite, or delete `external_file`.
    assert_eq!(read_file(&dir).as_deref(), Some(&b"initial"[..]));

    assert!(write_string(&dir, "updated"));
    assert_eq!(read_external(&external_file), b"external_secret");

    assert!(dir.remove_file(OsStr::new(TEST_FILE_NAME)));
    assert!(external_file.exists());
    assert!(!moved_dir.join(TEST_FILE_NAME).exists());
}

#[test]
fn read_rejects_fifo_without_blocking() {
    use std::os::unix::fs::OpenOptionsExt;

    let fixture = Fixture::new();
    let dir = LogoCacheDir::open(&fixture.cache_dir_path, true);
    assert!(dir.is_valid());

    let fifo_path = fixture.cache_dir_path.join(TEST_FILE_NAME);
    // `std` has no `mkfifo`, so the test uses the command-line tool.
    let status = Command::new("mkfifo")
        .arg("-m")
        .arg("600")
        .arg(&fifo_path)
        .status()
        .expect("run mkfifo");
    assert!(status.success());
    // A writer keeps the FIFO open, as the C++ test does.
    let _writer = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(0o4000)
        .open(&fifo_path)
        .expect("open fifo writer");

    assert!(read_file(&dir).is_none());
}
