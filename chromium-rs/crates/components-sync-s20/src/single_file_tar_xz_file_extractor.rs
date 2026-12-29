// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/file_util/single_file_tar_xz_file_extractor.{h,cc}`.
//!
//! Differences from the C++:
//! - The LZMA SDK's `CXzUnpacker` is the trait [`XzUnpacker`]. The SDK is not
//!   in the tree, and no crate has an xz decoder. [`SingleFileTarXzFileExtractor`]
//!   takes a factory that makes one decoder for each extraction. The C++ calls
//!   `CrcGenerateTable` and `Crc64GenerateTable` once in its constructor. A
//!   decoder made by the factory must have its tables ready.
//! - `base::File` is [`ExtractorFile`], as in `single_file_tar_file_extractor`.
//! - The `mojo::PendingRemote` listener is `Box<dyn SingleFileExtractorListener>`.
//! - The C++ callback runs on the mojo sequence. Here it runs before `extract`
//!   returns.
//! - The C++ `listener_->OnProgress(tar_content_size().value(), ...)` checks
//!   that the size is set. Here the call is skipped when it is not set. After
//!   a chunk with no result, `extract_chunk` has succeeded at least once, and
//!   that sets the size, so the skip does not happen.

use chrome_services_s6::single_file_tar_reader::SingleFileTarReader;
use chrome_services_s7::file_util::single_file_tar_file_extractor::ExtractorFile;
use chromium_mojom::chrome::services::file_util::public::mojom::constants::ExtractionResult;
use chromium_mojom::chrome::services::file_util::public::mojom::single_file_extractor::SingleFileExtractorListener;

/// `kDefaultBufferSize`.
const DEFAULT_BUFFER_SIZE: usize = 8192;
/// `kXzBufferSize`.
const XZ_BUFFER_SIZE: usize = DEFAULT_BUFFER_SIZE;
/// `kTarBufferSize`.
const TAR_BUFFER_SIZE: usize = DEFAULT_BUFFER_SIZE;

/// The statuses of `XzUnpacker_Code` (`ECoderStatus`) that the extractor reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoderStatus {
    /// `CODER_STATUS_NOT_FINISHED`: the output buffer is full, and more output
    /// is ready to be decoded.
    NotFinished,
    /// `CODER_STATUS_NEEDS_MORE_INPUT`.
    NeedsMoreInput,
    /// `CODER_STATUS_FINISHED_WITH_MARK`: the end marker of the stream was read.
    FinishedWithMark,
}

/// `XzUnpacker_Code` returned something other than `SZ_OK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XzDecodeError;

/// `CXzUnpacker` of the LZMA SDK, with the calls that the extractor makes.
pub trait XzUnpacker {
    /// `XzUnpacker_Code(state, dst, &dst_len, src, &src_len, src_finished,
    /// CODER_FINISH_ANY, &status)`.
    ///
    /// Decodes from `src` into `dst`. Returns the number of bytes written to
    /// `dst`, the number of bytes of `src` that were used, and the status.
    fn code(
        &mut self,
        dst: &mut [u8],
        src: &[u8],
        src_finished: bool,
    ) -> Result<(usize, usize, CoderStatus), XzDecodeError>;

    /// `XzUnpacker_IsStreamWasFinished(state)`.
    fn is_stream_was_finished(&self) -> bool;
}

/// Makes the decoder of one extraction. It is `XzUnpacker_Construct` of the
/// C++ `ExtractorInner`.
pub type XzUnpackerFactory = Box<dyn Fn() -> Box<dyn XzUnpacker>>;

/// `ExtractorInner`: extracts a `.TAR.XZ` file and writes the extracted data to
/// the output file.
struct ExtractorInner {
    unpacker: Box<dyn XzUnpacker>,
    tar_reader: SingleFileTarReader,
}

