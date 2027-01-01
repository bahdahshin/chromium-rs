// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/video_capture_buffer_handle.cc`.

/// `VideoCaptureBufferHandle`: a mapped buffer that holds captured video data.
/// `base::span` becomes a slice.
pub trait VideoCaptureBufferHandle {
    /// The size of the mapped memory, in bytes.
    fn mapped_size(&self) -> usize;
    /// The mapped data, for writing.
    fn data(&mut self) -> &mut [u8];
    /// The mapped data, for reading.
    fn const_data(&self) -> &[u8];
}

/// `NullHandle`: a handle without memory. Every accessor is an error, as in
/// the C++ code, which reaches `NOTREACHED()` for each of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NullHandle;

impl VideoCaptureBufferHandle for NullHandle {
    /// # Panics
    ///
    /// Always. A null handle has no memory to map.
    fn mapped_size(&self) -> usize {
        panic!("Unsupported operation");
    }

    /// # Panics
    ///
    /// Always. A null handle has no memory to map.
    fn data(&mut self) -> &mut [u8] {
        panic!("Unsupported operation");
    }

    /// # Panics
    ///
    /// Always. A null handle has no memory to map.
    fn const_data(&self) -> &[u8] {
        panic!("Unsupported operation");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_handle_is_default_and_copyable() {
        let handle = NullHandle;
        let copy = handle;
        assert_eq!(handle, copy);
        assert_eq!(NullHandle, NullHandle);
    }

    #[test]
    #[should_panic(expected = "Unsupported operation")]
    fn null_handle_mapped_size_panics() {
        let _ = NullHandle.mapped_size();
    }

    #[test]
    #[should_panic(expected = "Unsupported operation")]
    fn null_handle_data_panics() {
        let mut handle = NullHandle;
        let _ = handle.data();
    }

    #[test]
    #[should_panic(expected = "Unsupported operation")]
    fn null_handle_const_data_panics() {
        let _ = NullHandle.const_data();
    }
}
