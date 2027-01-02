// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media_galleries/fileapi/supported_image_type_validator.{h,cc}`.
//!
//! The C++ reads the file on a thread pool and then posts the result to the IO
//! thread. This port reads the file on the calling thread, because the result
//! callback is not `Send`. Every callback runs later, from the task queue, and
//! never inside the call that starts the validation. Decoding is asynchronous,
//! through [`ImageDecoder`].
//!
//! `SupportsFileType` uses the extension that `base::FilePath::Extension()`
//! gives on Linux, which is ported here as [`file_path_extension`].

use std::cell::RefCell;
use std::fs::File;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use components_autofill_s6::storage::browser::file_system::copy_or_move_file_validator::CopyOrMoveFileValidator;

use crate::image_decoder::{ImageDecoder, ImageRequest, ImageRequestHandler};

/// `kMaxImageFileSize`: `50*1014*1024` bytes, the value of the C++ expression.
const MAX_IMAGE_FILE_SIZE: u64 = 50 * 1014 * 1024;

/// The extensions that `SupportsFileType` accepts, with their dots. The
/// comparison is case sensitive, as in the C++.
const SUPPORTED_EXTENSIONS: [&str; 9] = [
    ".bmp", ".gif", ".jfif", ".jpeg", ".jpg", ".pjp", ".pjpeg", ".png", ".webp",
];

/// `kCommonDoubleExtensionSuffixes`: the last extension that makes the one before
/// it part of the extension, as in `foo.tar.gz`.
const COMMON_DOUBLE_EXTENSION_SUFFIXES: [&str; 9] =
    ["bz", "bz2", "gz", "lz", "lzma", "lzo", "xz", "z", "zst"];

/// `kCommonDoubleExtensions`: extensions with a dot in them.
const COMMON_DOUBLE_EXTENSIONS: [&str; 1] = ["user.js"];

/// The callback that receives the result of the validation.
type ResultCallback = Box<dyn FnOnce(FileError)>;

/// `base::FilePath::BaseName()` on Linux: the last component, without trailing
/// separators.
fn base_name(path: &[u8]) -> &[u8] {
    let end = path
        .iter()
        .rposition(|byte| *byte != b'/')
        .map_or(0, |last| last + 1);
    let trimmed = path.get(..end).unwrap_or_default();
    let start = trimmed
        .iter()
        .rposition(|byte| *byte == b'/')
        .map_or(0, |slash| slash + 1);
    trimmed.get(start..).unwrap_or_default()
}

/// `ExtensionSeparatorPosition()` for a base name, which has no separators. Gives
/// the position of the dot that starts the extension.
fn extension_separator_position(base: &[u8]) -> Option<usize> {
    // "." and ".." have no extension.
    if base == b"." || base == b".." {
        return None;
    }
    let last_dot = base.iter().rposition(|byte| *byte == b'.')?;
    // A name that starts with a dot has the extension that starts at the dot.
    if last_dot == 0 {
        return Some(0);
    }
    let Some(penultimate_dot) = base
        .get(..last_dot)
        .unwrap_or_default()
        .iter()
        .rposition(|byte| *byte == b'.')
    else {
        return Some(last_dot);
    };
    let penultimate_extension = base.get(penultimate_dot + 1..).unwrap_or_default();
    if COMMON_DOUBLE_EXTENSIONS
        .iter()
        .any(|extension| penultimate_extension.eq_ignore_ascii_case(extension.as_bytes()))
    {
        return Some(penultimate_dot);
    }
    let last_extension = base.get(last_dot + 1..).unwrap_or_default();
    let distance = last_dot - penultimate_dot;
    if (2..=5).contains(&distance)
        && COMMON_DOUBLE_EXTENSION_SUFFIXES
            .iter()
            .any(|suffix| last_extension.eq_ignore_ascii_case(suffix.as_bytes()))
    {
        return Some(penultimate_dot);
    }
    Some(last_dot)
}

/// `base::FilePath::Extension()` on Linux, as bytes: the extension of the last
/// component, with its dot. Empty if there is none.
fn file_path_extension(path: &[u8]) -> &[u8] {
    let base = base_name(path);
    match extension_separator_position(base) {
        Some(dot) => base.get(dot..).unwrap_or_default(),
        None => &[],
    }
}