impl ExtractorInner {
    /// `ExtractorInner::Extract()`.
    fn extract(
        &mut self,
        src_file: &mut dyn ExtractorFile,
        dst_file: &mut dyn ExtractorFile,
        listener: &dyn SingleFileExtractorListener,
    ) -> ExtractionResult {
        let mut xz_buffer = vec![0u8; XZ_BUFFER_SIZE];
        loop {
            let bytes_read = src_file
                .read_at_current_pos(&mut xz_buffer)
                .unwrap_or(0)
                .min(xz_buffer.len());
            if bytes_read == 0 {
                // After reading the last chunk of the file, `extract_chunk` is
                // expected to have set a result of `kSuccess`. Reaching the end
                // of the file without one is an error.
                return ExtractionResult::kGenericError;
            }
            let filled = xz_buffer.get(..bytes_read).unwrap_or_default();
            if let Some(result) = self.extract_chunk(filled, dst_file) {
                return result;
            }
            if let Some(total) = self.tar_reader.tar_content_size() {
                listener.on_progress(total, self.tar_reader.bytes_processed());
            }
        }
    }

    /// `ExtractorInner::ExtractChunk(xz_buffer, result)`. Returns the result
    /// when it is final, and `None` when the extraction goes on.
    fn extract_chunk(
        &mut self,
        mut xz_buffer: &[u8],
        dst_file: &mut dyn ExtractorFile,
    ) -> Option<ExtractionResult> {
        let mut tar_buffer = vec![0u8; TAR_BUFFER_SIZE];
        // With the size of `tar_buffer`, the decoder cannot always output all the
        // data of `xz_buffer`. Repeat until all of `xz_buffer` is decoded.
        let mut status = CoderStatus::NotFinished;
        while status == CoderStatus::NotFinished {
            let src_finished = xz_buffer.is_empty();
            let Ok((decompressed_size, compressed_size, new_status)) =
                self.unpacker.code(&mut tar_buffer, xz_buffer, src_finished)
            else {
                return Some(ExtractionResult::kGenericError);
            };
            status = new_status;
            xz_buffer = xz_buffer.get(compressed_size..).unwrap_or_default();

            let tar_buffer_span: &[u8] = tar_buffer.get(..decompressed_size).unwrap_or_default();
            let mut output_file_content: &[u8] = &[];
            if !self
                .tar_reader
                .extract_chunk(tar_buffer_span, &mut output_file_content)
            {
                return Some(ExtractionResult::kInvalidSrcFile);
            }
            if !dst_file.write_at_current_pos_and_check(output_file_content) {
                return Some(ExtractionResult::kDstFileError);
            }
        }

        let xz_extraction_finished = status == CoderStatus::FinishedWithMark
            || (status == CoderStatus::NeedsMoreInput && self.unpacker.is_stream_was_finished());
        if self.tar_reader.is_complete() && xz_extraction_finished {
            return Some(ExtractionResult::kSuccess);
        }
        None
    }
}

/// `SingleFileTarXzFileExtractor`.
pub struct SingleFileTarXzFileExtractor {
    new_unpacker: XzUnpackerFactory,
}

impl SingleFileTarXzFileExtractor {
    /// `SingleFileTarXzFileExtractor()`. `new_unpacker` makes the decoder of
    /// each extraction.
    pub fn new(new_unpacker: XzUnpackerFactory) -> Self {
        Self { new_unpacker }
    }

    /// `Extract(src_file, dst_file, listener, callback)`.
    ///
    /// The callback gets `kGenericError` at once if either file is invalid.
    /// Otherwise the files are closed before the callback runs, so the
    /// extracted data has been flushed.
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
        let mut extractor = ExtractorInner {
            unpacker: (self.new_unpacker)(),
            tar_reader: SingleFileTarReader::new(),
        };
        let result = extractor.extract(&mut src_file, &mut dst_file, listener.as_ref());
        // Close the files before the callback, as the C++ does.
        src_file.close();
        dst_file.close();
        callback(result);
    }
}

#[cfg(test)]
mod tests {
    //! The C++ tests read `.tar.xz` files from `chrome/test/data`, which are not
    //! in the source tree. The tests here build tar archives in memory. Their
    //! decoder passes the bytes through, so they check the extraction loop, the
    //! tar reader and the results, not the decompression.
    use super::*;
    use chrome_services_s7::file_util::single_file_tar_file_extractor::StdFile;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const HEADER_SIZE: usize = 512;

