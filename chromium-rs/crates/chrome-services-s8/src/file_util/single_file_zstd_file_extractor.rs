// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/file_util/single_file_zstd_file_extractor.{h,cc}`.
//!
//! The extractor decompresses a zstd stream from a source file into a
//! destination file. It reports the progress to the listener, and it gives
//! the result to the callback after both files are closed.
//!
//! Differences from the C++:
//! - libzstd is not in this crate. The streaming decoder (`ZSTD_DCtx`,
//!   `ZSTD_decompressStream`) is the trait [`ZstdDecoder`], which the caller
//!   implements with a zstd library. The `ZSTD_isError` check is the
//!   `Err(())` of the trait.
//! - `base::File` is the trait [`ZstdFile`]. [`StdFile`] adapts a
//!   `std::fs::File`. `GetLength()` returns `-1` for an invalid file, as
//!   `base::File` does.
//! - The mojo `SingleFileExtractor` interface is not implemented here. The
//!   mojo layer calls [`SingleFileZstdFileExtractor::extract`]. Its callback
//!   is `FnOnce`, and the C++ `mojo::Remote` listener is a boxed trait object.
//! - A decoder call that neither consumes input nor produces output is a
//!   generic error here, so that the loop always ends.

use std::io::{Read, Write};

use chromium_mojom::chrome::services::file_util::public::mojom::constants::ExtractionResult;
use chromium_mojom::chrome::services::file_util::public::mojom::single_file_extractor::SingleFileExtractorListener;

/// `ZSTD_DStreamInSize()`: the input buffer size. libzstd's recommended size
/// is 128 KiB.
pub const DSTREAM_IN_SIZE: usize = 128 * 1024;

/// `ZSTD_DStreamOutSize()`: the output buffer size.
pub const DSTREAM_OUT_SIZE: usize = 128 * 1024;

/// `ZSTD_isError`: the stream is not valid zstd data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodeError;

/// The result of one `ZSTD_decompressStream` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodeStep {
    /// `input.pos` after the call: the bytes of the input that were used.
    pub consumed: usize,
    /// `output.pos` after the call: the bytes that were written.
    pub produced: usize,
    /// The return value of `ZSTD_decompressStream`. Zero means the frame is
    /// complete, and a hint of a larger size means more input is needed.
    pub hint: usize,
}

/// The streaming decoder: `ZSTD_DCtx` with `ZSTD_initDStream` and
/// `ZSTD_decompressStream`.
pub trait ZstdDecoder {
    /// `ZSTD_initDStream(dctx)`. Returns `false` if the context could not be
    /// made or initialized (`ZSTD_isError` on the result).
    fn init(&mut self) -> bool;

    /// `ZSTD_decompressStream(dctx, &output, &input)`. `input` and `output` are
    /// the unread input and the free output. `Err` is `ZSTD_isError`.
    fn decompress_stream(
        &mut self,
        input: &[u8],
        output: &mut [u8],
    ) -> Result<DecodeStep, DecodeError>;
}

/// `base::File`: the operations the extraction makes.
pub trait ZstdFile {
    /// `IsValid()`.
    fn is_valid(&self) -> bool;

    /// `GetLength()`: the size, or `-1` if the file is invalid or cannot be read.
    fn length(&self) -> i64;

    /// `ReadAtCurrentPos(buffer)`: the number of bytes read, or `None` on error.
    fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize>;

    /// `WriteAtCurrentPosAndCheck(data)`: writes all of `data`.
    fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool;

    /// `Close()`.
    fn close(&mut self);
}

/// A `std::fs::File` that may be invalid. `StdFile(None)` is an invalid
/// `base::File`.
#[derive(Debug, Default)]
pub struct StdFile(pub Option<std::fs::File>);

impl ZstdFile for StdFile {
    fn is_valid(&self) -> bool {
        self.0.is_some()
    }

