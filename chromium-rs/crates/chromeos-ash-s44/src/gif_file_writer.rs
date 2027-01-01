// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/recording/gif_file_writer.{h,cc}`.
//!
//! The file is a `std::fs::File` instead of a `base::File`: the C++ class opens
//! it with `FLAG_CREATE_ALWAYS | FLAG_WRITE` and checks every write. An open
//! that failed is kept as `None`, and each write then reports an IO error, as
//! an invalid `base::File` does. The disk space and DriveFS quota checks are
//! done by [`RecordingFileIoHelper`] from `chromeos-ash-s41`, and the status
//! values are the generic `S`, as in that helper.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::rc::{Rc, Weak};

use chromeos_ash_s41::recording_file_io_helper::{
    DriveFsQuotaDelegate, FreeDiskSpace, RecordingFileIoDelegate, RecordingFileIoHelper,
    RecordingStatusCodes,
};

/// The values of `recording::mojom::RecordingStatus` that this file uses, in
/// addition to those of [`RecordingStatusCodes`].
pub trait GifFileStatusCodes: RecordingStatusCodes {
    /// `kIoError`.
    const IO_ERROR: Self;
}

/// `recording::GifFileWriter`: writes the output of the GIF encoder to a file.
pub struct GifFileWriter<S: GifFileStatusCodes> {
    /// The file created at the path given to [`GifFileWriter::new`]. `None` when
    /// the file could not be created, so that each write reports an IO error.
    gif_file: Option<File>,
    /// Calculates the remaining disk space (for a local file), or the remaining
    /// quota (for a file on DriveFS).
    file_io_helper: RecordingFileIoHelper<S>,
}

impl<S: GifFileStatusCodes> GifFileWriter<S> {
    /// `GifFileWriter(drive_fs_quota_delegate, gif_file_path, file_io_helper_delegate)`.
    pub fn new(
        drive_fs_quota_delegate: Option<Rc<dyn DriveFsQuotaDelegate>>,
        gif_file_path: &Path,
        free_disk_space: Rc<dyn FreeDiskSpace>,
        file_io_helper_delegate: Weak<dyn RecordingFileIoDelegate<S>>,
    ) -> Self {
        let gif_file = File::create(gif_file_path).ok();
        let file_io_helper = RecordingFileIoHelper::new(
            gif_file_path.to_path_buf(),
            drive_fs_quota_delegate,
            free_disk_space,
            file_io_helper_delegate,
        );
        Self {
            gif_file,
            file_io_helper,
        }
    }

    /// `WriteByte(byte)`: writes the given byte to the file.
    pub fn write_byte(&mut self, byte: u8) {
        self.write_bytes_and_check(&[byte]);
    }

    /// `WriteBuffer(buffer)`: writes the contents of `buffer` to the file.
    pub fn write_buffer(&mut self, buffer: &[u8]) {
        self.write_bytes_and_check(buffer);
    }

    /// `WriteString(string)`: writes the bytes of `string` to the file.
    pub fn write_string(&mut self, string: &str) {
        self.write_bytes_and_check(string.as_bytes());
    }

    /// `WriteShort(value)`: writes the 16-bit `value` in little endian order, the
    /// least significant byte first.
    pub fn write_short(&mut self, value: u16) {
        self.write_byte((value & 0xFF) as u8);
        self.write_byte(((value >> 8) & 0xFF) as u8);
    }

    /// `FlushFile()`: flushes the contents of the file to the underlying storage.
    /// Errors are ignored, as the C++ return value is.
    pub fn flush_file(&mut self) {
        if let Some(file) = self.gif_file.as_mut() {
            let _ = file.flush();
        }
    }

    /// `WriteBytesAndCheck(data)`: writes `data` and checks for IO errors and for
    /// disk space or DriveFS quota issues.
    fn write_bytes_and_check(&mut self, data: &[u8]) {
        let written = self
            .gif_file
            .as_mut()
            .is_some_and(|file| file.write_all(data).is_ok());
        if !written {
            if let Some(delegate) = self.file_io_helper.delegate().upgrade() {
                delegate.notify_failure(S::IO_ERROR);
            }
            return;
        }
        self.file_io_helper
            .on_bytes_written(i64::try_from(data.len()).unwrap_or(i64::MAX));
    }
}
