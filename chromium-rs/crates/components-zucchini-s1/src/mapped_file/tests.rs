// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/zucchini/mapped_file_unittest.cc`.

use std::fs::{File, OpenOptions};
use std::path::PathBuf;

use super::MappedFileWriter;

// A fresh directory for one test, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "zucchini-mapped-file-{}-{}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// Creates `path` the way the C++ test does: create always, read and write.
fn create_always(path: &std::path::Path) -> File {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .expect("create file")
}

#[test]
fn keep() {
    let dir = TempDir::new("keep");
    let file_path = dir.0.join("test-file");
    assert!(!file_path.exists());
    {
        let file = create_always(&file_path);
        let mut file_writer = MappedFileWriter::new(&file_path, Some(file), 10);
        assert!(!file_writer.has_error());
        assert!(file_writer.keep());
        assert!(!file_writer.has_error());
        assert!(file_writer.error().is_empty());
    }
    assert!(file_path.exists());
}

#[test]
fn delete_on_close() {
    let dir = TempDir::new("delete");
    let file_path = dir.0.join("test-file");
    assert!(!file_path.exists());
    {
        let file = create_always(&file_path);
        let file_writer = MappedFileWriter::new(&file_path, Some(file), 10);
        assert!(!file_writer.has_error());
        assert!(file_writer.error().is_empty());
    }
    assert!(!file_path.exists());
}