/// `ReadOnFileThread`: the whole file, or `None` if it cannot be opened, is larger
/// than `MAX_IMAGE_FILE_SIZE`, or cannot be read in full.
fn read_file(path: &Path) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size > MAX_IMAGE_FILE_SIZE {
        return None;
    }
    let mut data = Vec::with_capacity(usize::try_from(size).ok()?);
    let read = file.read_to_end(&mut data).ok()?;
    if u64::try_from(read).ok()? != size {
        return None;
    }
    Some(data)
}

/// `ImageDecoderDelegateAdapter`: turns the decode result into the validation
/// result. The C++ deletes itself after the callback, and here the callback is
/// taken out when it runs, so it runs at most once.
struct ImageDecoderDelegateAdapter {
    callback: RefCell<Option<ResultCallback>>,
}

impl ImageDecoderDelegateAdapter {
    fn finish(&self, result: FileError) {
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result);
        }
    }
}

impl ImageRequestHandler for ImageDecoderDelegateAdapter {
    fn on_image_decoded(&self, _decoded_image: &third_party_api::skia::Bitmap) {
        self.finish(FileError::OK);
    }

    fn on_decode_image_failed(&self) {
        self.finish(FileError::SECURITY);
    }
}

/// `SupportedImageTypeValidator`: checks that a file that is about to be copied
/// or moved is an image that decodes. Create it with [`Self::new`], and keep the
/// `ImageDecoder` and its task queue alive while the validation runs.
pub struct SupportedImageTypeValidator {
    path: PathBuf,
    decoder: Rc<ImageDecoder>,
    task_runner: TaskQueue,
    /// `callback_`: the callback of the validation in progress. It is taken when
    /// the result is known, so a new validation can start after that.
    callback: Option<ResultCallback>,
    /// The decode in progress. Dropping the validator cancels it, so the callback
    /// then does not run.
    request: Option<ImageRequest>,
}

impl SupportedImageTypeValidator {
    /// `SupportedImageTypeValidator(file)`. The results go to `task_runner`.
    pub fn new(path: PathBuf, decoder: Rc<ImageDecoder>, task_runner: TaskQueue) -> Self {
        Self {
            path,
            decoder,
            task_runner,
            callback: None,
            request: None,
        }
    }

    /// `SupportsFileType()`: true if the extension of `path` is an image type that
    /// can be validated.
    pub fn supports_file_type(path: &Path) -> bool {
        let extension = file_path_extension(path.as_os_str().as_bytes());
        SUPPORTED_EXTENSIONS
            .iter()
            .any(|supported| supported.as_bytes() == extension)
    }

    /// `OnFileOpen()`: starts the decode of the data that was read, or reports a
    /// security error if there is no data. The error is posted to the task queue,
    /// as the C++ reply is.
    fn on_file_open(&mut self, data: Option<Vec<u8>>) {
        let Some(callback) = self.callback.take() else {
            return;
        };
        let Some(data) = data else {
            self.task_runner.post(move || callback(FileError::SECURITY));
            return;
        };
        let adapter = Rc::new(ImageDecoderDelegateAdapter {
            callback: RefCell::new(Some(callback)),
        });
        let request =
            ImageRequest::on_current_task_runner(&self.decoder, adapter, self.task_runner.clone());
        self.decoder.start(&request, data);
        self.request = Some(request);
    }
}

