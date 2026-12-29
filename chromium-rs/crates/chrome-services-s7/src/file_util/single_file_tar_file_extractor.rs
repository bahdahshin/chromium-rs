// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/file_util/single_file_tar_file_extractor.{h,cc}`.
//!
//! Differences from the C++:
//! - `base::File` is the [`ExtractorFile`] trait. [`StdFile`] adapts a
//!   `std::fs::File`. An invalid file is `StdFile(None)`.
//! - The mojo `SingleFileExtractor` interface is not implemented here. The
//!   mojo layer calls [`SingleFileTarFileExtractor::extract`] with the files it
//!   has, and its callback is the `ExtractCallback`.
//! - The C++ calls `callback` on the sequence of the mojo pipe. Here the
//!   callback runs before `extract` returns.
//! - `mojo::Remote<SingleFileExtractorListener>` is a boxed trait object.

use std::io::{Read, Write};

use chrome_services_s6::single_file_tar_reader::SingleFileTarReader;
use chromium_mojom::chrome::services::file_util::public::mojom::constants::ExtractionResult;
use chromium_mojom::chrome::services::file_util::public::mojom::single_file_extractor::SingleFileExtractorListener;

/// `kTarBufferSize`.
const TAR_BUFFER_SIZE: usize = 8192;

/// The file operations that the extraction makes: `base::File`.
pub trait ExtractorFile {
    /// `IsValid()`.
    fn is_valid(&self) -> bool;

    /// `ReadAtCurrentPos(buffer)`: the number of bytes read, or `None` on error.
    fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize>;

    /// `WriteAtCurrentPosAndCheck(data)`: writes all of `data`. Returns `false`
    /// if it could not all be written.
    fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool;

    /// `Close()`.
    fn close(&mut self);
}

/// A `std::fs::File` that may be invalid. `StdFile(None)` is an invalid
/// `base::File`.
#[derive(Debug, Default)]
pub struct StdFile(pub Option<std::fs::File>);

impl ExtractorFile for StdFile {
    fn is_valid(&self) -> bool {
        self.0.is_some()
    }

    fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize> {
        self.0.as_mut()?.read(buffer).ok()
    }

    fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool {
        match self.0.as_mut() {
            Some(file) => file.write_all(data).is_ok(),
            None => false,
        }
    }

    fn close(&mut self) {
        self.0 = None;
    }
}

/// `TarExtractorInner::ReadTarFile()`: reads up to `kTarBufferSize` bytes. An
/// empty vector means the end of the file, or an error.
fn read_tar_file(src_file: &mut dyn ExtractorFile) -> Vec<u8> {
    let mut tar_buffer = vec![0u8; TAR_BUFFER_SIZE];
    match src_file.read_at_current_pos(&mut tar_buffer) {
        Some(bytes_read) if bytes_read > 0 => {
            tar_buffer.truncate(bytes_read);
            tar_buffer
        }
        _ => Vec::new(),
    }
}

/// `TarExtractorInner::Extract()`: the loop over the archive's chunks.
fn extract_inner(
    src_file: &mut dyn ExtractorFile,
    dst_file: &mut dyn ExtractorFile,
    listener: &dyn SingleFileExtractorListener,
) -> ExtractionResult {
    let mut tar_reader = SingleFileTarReader::new();
    loop {
        let tar_buffer = read_tar_file(src_file);
        if tar_buffer.is_empty() {
            return ExtractionResult::kGenericError;
        }

        let mut output_file_content: &[u8] = &[];
        if !tar_reader.extract_chunk(&tar_buffer, &mut output_file_content) {
            return ExtractionResult::kInvalidSrcFile;
        }

        if !dst_file.write_at_current_pos_and_check(output_file_content) {
            return ExtractionResult::kDstFileError;
        }
        if tar_reader.is_complete() {
            return ExtractionResult::kSuccess;
        }
        // The size is known once the header has been read, and the header is read
        // before any output is written.
        let total = tar_reader
            .tar_content_size()
            .expect("tar_content_size is set after a successful extract_chunk");
        listener.on_progress(total, tar_reader.bytes_processed());
    }
}

