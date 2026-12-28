// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/telemetry_extension/diagnostics/mojo_utils.{h,cc}`.

use chromeos_ash_s3::mojo_core::public::cpp::platform::platform_handle::PlatformHandle;
use std::io::{Read, Seek, SeekFrom};

/// `ash::converters::diagnostics::MojoUtils::GetStringFromMojoHandle`.
///
/// Reads the whole file behind `handle`, which is the buffer in shared memory
/// that the C++ maps read-only. The result is the bytes of the buffer, which
/// need not be UTF-8, so it is a `Vec<u8>`. It is empty if the handle is not
/// valid, is not a file descriptor, or if the buffer is empty or cannot be read.
///
/// The read is from offset zero, as the C++ mapping is. The length comes from
/// the file itself, but the buffer grows only as data is read, so a file that
/// reports a large length does not reserve memory for it.
pub fn get_string_from_mojo_handle(mut handle: PlatformHandle) -> Vec<u8> {
    if !handle.is_valid() {
        return Vec::new();
    }
    let Some(fd) = handle.take_fd() else {
        return Vec::new();
    };
    let mut file = std::fs::File::from(fd);
    let file_size = match file.metadata() {
        Ok(metadata) => metadata.len(),
        Err(_) => 0,
    };
    if file_size == 0 {
        return Vec::new();
    }
    if file.seek(SeekFrom::Start(0)).is_err() {
        return Vec::new();
    }
    let mut data = Vec::new();
    match (&mut file).take(file_size).read_to_end(&mut data) {
        Ok(_) if data.len() as u64 == file_size => data,
        _ => Vec::new(),
    }
}