impl CopyOrMoveFileValidator<FileError> for SupportedImageTypeValidator {
    /// `StartPreWriteValidation()`: reads the file and decodes it. The callback is
    /// called with `FILE_OK` if the image decodes, and with `FILE_ERROR_SECURITY`
    /// otherwise.
    ///
    /// # Panics
    ///
    /// Panics if a validation is already in progress, as the C++ `CHECK` does.
    fn start_pre_write_validation(&mut self, result_callback: ResultCallback) {
        assert!(self.callback.is_none(), "validation already started");
        self.callback = Some(result_callback);
        let data = read_file(&self.path);
        self.on_file_open(data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A decoder that never finishes, so the tests only see the results of the
    /// file read.
    struct NeverDecoder;

    impl crate::image_decoder::IsolatedDataDecoder for NeverDecoder {
        fn decode_image_isolated(
            &self,
            _request: crate::image_decoder::DecodeImageRequest,
            _callback: Box<dyn FnOnce(third_party_api::skia::Bitmap)>,
        ) {
        }
    }

    fn new_validator(queue: &TaskQueue, path: &str) -> SupportedImageTypeValidator {
        SupportedImageTypeValidator::new(
            PathBuf::from(path),
            Rc::new(ImageDecoder::new(Rc::new(NeverDecoder), false)),
            queue.clone(),
        )
    }

    #[test]
    fn supports_file_type() {
        for name in [
            "a.bmp", "a.gif", "a.jfif", "a.jpeg", "a.jpg", "a.pjp", "a.pjpeg", "a.png", "a.webp",
        ] {
            assert!(
                SupportedImageTypeValidator::supports_file_type(Path::new(name)),
                "{name}"
            );
        }
        for name in ["a.txt", "a.PNG", "a", "a.tiff"] {
            assert!(
                !SupportedImageTypeValidator::supports_file_type(Path::new(name)),
                "{name}"
            );
        }
    }

    #[test]
    fn supports_file_type_uses_the_file_path_extension() {
        // A name that starts with a dot has that dot as its extension, as in C++.
        assert!(SupportedImageTypeValidator::supports_file_type(Path::new(
            ".png"
        )));
        // The extension is of the last component only.
        assert!(!SupportedImageTypeValidator::supports_file_type(Path::new(
            "dir.png/file"
        )));
        assert!(SupportedImageTypeValidator::supports_file_type(Path::new(
            "dir.tar/image.png"
        )));
        // Trailing separators are not part of the name.
        assert!(SupportedImageTypeValidator::supports_file_type(Path::new(
            "dir/image.png/"
        )));
        assert!(!SupportedImageTypeValidator::supports_file_type(Path::new(
            "a.png.txt"
        )));
        assert!(!SupportedImageTypeValidator::supports_file_type(Path::new(
            "a.tar.gz"
        )));
    }

    #[test]
    fn file_path_extension_follows_base_name_rules() {
        assert_eq!(file_path_extension(b"a.png"), b".png");
        assert_eq!(file_path_extension(b"a.b.png"), b".png");
        assert_eq!(file_path_extension(b"a.tar.gz"), b".tar.gz");
        assert_eq!(file_path_extension(b"a.user.js"), b".user.js");
        assert_eq!(file_path_extension(b".png"), b".png");
        assert_eq!(file_path_extension(b"a."), b".");
        assert_eq!(file_path_extension(b"a"), b"");
        assert_eq!(file_path_extension(b"."), b"");
        assert_eq!(file_path_extension(b".."), b"");
        assert_eq!(file_path_extension(b"dir.png/file"), b"");
        assert_eq!(file_path_extension(b"dir/a.png/"), b".png");
    }

    #[test]
    fn missing_file_is_a_security_error() {
        let queue = TaskQueue::default();
        let mut validator = new_validator(&queue, "/nonexistent/path/to/image.png");
        let result = Rc::new(Cell::new(None));
        let result_in_callback = result.clone();
        validator.start_pre_write_validation(Box::new(move |error| {
            result_in_callback.set(Some(error));
        }));
        // The callback is posted, so it has not run inside the call.
        assert_eq!(result.get(), None);
        queue.run_until_idle();
        assert_eq!(result.get(), Some(FileError::SECURITY));
    }

    #[test]
    fn validation_can_start_again_after_a_result() {
        let queue = TaskQueue::default();
        let mut validator = new_validator(&queue, "/nonexistent/path/to/image.png");
        let calls = Rc::new(Cell::new(0));
        for _ in 0..2 {
            let calls_in_callback = calls.clone();
            validator.start_pre_write_validation(Box::new(move |error| {
                assert_eq!(error, FileError::SECURITY);
                calls_in_callback.set(calls_in_callback.get() + 1);
            }));
            queue.run_until_idle();
        }
        assert_eq!(calls.get(), 2);
    }
}
