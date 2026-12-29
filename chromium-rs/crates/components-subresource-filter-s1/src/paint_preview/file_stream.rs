// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/common/file_stream.h` and `.cc`.
//!
//! Skia's `SkWStream` and `SkStream` are not ported, so the two traits below have
//! the methods that `FileWStream` and `FileRStream` implement. The C++
//! `SkStream::read(nullptr, size)` skips `size` bytes, which is [`SkStream::skip`]
//! here. `base::File` is a `std::fs::File`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};

/// `SkWStream`, the methods of it that the file stream implements.
pub trait SkWStream {
    /// Writes `buffer`. Returns false on an error.
    fn write(&mut self, buffer: &[u8]) -> bool;
    /// Flushes the written data.
    fn flush(&mut self);
    /// The number of bytes that were asked to be written.
    fn bytes_written(&self) -> usize;
}

/// `SkStream`, the methods of it that the file stream implements.
pub trait SkStream {
    /// Reads up to `buffer.len()` bytes. Returns the number read.
    fn read(&mut self, buffer: &mut [u8]) -> usize;
    /// Skips `size` bytes. Returns the number skipped.
    fn skip(&mut self, size: usize) -> usize;
    /// Whether all the data has been read.
    fn is_at_end(&self) -> bool;
    /// Whether the length is known.
    fn has_length(&self) -> bool;
    /// The length in bytes.
    fn get_length(&self) -> usize;
}