    /// A tar archive with one regular file. The size field is the octal
    /// `content.len()`. The checksum is not written, because the reader does
    /// not check it.
    fn tar_with_file(content: &[u8]) -> Vec<u8> {
        let mut header = vec![0u8; HEADER_SIZE];
        header[..4].copy_from_slice(b"file");
        let size_field = format!("{:011o}\0", content.len());
        header[124..136].copy_from_slice(size_field.as_bytes());
        header[156] = b'0';
        let mut archive = header;
        archive.extend_from_slice(content);
        let padding = (HEADER_SIZE - content.len() % HEADER_SIZE) % HEADER_SIZE;
        archive.extend(std::iter::repeat_n(0u8, padding));
        archive.extend(std::iter::repeat_n(0u8, 2 * HEADER_SIZE));
        archive
    }

    /// A decoder that copies its input. The stream ends after `total` bytes,
    /// where the real decoder reads the end marker. `fail` makes every call
    /// return an error.
    struct PassThroughUnpacker {
        total: usize,
        consumed: usize,
        finished: bool,
        fail: bool,
    }

    impl XzUnpacker for PassThroughUnpacker {
        fn code(
            &mut self,
            dst: &mut [u8],
            src: &[u8],
            _src_finished: bool,
        ) -> Result<(usize, usize, CoderStatus), XzDecodeError> {
            if self.fail {
                return Err(XzDecodeError);
            }
            let count = dst.len().min(src.len());
            if let (Some(out), Some(input)) = (dst.get_mut(..count), src.get(..count)) {
                out.copy_from_slice(input);
            }
            self.consumed += count;
            let status = if count < src.len() {
                CoderStatus::NotFinished
            } else if self.consumed >= self.total {
                self.finished = true;
                CoderStatus::FinishedWithMark
            } else {
                CoderStatus::NeedsMoreInput
            };
            Ok((count, count, status))
        }

        fn is_stream_was_finished(&self) -> bool {
            self.finished
        }
    }

    /// The factory of a [`PassThroughUnpacker`] for an input of `total` bytes.
    fn pass_through(total: usize, fail: bool) -> XzUnpackerFactory {
        Box::new(move || {
            Box::new(PassThroughUnpacker {
                total,
                consumed: 0,
                finished: false,
                fail,
            })
        })
    }

    /// A writable file, the handle that reads what was written, and the handle
    /// that reads whether the file was closed.
    type WriterParts = (MemFile, Rc<RefCell<Vec<u8>>>, Rc<Cell<bool>>);

    /// An in-memory `base::File`. An invalid file has `valid` false.
    struct MemFile {
        valid: bool,
        data: Vec<u8>,
        position: usize,
        writable: bool,
        written: Rc<RefCell<Vec<u8>>>,
        closed: Rc<Cell<bool>>,
    }

    impl MemFile {
        fn reader(data: Vec<u8>) -> Self {
            Self {
                valid: true,
                data,
                position: 0,
                writable: false,
                written: Rc::new(RefCell::new(Vec::new())),
                closed: Rc::new(Cell::new(false)),
            }
        }

        fn invalid() -> Self {
            Self {
                valid: false,
                ..Self::reader(Vec::new())
            }
        }

