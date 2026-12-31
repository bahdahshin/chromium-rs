// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/file_util/regular_archive_analysis_delegate.{h,cc}`.
//!
//! Differences from the C++:
//! - `zip::ReaderDelegate` is [`ReaderDelegate`], and `zip::FileWriterDelegate`
//!   is [`FileWriterDelegate`]. Both are in `third_party/zlib/google`, which is
//!   not in the tree. The ZIP library supplies its own writer, so the writer
//!   type is a type parameter of [`RegularArchiveAnalysisDelegate`], made from
//!   the `File` with `From<File>`.
//! - `third_party_unrar::RarReaderDelegate` and `RarWriterDelegate` are not in
//!   the tree either. They are type parameters that are made from the `File`
//!   with `From<File>`, as the C++ `make_unique<FileReader>(file)` does.
//! - `base::File` is `std::fs::File`. The C++ `ReadAtCurrentPos` makes a best
//!   effort to read all the data, and so does [`read_at_current_pos`].
//! - The C++ `int64_t` offsets are `i64`, and the C++ `-1` error results are
//!   `-1` here.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::marker::PhantomData;

use chrome_services_s1::utility::safe_browsing::archive_analysis_delegate::ArchiveAnalysisDelegate;
use chrome_services_s1::utility::safe_browsing::zip_writer_delegate::SafeBrowsingZipWriterDelegate;

/// `zip::ReaderDelegate`: the reads that the ZIP reader makes.
pub trait ReaderDelegate {
    /// `ReadBytes(data)`: the number of bytes read, or `-1` on error.
    fn read_bytes(&mut self, data: &mut [u8]) -> i64;

    /// `Seek(offset)`: returns true if the file is at `offset` now.
    fn seek(&mut self, offset: i64) -> bool;

    /// `Tell()`: the current position, or `-1` on error.
    fn tell(&mut self) -> i64;

    /// `GetLength()`: the size of the file, or `-1` on error.
    fn get_length(&mut self) -> i64;
}

