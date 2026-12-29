// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/on_device_model_update_listener.h` and
//! `.cc`.
//!
//! The listener holds the file name of the on-device head model, which is found
//! in the model directory that the component updater reports. The C++ singleton
//! is a `base::NoDestructor` with a thread checker. Here it is one instance per
//! thread, in a `thread_local`, which is reached through
//! [`OnDeviceModelUpdateListener::with_instance`]. `GetInstance()` cannot return
//! a reference that outlives the call.
//!
//! The C++ code lists the directory on the thread pool and sets the file name in
//! a reply, which runs later on the main thread. chromium-base has no thread
//! pool, so the directory is read at once, and the file name is set before
//! [`OnDeviceModelUpdateListener::on_head_model_update`] returns.
//!
//! The file name is kept as bytes, as `std::string` holds it in C++: a name that
//! is not UTF-8 is kept as it is.

use std::cell::RefCell;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// The suffix of the file name of the head model.
const HEAD_MODEL_FILENAME_SUFFIX: &[u8] = b"_index.bin";

thread_local! {
    static INSTANCE: RefCell<OnDeviceModelUpdateListener> =
        RefCell::new(OnDeviceModelUpdateListener::default());
}

/// `OnDeviceModelUpdateListener`: holds the filename of the on-device head model.
#[derive(Debug, Default)]
pub struct OnDeviceModelUpdateListener {
    /// The directory where the on device head model resides.
    head_model_dir: PathBuf,
    /// The filename of the head model.
    head_model_filename: Vec<u8>,
}

/// `GetModelFilenameFromDirectory`: returns the path of the first file in
/// `model_dir` whose name ends with `_index.bin`, or an empty path if there is
/// none, or if the directory cannot be read. The file is not searched for in
/// sub-directories.
fn get_model_filename_from_directory(model_dir: &Path) -> Vec<u8> {
    let Ok(entries) = std::fs::read_dir(model_dir) else {
        return Vec::new();
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.as_bytes().ends_with(HEAD_MODEL_FILENAME_SUFFIX) {
            continue;
        }
        if !entry.path().is_file() {
            continue;
        }
        return model_dir.join(name).as_os_str().as_bytes().to_vec();
    }
    Vec::new()
}

impl OnDeviceModelUpdateListener {
    /// Runs `f` on the listener of the current thread.
    pub fn with_instance<R>(f: impl FnOnce(&mut OnDeviceModelUpdateListener) -> R) -> R {
        INSTANCE.with(|listener| f(&mut listener.borrow_mut()))
    }

    /// Called by the component updater when the head model update is completed.
    /// If the directory is new and not empty, its model file name is found and
    /// kept.
    pub fn on_head_model_update(&mut self, model_dir: &Path) {
        // `FilePath` compares the text of the path. `Path` equality ignores a
        // trailing separator and `.` components, so compare the text here.
        if !model_dir.as_os_str().is_empty()
            && model_dir.as_os_str() != self.head_model_dir.as_os_str()
        {
            self.head_model_dir = model_dir.to_path_buf();
            let filename = get_model_filename_from_directory(model_dir);
            if !filename.is_empty() {
                self.head_model_filename = filename;
            }
        }
    }

    /// The filename of the head model, as bytes.
    pub fn head_model_filename(&self) -> &[u8] {
        &self.head_model_filename
    }

    /// `ResetListenerForTest`: clears the directory and the file name.
    #[cfg(test)]
    pub(crate) fn reset_listener_for_test(&mut self) {
        self.head_model_dir.clear();
        self.head_model_filename.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory under the system temporary directory, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "components-signin-s4-{name}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("a temporary directory");
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The C++ test reads a model from `components/test/data/omnibox`, which is
    /// not in the source tree. This test writes the same kind of file into a
    /// temporary directory instead.
    #[test]
    fn on_head_model_update() {
        let dir = TempDir::new("head-model");
        let file = dir.0.join("on_device_head_test_model_index.bin");
        std::fs::write(&file, b"model").expect("a model file");
        // A file that does not end with the suffix is not a head model.
        std::fs::write(dir.0.join("other.bin"), b"other").expect("another file");

        OnDeviceModelUpdateListener::with_instance(|listener| {
            listener.reset_listener_for_test();
            listener.on_head_model_update(&dir.0);
            let name = listener.head_model_filename();
            assert!(name.ends_with(b"on_device_head_test_model_index.bin"));
            listener.reset_listener_for_test();
            assert!(listener.head_model_filename().is_empty());
        });
    }

    /// `FilePath` compares the text of the path, so a directory written with a
    /// trailing separator is a new directory: it is read again.
    #[test]
    fn directory_with_trailing_separator_is_read_again() {
        let dir = TempDir::new("trailing-separator");
        std::fs::write(dir.0.join("first_index.bin"), b"model").expect("a model file");
        OnDeviceModelUpdateListener::with_instance(|listener| {
            listener.reset_listener_for_test();
            listener.on_head_model_update(&dir.0);
            assert!(listener.head_model_filename().ends_with(b"first_index.bin"));
            std::fs::remove_file(dir.0.join("first_index.bin")).expect("removed");
            std::fs::write(dir.0.join("second_index.bin"), b"model").expect("a model file");
            let with_separator = format!("{}/", dir.0.display());
            listener.on_head_model_update(Path::new(&with_separator));
            assert!(listener
                .head_model_filename()
                .ends_with(b"second_index.bin"));
            listener.reset_listener_for_test();
        });
    }

    #[test]
    fn empty_or_unreadable_directory_keeps_name() {
        OnDeviceModelUpdateListener::with_instance(|listener| {
            listener.reset_listener_for_test();
            listener.on_head_model_update(Path::new(""));
            assert!(listener.head_model_filename().is_empty());
            listener.on_head_model_update(Path::new("/nonexistent-components-signin-s4"));
            assert!(listener.head_model_filename().is_empty());
        });
    }
}