/// `base::File::WriteAtCurrentPos`: writes all of `buffer` unless an error comes
/// first. A write is retried when it is interrupted. Returns the number of bytes
/// written, or `None` when an error came before any byte was written. Like the
/// C++, it makes one write call even for an empty buffer.
fn write_at_current_pos(file: &mut File, buffer: &[u8]) -> Option<usize> {
    let mut data = buffer;
    let mut written = 0usize;
    loop {
        match file.write(data) {
            Ok(0) => return Some(written),
            Ok(count) => {
                written += count;
                data = data.get(count..).unwrap_or_default();
                if data.is_empty() {
                    return Some(written);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return if written > 0 { Some(written) } else { None },
        }
    }
}

/// `base::File::ReadAtCurrentPos`: reads until `buffer` is full or the end of
/// the file. A read is retried when it is interrupted. Returns the number of
/// bytes read, or `None` when an error came before any byte was read.
fn read_at_current_pos(file: &mut File, buffer: &mut [u8]) -> Option<usize> {
    let mut data = buffer;
    let mut read = 0usize;
    loop {
        match file.read(data) {
            Ok(0) => return Some(read),
            Ok(count) => {
                read += count;
                data = data.get_mut(count..).unwrap_or_default();
                if data.is_empty() {
                    return Some(read);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return if read > 0 { Some(read) } else { None },
        }
    }
}

/// `ShouldWrite`: whether `added_size` more bytes fit in `max_size`, without
/// overflowing.
fn should_write(current_size: usize, max_size: usize, added_size: usize) -> bool {
    // If `current_size` + `added_size` overflow, do not write.
    if usize::MAX - current_size < added_size {
        return false;
    }
    max_size >= current_size + added_size
}

/// A [`SkWStream`] backed by a file.
#[derive(Debug)]
pub struct FileWStream {
    file: File,
    /// 0 means unlimited size.
    max_size: usize,
    actual_bytes: usize,
    /// The count that [`SkWStream::bytes_written`] reports, see there.
    reported_bytes_written: usize,
    has_write_failed: bool,
}

impl FileWStream {
    /// The file must support writing.
    pub fn new(file: File) -> Self {
        Self::with_max_size(file, 0)
    }

    /// Like [`Self::new`], with at most `max_size` bytes written. 0 means no
    /// limit.
    pub fn with_max_size(file: File, max_size: usize) -> Self {
        Self {
            file,
            max_size,
            actual_bytes: 0,
            reported_bytes_written: 0,
            has_write_failed: false,
        }
    }

    /// Writes `size` bytes, where `buffer` holds them. Called with
    /// `buffer.len() == size` by [`SkWStream::write`]. The size is separate so
    /// that a test can give a size that is larger than the buffer, as the
    /// overflow test in C++ does.
    fn write_sized(&mut self, buffer: &[u8], size: usize) -> bool {
        self.reported_bytes_written = self.reported_bytes_written.wrapping_add(size);
        if self.has_write_failed {
            return false;
        }
        if self.max_size != 0 && !should_write(self.actual_bytes, self.max_size, size) {
            self.has_write_failed = true;
            return false;
        }
        let written = match write_at_current_pos(&mut self.file, buffer) {
            Some(written) => written,
            None => {
                self.has_write_failed = true;
                return false;
            }
        };
        self.actual_bytes += written;
        if written != size {
            self.has_write_failed = true;
            return false;
        }
        true
    }

    /// Closes the file. This also happens when the stream is dropped.
    pub fn close(self) {
        drop(self);
    }

    /// Whether a write failed.
    pub fn did_write_fail(&self) -> bool {
        self.has_write_failed
    }

    /// The number of bytes that were actually written.
    pub fn actual_bytes_written(&self) -> usize {
        self.actual_bytes
    }
}

impl SkWStream for FileWStream {
    /// Returns `reported_bytes_written` as the count, see the field. Skia requires
    /// that serialization succeeds, so the count keeps growing after a failure.
    /// That avoids crashes when the disk is full, and caps the size of a picture.
    fn write(&mut self, buffer: &[u8]) -> bool {
        let size = buffer.len();
        self.write_sized(buffer, size)
    }

    fn flush(&mut self) {
        // `base::File::Flush` is a no-op for a file that is not valid.
        let _ = self.file.flush();
    }

    fn bytes_written(&self) -> usize {
        self.reported_bytes_written
    }
}

/// A [`SkStream`] backed by a file. The length is taken when the stream is made,
/// since the file must not change while it is read.
#[derive(Debug)]
pub struct FileRStream {
    file: File,
    length: usize,
    bytes_read: usize,
}

impl FileRStream {
    /// The file must support reading, and must not change while it is read.
    pub fn new(file: File) -> Self {
        // `GetLength` gives -1 when it fails, which is the largest size.
        let length = match file.metadata() {
            Ok(metadata) => usize::try_from(metadata.len()).unwrap_or(usize::MAX),
            Err(_) => usize::MAX,
        };
        Self {
            file,
            length,
            bytes_read: 0,
        }
    }

    /// The length that was taken when the stream was made.
    pub fn length(&self) -> usize {
        self.length
    }
}

impl SkStream for FileRStream {
    fn read(&mut self, buffer: &mut [u8]) -> usize {
        let num_bytes = match read_at_current_pos(&mut self.file, buffer) {
            Some(num_bytes) => num_bytes,
            None => return 0,
        };
        self.bytes_read += num_bytes;
        num_bytes
    }

    fn skip(&mut self, size: usize) -> usize {
        let Ok(origin) = self.file.stream_position() else {
            return 0;
        };
        // The C++ converts `size` to a signed offset, so a huge size moves back.
        let Ok(end) = self.file.seek(SeekFrom::Current(size as i64)) else {
            return 0;
        };
        if end < origin {
            return 0;
        }
        let num_bytes = usize::try_from(end - origin).unwrap_or(usize::MAX);
        self.bytes_read += num_bytes;
        num_bytes
    }

    fn is_at_end(&self) -> bool {
        self.bytes_read == self.length
    }

    fn has_length(&self) -> bool {
        true
    }

    fn get_length(&self) -> usize {
        self.length
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A fresh directory for one test. It is removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "paint-preview-file-stream-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap_or_else(|error| panic!("{error}"));
            Self(path)
        }

        fn file_path(&self) -> PathBuf {
            self.0.join("test_file")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn create_always(path: &PathBuf) -> File {
        File::options()
            .create(true)
            .truncate(true)
            .write(true)
            .open(path)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn read_only(path: &PathBuf) -> File {
        File::open(path).unwrap_or_else(|error| panic!("{error}"))
    }

    const TEST_DATA: [u8; 8] = [0, 1, 2, 3, 4, 5, 8, 9];

    // Test reading and writing from a file.
    #[test]
    fn write_read_round_trip() {
        let dir = TempDir::new("round-trip");
        let path = dir.file_path();
        let mut wstream = FileWStream::new(create_always(&path));
        assert!(wstream.write(&TEST_DATA));
        wstream.flush();
        assert_eq!(wstream.bytes_written(), TEST_DATA.len());
        assert_eq!(wstream.actual_bytes_written(), TEST_DATA.len());
        assert!(!wstream.did_write_fail());
        wstream.close();

        let mut rstream = FileRStream::new(read_only(&path));
        assert!(!rstream.is_at_end());
        let mut read_data = [0xFFu8; 8];
        assert_eq!(rstream.read(&mut read_data), read_data.len());
        assert_eq!(TEST_DATA, read_data);
        assert!(rstream.is_at_end());
    }

    // Test writing failure.
    #[test]
    fn test_write_fail() {
        let dir = TempDir::new("write-fail");
        let path = dir.file_path();
        // Open always, for reading only, as the C++ test does.
        drop(
            File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&path),
        );
        let bad_write_file = File::open(&path).unwrap_or_else(|error| panic!("{error}"));
        let mut wstream = FileWStream::new(bad_write_file);
        assert!(!wstream.write(&TEST_DATA));
        assert_eq!(wstream.bytes_written(), TEST_DATA.len());
        assert_eq!(wstream.actual_bytes_written(), 0);
        assert!(wstream.did_write_fail());
    }

    // Test writing beyond max.
    #[test]
    fn test_write_fail_capped() {
        let dir = TempDir::new("capped");
        let path = dir.file_path();
        let mut wstream = FileWStream::with_max_size(create_always(&path), TEST_DATA.len());
        assert!(wstream.write(&TEST_DATA));
        assert!(!wstream.did_write_fail());
        assert_eq!(wstream.bytes_written(), TEST_DATA.len());
        assert_eq!(wstream.actual_bytes_written(), TEST_DATA.len());
        assert!(!wstream.write(&TEST_DATA));
        assert_eq!(wstream.bytes_written(), TEST_DATA.len() * 2);
        assert_eq!(wstream.actual_bytes_written(), TEST_DATA.len());
        assert!(wstream.did_write_fail());
    }

    // Test writing beyond max on first write.
    #[test]
    fn test_write_fail_capped_first_write() {
        let dir = TempDir::new("capped-first");
        let path = dir.file_path();
        let mut wstream = FileWStream::with_max_size(create_always(&path), 4);
        assert!(!wstream.write(&TEST_DATA));
        assert!(wstream.did_write_fail());
    }

    // Test writing beyond max (with overflow).
    #[test]
    fn test_write_fail_overflow() {
        let dir = TempDir::new("overflow");
        let path = dir.file_path();
        let mut wstream = FileWStream::with_max_size(create_always(&path), usize::MAX);
        assert!(wstream.write(&TEST_DATA));
        assert!(!wstream.did_write_fail());
        // A size of usize::MAX cannot be added to the 8 bytes written.
        assert!(!wstream.write_sized(&TEST_DATA, usize::MAX));
        assert!(wstream.did_write_fail());
    }

    // Test reading to skip.
    #[test]
    fn test_skip() {
        let dir = TempDir::new("skip");
        let path = dir.file_path();
        let mut wstream = FileWStream::new(create_always(&path));
        // Write half the data.
        assert!(wstream.write(&TEST_DATA[..4]));
        assert_eq!(wstream.bytes_written(), 4);
        assert!(wstream.write(&TEST_DATA[4..]));
        assert_eq!(wstream.bytes_written(), TEST_DATA.len());
        wstream.close();

        let mut rstream = FileRStream::new(read_only(&path));
        assert!(!rstream.is_at_end());
        assert_eq!(rstream.skip(TEST_DATA.len()), TEST_DATA.len());
        assert!(rstream.is_at_end());
    }

    // Test read and skip.
    #[test]
    fn test_read_and_skip() {
        let dir = TempDir::new("read-skip");
        let path = dir.file_path();
        let mut wstream = FileWStream::new(create_always(&path));
        assert!(wstream.write(&TEST_DATA));
        wstream.close();

        const SKIP_BYTES: usize = 3;
        let mut rstream = FileRStream::new(read_only(&path));
        assert!(!rstream.is_at_end());
        assert_eq!(rstream.skip(SKIP_BYTES), SKIP_BYTES);
        assert!(!rstream.is_at_end());
        assert_eq!(rstream.skip(SKIP_BYTES), SKIP_BYTES);
        assert!(!rstream.is_at_end());
        let read_len = TEST_DATA.len() - SKIP_BYTES * 2;
        let mut read_data = vec![0xFFu8; read_len];
        assert_eq!(rstream.read(&mut read_data), read_len);
        assert_eq!(&TEST_DATA[SKIP_BYTES * 2..], read_data.as_slice());
        assert!(rstream.is_at_end());
    }

    // Test reading failure.
    #[test]
    fn test_read_fail() {
        let dir = TempDir::new("read-fail");
        let path = dir.file_path();
        let mut wstream = FileWStream::new(create_always(&path));
        assert!(wstream.write(&TEST_DATA));
        wstream.close();

        let write_only = File::options()
            .write(true)
            .open(&path)
            .unwrap_or_else(|error| panic!("{error}"));
        let mut rstream = FileRStream::new(write_only);
        assert!(!rstream.is_at_end());
        let mut read_data = [0xFFu8; 8];
        assert_eq!(rstream.read(&mut read_data), 0);
        assert_eq!([0xFFu8; 8], read_data);
    }

    // `ReadAtCurrentPos` makes a best effort: it reads until the buffer is full
    // or the file ends, so a buffer larger than the file gives the file's bytes.
    #[test]
    fn read_is_best_effort_until_end_of_file() {
        let dir = TempDir::new("best-effort-read");
        let path = dir.file_path();
        let mut wstream = FileWStream::new(create_always(&path));
        assert!(wstream.write(&TEST_DATA));
        wstream.close();
        let mut rstream = FileRStream::new(read_only(&path));
        let mut read_data = [0xFFu8; 16];
        assert_eq!(rstream.read(&mut read_data), TEST_DATA.len());
        assert_eq!(TEST_DATA, read_data[..TEST_DATA.len()]);
        assert!(rstream.is_at_end());
        // At the end of the file, nothing is read.
        assert_eq!(rstream.read(&mut read_data), 0);
    }

    // `WriteAtCurrentPos` makes a best effort: a large buffer is written in full.
    #[test]
    fn write_is_best_effort_for_large_buffers() {
        let dir = TempDir::new("best-effort-write");
        let path = dir.file_path();
        let data = vec![7u8; 1 << 20];
        let mut wstream = FileWStream::new(create_always(&path));
        assert!(wstream.write(&data));
        assert_eq!(wstream.actual_bytes_written(), data.len());
        assert!(!wstream.did_write_fail());
    }
}
