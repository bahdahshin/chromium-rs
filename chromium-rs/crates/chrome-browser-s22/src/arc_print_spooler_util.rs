// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/print_spooler/arc_print_spooler_util.{h,cc}`.
//!
//! Utilities for the ARC print spooler: saving a print document that ARC
//! sends, and deleting one.
//!
//! The C++ functions log their errors. Logging is not ported, so the errors
//! are only returned as an empty path or ignored.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use chromeos_ash_s3::mojo_core::public::cpp::platform::platform_handle::PlatformHandle;
use chromium_base::token::{SystemRandom, UnguessableToken};

/// The size of the buffer that copies the document: `char buf[4096]`.
const K_COPY_BUFFER_SIZE: usize = 4096;

/// The name of a new temporary file: `base::CreateTemporaryFile`, with a random
/// part that cannot be guessed. The file is created exclusively, and it is
/// readable and writable by its owner only, as `mkstemp` makes it.
fn create_temporary_file() -> std::io::Result<(File, PathBuf)> {
    let dir = std::env::temp_dir();
    let mut last_error = std::io::Error::from(ErrorKind::AlreadyExists);
    for _ in 0..100 {
        let token = UnguessableToken::create(&SystemRandom);
        let candidate = dir.join(format!(".arc_print_spooler.{token}.tmp"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        match options.open(&candidate) {
            Ok(file) => return Ok((file, candidate)),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// `base::DeleteFile`: deletes a file, or an empty directory. It does not follow
/// a symbolic link, which it deletes itself.
fn delete_file(file_path: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(file_path)?;
    if metadata.is_dir() {
        std::fs::remove_dir(file_path)
    } else {
        std::fs::remove_file(file_path)
    }
}

/// Deletes a print document. The error is not reported, since logging is not
/// ported.
pub fn delete_print_document(file_path: &Path) {
    let _ = delete_file(file_path);
}

/// Copies the document behind `scoped_handle` to a new temporary file, and
/// returns its absolute path. An empty path means that the copy failed: the
/// handle is not valid, the source cannot be read, or the file cannot be
/// written.
pub fn save_print_document(scoped_handle: PlatformHandle) -> PathBuf {
    match copy_print_document(scoped_handle) {
        Some(temp_path) => std::fs::canonicalize(&temp_path).unwrap_or_default(),
        None => PathBuf::new(),
    }
}

/// The copy of `save_print_document`. Returns the path of the temporary file,
/// which is not absolute yet, or `None` on an error.
fn copy_print_document(mut scoped_handle: PlatformHandle) -> Option<PathBuf> {
    if !scoped_handle.is_valid_platform_file() {
        return None;
    }
    let mut src_file = File::from(scoped_handle.take_platform_file()?);

    let (mut temp, temp_path) = create_temporary_file().ok()?;
    let mut buffer = [0u8; K_COPY_BUFFER_SIZE];
    loop {
        let bytes_read = match src_file.read(&mut buffer) {
            Ok(bytes_read) => bytes_read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        if bytes_read == 0 {
            break;
        }
        // `WriteAtCurrentPosAndCheck`: all of the bytes are written, or none is
        // reported as written.
        temp.write_all(&buffer[..bytes_read]).ok()?;
    }
    Some(temp_path)
}