    fn length(&self) -> i64 {
        match self.0.as_ref().and_then(|file| file.metadata().ok()) {
            Some(metadata) => i64::try_from(metadata.len()).unwrap_or(-1),
            None => -1,
        }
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

/// The listener of the progress: `mojo::Remote<SingleFileExtractorListener>`.
pub type Listener = Box<dyn SingleFileExtractorListener>;

/// `ExtractZstdStream`. Returns the result; the callers close the files.
fn extract_zstd_stream<D: ZstdDecoder>(
    decoder: &mut D,
    src_file: &mut impl ZstdFile,
    dst_file: &mut impl ZstdFile,
    listener: &dyn SingleFileExtractorListener,
) -> ExtractionResult {
    let total_bytes = src_file.length();
    if total_bytes <= 0 {
        return ExtractionResult::kGenericError;
    }
    if !decoder.init() {
        return ExtractionResult::kGenericError;
    }

    let mut in_buffer = vec![0u8; DSTREAM_IN_SIZE];
    let mut out_buffer = vec![0u8; DSTREAM_OUT_SIZE];

    let mut processed_bytes: u64 = 0;
    let mut last_ret: usize = 1;
    let mut decoded_any_input = false;

    loop {
        let Some(bytes_read) = src_file.read_at_current_pos(&mut in_buffer) else {
            return ExtractionResult::kGenericError;
        };
        if bytes_read == 0 {
            break;
        }

        decoded_any_input = true;
        processed_bytes += bytes_read as u64;

        let mut input_pos = 0usize;
        let mut wrote_output = false;
        while input_pos < bytes_read {
            let input = &in_buffer[input_pos..bytes_read];
            let Ok(step) = decoder.decompress_stream(input, &mut out_buffer) else {
                return ExtractionResult::kGenericError;
            };
            if step.consumed == 0 && step.produced == 0 {
                // No progress: libzstd never returns this, so the loop would
                // not end.
                return ExtractionResult::kGenericError;
            }
            input_pos += step.consumed;
            last_ret = step.hint;

            if step.produced > 0 {
                if !dst_file.write_at_current_pos_and_check(&out_buffer[..step.produced]) {
                    return ExtractionResult::kDstFileError;
                }
                wrote_output = true;
            }
        }

        if wrote_output || last_ret == 0 {
            listener.on_progress(total_bytes as u64, processed_bytes);
        }
    }

    if !decoded_any_input || last_ret != 0 {
        return ExtractionResult::kGenericError;
    }

    ExtractionResult::kSuccess
}

/// `SingleFileZstdFileExtractor`.
pub struct SingleFileZstdFileExtractor<D: ZstdDecoder> {
    decoder: D,
}

impl<D: ZstdDecoder> SingleFileZstdFileExtractor<D> {
    /// `SingleFileZstdFileExtractor()`, with the decoder that it uses.
    pub fn new(decoder: D) -> Self {
        Self { decoder }
    }

    /// `Extract(src_file, dst_file, listener, callback)`. The files are closed
    /// before the callback runs, so the callback sees the extracted file.
    pub fn extract(
        &mut self,
        mut src_file: impl ZstdFile,
        mut dst_file: impl ZstdFile,
        listener: Listener,
        callback: Box<dyn FnOnce(ExtractionResult)>,
    ) {
        if !src_file.is_valid() || !dst_file.is_valid() {
            callback(ExtractionResult::kGenericError);
            return;
        }
        let result = extract_zstd_stream(
            &mut self.decoder,
            &mut src_file,
            &mut dst_file,
            listener.as_ref(),
        );
        // Close the files before the callback, as the C++ does.
        src_file.close();
        dst_file.close();
        callback(result);
    }
}

#[cfg(test)]
mod tests {
    //! The tests use a stand-in decoder, because libzstd is not in this crate.
    //! It knows the two frames of the C++ tests, and it decodes them as libzstd
    //! does: the extract frame to `foo\n`, the empty frame to nothing. A prefix
    //! of a known frame needs more input, and any other input is corrupted.

    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// The frame of the C++ `Extract` test (13 bytes): its payload is `foo\n`.
    const EXTRACT_FRAME: &[u8] = &[
        0x28, 0xb5, 0x2f, 0xfd, 0x20, 0x04, 0x21, 0x00, 0x00, b'f', b'o', b'o', b'\n',
    ];
    const EXTRACT_PAYLOAD: &[u8] = b"foo\n";

    /// The frame of the C++ `ZeroBytePayload` test (9 bytes): it has no payload.
    const EMPTY_FRAME: &[u8] = &[0x28, 0xb5, 0x2f, 0xfd, 0x20, 0x00, 0x01, 0x00, 0x00];

    /// Decodes the known frames. The input is collected over the calls; when
    /// the collected bytes are a whole known frame, the payload is written
    /// and the frame is complete.
    struct StandInDecoder {
        init_ok: bool,
        frame_seen: Vec<u8>,
    }

    impl StandInDecoder {
        fn new() -> Self {
            Self {
                init_ok: true,
                frame_seen: Vec::new(),
            }
        }
    }

    impl ZstdDecoder for StandInDecoder {
        fn init(&mut self) -> bool {
            self.init_ok
        }

        fn decompress_stream(
            &mut self,
            input: &[u8],
            output: &mut [u8],
        ) -> Result<DecodeStep, DecodeError> {
            self.frame_seen.extend_from_slice(input);
            if self.frame_seen == EXTRACT_FRAME || self.frame_seen == EMPTY_FRAME {
                let payload: &[u8] = if self.frame_seen == EXTRACT_FRAME {
                    EXTRACT_PAYLOAD
                } else {
                    b""
                };
                let produced = payload.len().min(output.len());
                output[..produced].copy_from_slice(&payload[..produced]);
                return Ok(DecodeStep {
                    consumed: input.len(),
                    produced,
                    hint: 0,
                });
            }
            let is_prefix = [EXTRACT_FRAME, EMPTY_FRAME]
                .iter()
                .any(|frame| frame.starts_with(&self.frame_seen));
            if is_prefix {
                return Ok(DecodeStep {
                    consumed: input.len(),
                    produced: 0,
                    hint: 1,
                });
            }
            Err(DecodeError)
        }
    }

    /// A file in memory. `data` is the content; a `None` content is an invalid file.
    struct MemFile {
        data: Option<Vec<u8>>,
        pos: usize,
        written: Rc<RefCell<Vec<u8>>>,
        closed: Rc<Cell<bool>>,
    }

    impl ZstdFile for MemFile {
        fn is_valid(&self) -> bool {
            self.data.is_some()
        }

        fn length(&self) -> i64 {
            self.data.as_ref().map_or(-1, |data| data.len() as i64)
        }

        fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize> {
            let data = self.data.as_ref()?;
            let n = buffer.len().min(data.len() - self.pos);
            buffer[..n].copy_from_slice(&data[self.pos..self.pos + n]);
            self.pos += n;
            Some(n)
        }

        fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool {
            self.written.borrow_mut().extend_from_slice(data);
            true
        }

        fn close(&mut self) {
            self.closed.set(true);
        }
    }

    struct Listener {
        progress: Rc<RefCell<Vec<(u64, u64)>>>,
    }

    impl SingleFileExtractorListener for Listener {
        fn on_progress(&self, total_bytes: u64, progress_bytes: u64) {
            self.progress
                .borrow_mut()
                .push((total_bytes, progress_bytes));
        }
    }

    fn mem(
        data: Option<&[u8]>,
        written: &Rc<RefCell<Vec<u8>>>,
        closed: &Rc<Cell<bool>>,
    ) -> MemFile {
        MemFile {
            data: data.map(|d| d.to_vec()),
            pos: 0,
            written: Rc::clone(written),
            closed: Rc::clone(closed),
        }
    }

    /// Runs the extraction and returns the result, the written bytes, and the
    /// progress reports.
    fn run(
        decoder: StandInDecoder,
        src: Option<&[u8]>,
    ) -> (ExtractionResult, Vec<u8>, Vec<(u64, u64)>, bool) {
        let mut extractor = SingleFileZstdFileExtractor::new(decoder);
        let written = Rc::new(RefCell::new(Vec::new()));
        let src_closed = Rc::new(Cell::new(false));
        let dst_closed = Rc::new(Cell::new(false));
        let progress = Rc::new(RefCell::new(Vec::new()));
        let result = Rc::new(Cell::new(None));
        let result_in = Rc::clone(&result);
        extractor.extract(
            mem(src, &Rc::new(RefCell::new(Vec::new())), &src_closed),
            mem(Some(b""), &written, &dst_closed),
            Box::new(Listener {
                progress: Rc::clone(&progress),
            }),
            Box::new(move |r| result_in.set(Some(r))),
        );
        let Some(result) = result.get() else {
            panic!("the callback runs");
        };
        let closed = src_closed.get() && dst_closed.get();
        let bytes = written.borrow().clone();
        let reports = progress.borrow().clone();
        (result, bytes, reports, closed)
    }

    /// `Extract`: the 13-byte frame of the C++ test gives `foo\n`, and the last
    /// progress report has the size of the frame.
    #[test]
    fn extract() {
        let (result, bytes, reports, closed) = run(StandInDecoder::new(), Some(EXTRACT_FRAME));
        assert_eq!(result, ExtractionResult::kSuccess);
        assert_eq!(bytes, EXTRACT_PAYLOAD);
        assert!(!reports.is_empty());
        let len = EXTRACT_FRAME.len() as u64;
        assert_eq!(reports.last().copied(), Some((len, len)));
        assert!(closed);
    }

    /// `ExtractNonExistentZstd`: an invalid source is a generic error, and
    /// nothing is written.
    #[test]
    fn extract_non_existent_zstd() {
        let (result, bytes, reports, closed) = run(StandInDecoder::new(), None);
        assert_eq!(result, ExtractionResult::kGenericError);
        assert!(bytes.is_empty());
        assert!(reports.is_empty());
        assert!(!closed);
    }

    /// `ZeroBytePayload`: the empty frame is a success with an empty output.
    #[test]
    fn zero_byte_payload() {
        let (result, bytes, _, _) = run(StandInDecoder::new(), Some(EMPTY_FRAME));
        assert_eq!(result, ExtractionResult::kSuccess);
        assert!(bytes.is_empty());
    }

    /// A source of zero bytes is an error before the decoder is used.
    #[test]
    fn empty_source_is_a_generic_error() {
        let (result, bytes, _, _) = run(StandInDecoder::new(), Some(b""));
        assert_eq!(result, ExtractionResult::kGenericError);
        assert!(bytes.is_empty());
    }

    /// `CorruptedFile`: the magic and a byte that is not a frame is an error.
    #[test]
    fn corrupted_file() {
        let (result, _, _, _) = run(StandInDecoder::new(), Some(&[0x28, 0xb5, 0x2f, 0xfd, 0xff]));
        assert_eq!(result, ExtractionResult::kGenericError);
    }

    /// A truncated frame ends with the last result still needing input: a
    /// generic error, and the frame's payload is not written.
    #[test]
    fn truncated_frame_is_a_generic_error() {
        let (result, bytes, _, _) = run(StandInDecoder::new(), Some(&EXTRACT_FRAME[..8]));
        assert_eq!(result, ExtractionResult::kGenericError);
        assert!(bytes.is_empty());
    }

    #[test]
    fn decoder_that_fails_to_init_is_a_generic_error() {
        let mut decoder = StandInDecoder::new();
        decoder.init_ok = false;
        let (result, _, _, _) = run(decoder, Some(EXTRACT_FRAME));
        assert_eq!(result, ExtractionResult::kGenericError);
    }
}