/// `SingleFileTarFileExtractor`.
#[derive(Debug, Default)]
pub struct SingleFileTarFileExtractor;

impl SingleFileTarFileExtractor {
    /// `SingleFileTarFileExtractor()`.
    pub fn new() -> Self {
        Self
    }

    /// `Extract(src_file, dst_file, listener, callback)`.
    ///
    /// The callback gets `kGenericError` at once if either file is invalid.
    /// Otherwise the files are closed before the callback runs, so the extracted
    /// data has been flushed.
    pub fn extract(
        &self,
        mut src_file: impl ExtractorFile,
        mut dst_file: impl ExtractorFile,
        listener: Box<dyn SingleFileExtractorListener>,
        callback: Box<dyn FnOnce(ExtractionResult)>,
    ) {
        if !src_file.is_valid() || !dst_file.is_valid() {
            callback(ExtractionResult::kGenericError);
            return;
        }
        let result = extract_inner(&mut src_file, &mut dst_file, listener.as_ref());
        // Close the files before the callback, as the C++ does.
        src_file.close();
        dst_file.close();
        callback(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// The test data of the C++ test is not in the source tree. These tests build
    /// the archives in memory, with the same contents the C++ test files have.
    const HEADER_SIZE: usize = 512;

    /// A tar archive with one regular file. The size field is the octal `size`.
    /// The checksum is not written, because the reader does not check it.
    fn tar_with_file(content: &[u8]) -> Vec<u8> {
        let mut header = vec![0u8; HEADER_SIZE];
        header[..4].copy_from_slice(b"file");
        let size_field = format!("{:011o}\0", content.len());
        header[124..136].copy_from_slice(size_field.as_bytes());
        header[156] = b'0';
        let mut archive = header;
        archive.extend_from_slice(content);
        // Pad the content to a whole block, then add two zero blocks.
        let padding = (HEADER_SIZE - content.len() % HEADER_SIZE) % HEADER_SIZE;
        archive.extend(std::iter::repeat_n(0u8, padding));
        archive.extend(std::iter::repeat_n(0u8, 2 * HEADER_SIZE));
        archive
    }

    type WriterParts = (MemFile, Rc<RefCell<Vec<u8>>>, Rc<Cell<bool>>);

    /// An in-memory `base::File`.
    struct MemFile {
        valid: bool,
        data: Vec<u8>,
        position: usize,
        written: Rc<RefCell<Vec<u8>>>,
        writable: bool,
        closed: Rc<Cell<bool>>,
    }

    impl MemFile {
        fn reader(data: Vec<u8>) -> Self {
            Self {
                valid: true,
                data,
                position: 0,
                written: Rc::new(RefCell::new(Vec::new())),
                writable: false,
                closed: Rc::new(Cell::new(false)),
            }
        }

        fn invalid() -> Self {
            let mut file = Self::reader(Vec::new());
            file.valid = false;
            file
        }

        fn writer(writable: bool) -> WriterParts {
            let mut file = Self::reader(Vec::new());
            file.writable = writable;
            let written = Rc::clone(&file.written);
            let closed = Rc::clone(&file.closed);
            (file, written, closed)
        }
    }

    impl ExtractorFile for MemFile {
        fn is_valid(&self) -> bool {
            self.valid
        }

        fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize> {
            let remaining = &self.data[self.position.min(self.data.len())..];
            let count = remaining.len().min(buffer.len());
            buffer[..count].copy_from_slice(&remaining[..count]);
            self.position += count;
            Some(count)
        }

        fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool {
            if !self.writable {
                return false;
            }
            self.written.borrow_mut().extend_from_slice(data);
            true
        }

        fn close(&mut self) {
            self.closed.set(true);
        }
    }

    /// A listener that records each progress call.
    struct RecordingListener(Rc<RefCell<Vec<(u64, u64)>>>);

    impl SingleFileExtractorListener for RecordingListener {
        fn on_progress(&self, total_bytes: u64, progress_bytes: u64) {
            self.0.borrow_mut().push((total_bytes, progress_bytes));
        }
    }

    /// Runs `extract` and returns its result, the output, and the progress calls.
    fn run_extract(
        src: impl ExtractorFile,
        dst: MemFile,
        written: Rc<RefCell<Vec<u8>>>,
    ) -> (Option<ExtractionResult>, Vec<u8>, Vec<(u64, u64)>) {
        let progress = Rc::new(RefCell::new(Vec::new()));
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        SingleFileTarFileExtractor::new().extract(
            src,
            dst,
            Box::new(RecordingListener(Rc::clone(&progress))),
            Box::new(move |value| sink.set(Some(value))),
        );
        let output = written.borrow().clone();
        let progress = progress.borrow().clone();
        (result.take(), output, progress)
    }

    #[test]
    fn extract() {
        let src = MemFile::reader(tar_with_file(b"foo\n"));
        let (dst, written, closed) = MemFile::writer(true);
        let (result, contents, _) = run_extract(src, dst, written);
        assert_eq!(result, Some(ExtractionResult::kSuccess));
        assert_eq!(contents, b"foo\n");
        assert!(closed.get());
    }

    #[test]
    fn extract_tar_larger_than_chunk() {
        let content: Vec<u8> = (0..10 * 1024).map(|i| (i % 251) as u8).collect();
        let src = MemFile::reader(tar_with_file(&content));
        let (dst, written, _) = MemFile::writer(true);
        let (result, contents, progress) = run_extract(src, dst, written);
        assert_eq!(result, Some(ExtractionResult::kSuccess));
        assert_eq!(contents.len(), 10 * 1024);
        assert_eq!(contents, content);
        // The first chunk is not the whole file, so progress is reported.
        assert!(!progress.is_empty());
        assert_eq!(progress[0].0, 10 * 1024);
    }

    #[test]
    fn extract_non_existent_tar() {
        // An invalid source gives a generic error, and the output is not written.
        let (dst, written, _) = MemFile::writer(true);
        let (result, contents, _) = run_extract(MemFile::invalid(), dst, written);
        assert_eq!(result, Some(ExtractionResult::kGenericError));
        assert!(contents.is_empty());
    }

    #[test]
    fn invalid_destination_gives_generic_error() {
        let src = MemFile::reader(tar_with_file(b"foo\n"));
        let (result, _, _) =
            run_extract(src, MemFile::invalid(), Rc::new(RefCell::new(Vec::new())));
        assert_eq!(result, Some(ExtractionResult::kGenericError));
    }

    #[test]
    fn zero_byte_file() {
        let src = MemFile::reader(tar_with_file(b""));
        let (dst, written, _) = MemFile::writer(true);
        let (result, contents, _) = run_extract(src, dst, written);
        assert_eq!(result, Some(ExtractionResult::kSuccess));
        assert!(contents.is_empty());
    }

    #[test]
    fn corrupted_file() {
        // The archive is cut off in the middle of the file contents.
        let mut archive = tar_with_file(&vec![7u8; 10 * 1024]);
        archive.truncate(HEADER_SIZE + 4096);
        let (dst, written, _) = MemFile::writer(true);
        let (result, _, _) = run_extract(MemFile::reader(archive), dst, written);
        assert_eq!(result, Some(ExtractionResult::kGenericError));
    }

    #[test]
    fn invalid_header_gives_invalid_source_file() {
        // The size field is not octal, so the header is rejected.
        let mut archive = tar_with_file(b"foo\n");
        archive[124..136].copy_from_slice(b"zzzzzzzzzzz\0");
        let (dst, written, _) = MemFile::writer(true);
        let (result, _, _) = run_extract(MemFile::reader(archive), dst, written);
        assert_eq!(result, Some(ExtractionResult::kInvalidSrcFile));
    }

    #[test]
    fn write_failure_gives_destination_error() {
        let src = MemFile::reader(tar_with_file(b"foo\n"));
        let (dst, written, _) = MemFile::writer(false);
        let (result, _, _) = run_extract(src, dst, written);
        assert_eq!(result, Some(ExtractionResult::kDstFileError));
    }
}