/// `base::File::ReadAtCurrentPos`: reads until `data` is full or the file ends.
/// `None` on error.
fn read_at_current_pos(file: &mut File, data: &mut [u8]) -> Option<usize> {
    let mut total = 0;
    while let Some(rest) = data.get_mut(total..) {
        if rest.is_empty() {
            break;
        }
        match file.read(rest) {
            Ok(0) => break,
            Ok(count) => total += count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(total)
}

/// `FileZipReaderDelegate`: reads a ZIP archive from a file.
pub struct FileZipReaderDelegate {
    file: File,
}

impl FileZipReaderDelegate {
    /// `FileZipReaderDelegate(file)`.
    pub fn new(file: File) -> Self {
        Self { file }
    }
}

impl ReaderDelegate for FileZipReaderDelegate {
    /// `ReadBytes(data)`.
    fn read_bytes(&mut self, data: &mut [u8]) -> i64 {
        match read_at_current_pos(&mut self.file, data) {
            Some(bytes_read) => i64::try_from(bytes_read).unwrap_or(-1),
            None => -1,
        }
    }

    /// `Seek(offset)`: `base::File::Seek(FROM_BEGIN, offset) == offset`. A
    /// negative offset is an error.
    fn seek(&mut self, offset: i64) -> bool {
        let Ok(position) = u64::try_from(offset) else {
            return false;
        };
        match self.file.seek(SeekFrom::Start(position)) {
            Ok(new_position) => i64::try_from(new_position) == Ok(offset),
            Err(_) => false,
        }
    }

    /// `Tell()`: `-1` if the length is unknown, otherwise the position.
    fn tell(&mut self) -> i64 {
        if self.get_length() < 0 {
            return -1;
        }
        match self.file.stream_position() {
            Ok(position) => i64::try_from(position).unwrap_or(-1),
            Err(_) => -1,
        }
    }

    /// `GetLength()`.
    fn get_length(&mut self) -> i64 {
        match self.file.metadata() {
            Ok(metadata) => i64::try_from(metadata.len()).unwrap_or(-1),
            Err(_) => -1,
        }
    }
}

/// `zip::FileWriterDelegate`: the writer of the ZIP library, which writes the
/// extracted data to a file. Its members are the calls below.
pub trait FileWriterDelegate {
    /// `PrepareOutput()`.
    fn prepare_output(&mut self) -> bool;

    /// `WriteBytes(data)`.
    fn write_bytes(&mut self, data: &[u8]) -> bool;

    /// `file_length_`: the number of bytes written.
    fn written_length(&self) -> i64;
}

/// `ZipWriterDelegate`: a [`FileWriterDelegate`] that records whether a disk
/// error has happened.
pub struct ZipWriterDelegate<W> {
    base: W,
    has_disk_error: bool,
}

impl<W> ZipWriterDelegate<W> {
    /// `ZipWriterDelegate(file)`: `base` is the writer over the file.
    pub fn new(base: W) -> Self {
        Self {
            base,
            has_disk_error: false,
        }
    }
}

impl<W: FileWriterDelegate> FileWriterDelegate for ZipWriterDelegate<W> {
    /// `PrepareOutput()`: records a disk error if the base call fails.
    fn prepare_output(&mut self) -> bool {
        let success = self.base.prepare_output();
        self.has_disk_error |= !success;
        success
    }

    /// `WriteBytes(data)`: records a disk error if the base call fails.
    fn write_bytes(&mut self, data: &[u8]) -> bool {
        let success = self.base.write_bytes(data);
        self.has_disk_error |= !success;
        success
    }

    /// `file_length()` of `zip::FileWriterDelegate`.
    fn written_length(&self) -> i64 {
        self.base.written_length()
    }
}

impl<W: FileWriterDelegate> SafeBrowsingZipWriterDelegate for ZipWriterDelegate<W> {
    /// `has_disk_error()`.
    fn has_disk_error(&self) -> bool {
        self.has_disk_error
    }

    /// `file_length()`: the base file length.
    fn file_length(&self) -> i64 {
        self.base.written_length()
    }
}

/// `RegularArchiveAnalysisDelegate`.
///
/// `ZipWriter` is the ZIP library's writer, `RarReader` and `RarWriter` are the
/// unrar delegates. Each is made from the file with `From<File>`.
pub struct RegularArchiveAnalysisDelegate<ZipWriter, RarReader, RarWriter> {
    _types: PhantomData<(ZipWriter, RarReader, RarWriter)>,
}

impl<ZipWriter, RarReader, RarWriter>
    RegularArchiveAnalysisDelegate<ZipWriter, RarReader, RarWriter>
{
    /// `RegularArchiveAnalysisDelegate()`.
    pub fn new() -> Self {
        Self {
            _types: PhantomData,
        }
    }
}

impl<ZipWriter, RarReader, RarWriter> Default
    for RegularArchiveAnalysisDelegate<ZipWriter, RarReader, RarWriter>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<ZipWriter, RarReader, RarWriter> ArchiveAnalysisDelegate
    for RegularArchiveAnalysisDelegate<ZipWriter, RarReader, RarWriter>
where
    ZipWriter: FileWriterDelegate + From<File>,
    RarReader: From<File>,
    RarWriter: From<File>,
{
    type ZipReaderDelegate = FileZipReaderDelegate;
    type ZipWriterDelegate = ZipWriterDelegate<ZipWriter>;
    type RarReaderDelegate = RarReader;
    type RarWriterDelegate = RarWriter;

    /// `CreateZipReaderDelegate(file)`.
    fn create_zip_reader_delegate(&self, file: File) -> Box<FileZipReaderDelegate> {
        Box::new(FileZipReaderDelegate::new(file))
    }

    /// `CreateZipWriterDelegate(file)`.
    fn create_zip_writer_delegate(&self, file: File) -> Box<ZipWriterDelegate<ZipWriter>> {
        Box::new(ZipWriterDelegate::new(ZipWriter::from(file)))
    }

    /// `CreateRarReaderDelegate(file)`.
    fn create_rar_reader_delegate(&self, file: File) -> Box<RarReader> {
        Box::new(RarReader::from(file))
    }

    /// `CreateRarWriterDelegate(file)`.
    fn create_rar_writer_delegate(&self, file: File) -> Box<RarWriter> {
        Box::new(RarWriter::from(file))
    }

    /// `CreateNestedDelegate(extracted_file)`: the nested archive uses the same
    /// kind of delegate. The C++ ignores the file, and so does this.
    fn create_nested_delegate(&self, _extracted_file: File) -> Option<Box<Self>> {
        Some(Box::new(Self::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// The file that the tests read: this crate's own `Cargo.toml`, which
    /// starts with `[package]`.
    fn own_manifest() -> File {
        File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
            .expect("the crate's Cargo.toml exists")
    }

    /// A writer whose calls can be made to fail, and which counts the bytes it
    /// accepted.
    struct FakeWriter {
        prepare_ok: bool,
        write_ok: bool,
        written: Rc<Cell<i64>>,
    }

    impl FileWriterDelegate for FakeWriter {
        fn prepare_output(&mut self) -> bool {
            self.prepare_ok
        }

        fn write_bytes(&mut self, data: &[u8]) -> bool {
            if self.write_ok {
                self.written.set(self.written.get() + data.len() as i64);
            }
            self.write_ok
        }

        fn written_length(&self) -> i64 {
            self.written.get()
        }
    }

    fn fake_writer(prepare_ok: bool, write_ok: bool) -> (FakeWriter, Rc<Cell<i64>>) {
        let written = Rc::new(Cell::new(0));
        let writer = FakeWriter {
            prepare_ok,
            write_ok,
            written: Rc::clone(&written),
        };
        (writer, written)
    }

    #[test]
    fn writer_without_errors_has_no_disk_error() {
        let (fake, _) = fake_writer(true, true);
        let mut writer = ZipWriterDelegate::new(fake);
        assert!(writer.prepare_output());
        assert!(writer.write_bytes(b"abc"));
        assert!(!writer.has_disk_error());
        assert_eq!(writer.file_length(), 3);
    }

    #[test]
    fn failed_prepare_sets_disk_error() {
        let (fake, _) = fake_writer(false, true);
        let mut writer = ZipWriterDelegate::new(fake);
        assert!(!writer.prepare_output());
        assert!(writer.has_disk_error());
    }

    #[test]
    fn failed_write_sets_disk_error_and_keeps_length() {
        let (fake, _) = fake_writer(true, false);
        let mut writer = ZipWriterDelegate::new(fake);
        assert!(writer.prepare_output());
        assert!(!writer.write_bytes(b"abcd"));
        assert!(writer.has_disk_error());
        assert_eq!(writer.file_length(), 0);
    }

    #[test]
    fn disk_error_stays_set_after_a_later_success() {
        let (fake, _) = fake_writer(true, false);
        let mut writer = ZipWriterDelegate::new(fake);
        assert!(!writer.write_bytes(b"x"));
        writer.base.write_ok = true;
        assert!(writer.write_bytes(b"y"));
        assert!(writer.has_disk_error());
    }

    #[test]
    fn reader_reads_the_bytes_and_reports_length() {
        let mut reader = FileZipReaderDelegate::new(own_manifest());
        let length = reader.get_length();
        assert!(length > 9);
        let mut data = [0u8; 9];
        assert_eq!(reader.read_bytes(&mut data), 9);
        assert_eq!(&data, b"[package]");
        assert_eq!(reader.tell(), 9);
    }

    #[test]
    fn reader_seek_moves_the_position() {
        let mut reader = FileZipReaderDelegate::new(own_manifest());
        assert!(reader.seek(5));
        assert_eq!(reader.tell(), 5);
        let mut data = [0u8; 3];
        assert_eq!(reader.read_bytes(&mut data), 3);
        assert_eq!(&data, b"age");
        assert!(reader.seek(0));
        assert_eq!(reader.tell(), 0);
    }

    #[test]
    fn reader_rejects_negative_seek() {
        let mut reader = FileZipReaderDelegate::new(own_manifest());
        assert!(!reader.seek(-1));
    }

    #[test]
    fn reader_reads_zero_bytes_at_the_end() {
        let mut reader = FileZipReaderDelegate::new(own_manifest());
        let length = reader.get_length();
        assert!(reader.seek(length));
        assert_eq!(reader.tell(), length);
        let mut data = [0u8; 4];
        assert_eq!(reader.read_bytes(&mut data), 0);
    }

    #[test]
    fn reader_reads_the_whole_file() {
        let mut reader = FileZipReaderDelegate::new(own_manifest());
        let length = reader.get_length();
        let mut data = vec![0u8; usize::try_from(length).unwrap_or(0)];
        assert_eq!(reader.read_bytes(&mut data), length);
        assert_eq!(data.get(..9), Some(&b"[package]"[..]));
    }
}