        /// A writable file, and the handle that reads what was written.
        fn writer(writable: bool) -> WriterParts {
            let file = Self {
                writable,
                ..Self::reader(Vec::new())
            };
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
            let remaining = self.data.get(self.position..).unwrap_or_default();
            let count = remaining.len().min(buffer.len());
            if let (Some(out), Some(input)) = (buffer.get_mut(..count), remaining.get(..count)) {
                out.copy_from_slice(input);
            }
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

    /// The outcome of one `extract` call.
    struct Outcome {
        result: Option<ExtractionResult>,
        output: Vec<u8>,
        progress: Vec<(u64, u64)>,
    }

    fn run(
        factory: XzUnpackerFactory,
        src: impl ExtractorFile,
        dst: MemFile,
        written: &Rc<RefCell<Vec<u8>>>,
    ) -> Outcome {
        let progress = Rc::new(RefCell::new(Vec::new()));
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        SingleFileTarXzFileExtractor::new(factory).extract(
            src,
            dst,
            Box::new(RecordingListener(Rc::clone(&progress))),
            Box::new(move |value| sink.set(Some(value))),
        );
        let output = written.borrow().clone();
        let progress = progress.borrow().clone();
        Outcome {
            result: result.take(),
            output,
            progress,
        }
    }

    #[test]
    fn extracts_archive_in_memory() {
        let archive = tar_with_file(b"foo\n");
        let total = archive.len();
        let (dst, written, closed) = MemFile::writer(true);
        let outcome = run(
            pass_through(total, false),
            MemFile::reader(archive),
            dst,
            &written,
        );
        assert_eq!(outcome.result, Some(ExtractionResult::kSuccess));
        assert_eq!(outcome.output, b"foo\n");
        assert!(closed.get());
    }

    #[test]
    fn non_existent_tar_xz_gives_generic_error() {
        // The C++ test opens a `.tar.xz` that does not exist. The source is
        // then an invalid file.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/non_existent.tar.xz");
        let src = StdFile(std::fs::File::open(path).ok());
        let (dst, written, _) = MemFile::writer(true);
        let outcome = run(pass_through(0, false), src, dst, &written);
        assert_eq!(outcome.result, Some(ExtractionResult::kGenericError));
        assert!(outcome.output.is_empty());
    }

    #[test]
    fn zero_byte_file_in_memory() {
        let archive = tar_with_file(b"");
        let total = archive.len();
        let (dst, written, _) = MemFile::writer(true);
        let outcome = run(
            pass_through(total, false),
            MemFile::reader(archive),
            dst,
            &written,
        );
        assert_eq!(outcome.result, Some(ExtractionResult::kSuccess));
        assert!(outcome.output.is_empty());
    }

    #[test]
    fn big_file_in_memory_reports_progress() {
        let content = vec![0u8; 2 * 1024 * 1024];
        let archive = tar_with_file(&content);
        let total = archive.len();
        let (dst, written, _) = MemFile::writer(true);
        let outcome = run(
            pass_through(total, false),
            MemFile::reader(archive),
            dst,
            &written,
        );
        assert_eq!(outcome.result, Some(ExtractionResult::kSuccess));
        assert_eq!(outcome.output, content);
        let size = u64::try_from(content.len()).unwrap_or(0);
        assert_eq!(outcome.progress.first().map(|p| p.0), Some(size));
        assert!(outcome.progress.iter().all(|p| p.0 == size && p.1 <= size));
    }

    #[test]
    fn truncated_archive_gives_generic_error() {
        // The archive is cut off in the middle of the file contents.
        let mut archive = tar_with_file(&[7u8; 10 * 1024]);
        archive.truncate(HEADER_SIZE + 4096);
        let total = archive.len();
        let (dst, written, _) = MemFile::writer(true);
        let outcome = run(
            pass_through(total, false),
            MemFile::reader(archive),
            dst,
            &written,
        );
        assert_eq!(outcome.result, Some(ExtractionResult::kGenericError));
    }

    #[test]
    fn invalid_tar_header_gives_invalid_src_file() {
        let mut archive = tar_with_file(b"foo\n");
        let total = archive.len();
        archive[124..136].copy_from_slice(b"zzzzzzzzzzz\0");
        let (dst, written, _) = MemFile::writer(true);
        let outcome = run(
            pass_through(total, false),
            MemFile::reader(archive),
            dst,
            &written,
        );
        assert_eq!(outcome.result, Some(ExtractionResult::kInvalidSrcFile));
    }

    #[test]
    fn decoder_error_gives_generic_error() {
        let archive = tar_with_file(b"foo\n");
        let total = archive.len();
        let (dst, written, _) = MemFile::writer(true);
        let outcome = run(
            pass_through(total, true),
            MemFile::reader(archive),
            dst,
            &written,
        );
        assert_eq!(outcome.result, Some(ExtractionResult::kGenericError));
        assert!(outcome.output.is_empty());
    }

    #[test]
    fn write_failure_gives_destination_error() {
        let archive = tar_with_file(b"foo\n");
        let total = archive.len();
        let (dst, written, _) = MemFile::writer(false);
        let outcome = run(
            pass_through(total, false),
            MemFile::reader(archive),
            dst,
            &written,
        );
        assert_eq!(outcome.result, Some(ExtractionResult::kDstFileError));
    }

    #[test]
    fn invalid_destination_gives_generic_error_before_reading() {
        let archive = tar_with_file(b"foo\n");
        let total = archive.len();
        let (_, written, _) = MemFile::writer(true);
        let outcome = run(
            pass_through(total, false),
            MemFile::reader(archive),
            MemFile::invalid(),
            &written,
        );
        assert_eq!(outcome.result, Some(ExtractionResult::kGenericError));
        assert!(outcome.progress.is_empty());
    }
}
