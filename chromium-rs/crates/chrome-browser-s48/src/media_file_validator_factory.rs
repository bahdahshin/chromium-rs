// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `MediaFileValidatorFactory`, from
//! `chrome/browser/media_galleries/fileapi/media_file_validator_factory.{h,cc}`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::rc::Rc;

use chrome_browser_s25::image_decoder::ImageDecoder;
use chrome_browser_s25::supported_image_type_validator::SupportedImageTypeValidator;
use chromium_base::task::TaskQueue;
use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use components_autofill_s6::storage::browser::file_system::copy_or_move_file_validator::{
    CopyOrMoveFileValidator, CopyOrMoveFileValidatorFactory,
};
use storage_browser_s1::file_system_url::FileSystemURL;

/// `InvalidFileValidator`: rejects every file with `FILE_ERROR_SECURITY`.
struct InvalidFileValidator;

impl CopyOrMoveFileValidator<FileError> for InvalidFileValidator {
    fn start_pre_write_validation(&mut self, result_callback: Box<dyn FnOnce(FileError)>) {
        result_callback(FileError::SECURITY);
    }
}

/// `MediaFileValidatorFactory`.
///
/// The C++ validator for supported image types uses the global image decoder
/// and task runner. Here they are passed to the factory.
pub struct MediaFileValidatorFactory {
    decoder: Rc<ImageDecoder>,
    task_runner: TaskQueue,
}

impl MediaFileValidatorFactory {
    /// `MediaFileValidatorFactory()`. `decoder` and `task_runner` are given to
    /// each image validator that the factory creates.
    pub fn new(decoder: Rc<ImageDecoder>, task_runner: TaskQueue) -> Self {
        Self {
            decoder,
            task_runner,
        }
    }
}

impl CopyOrMoveFileValidatorFactory<FileSystemURL, FileError> for MediaFileValidatorFactory {
    /// `CreateCopyOrMoveFileValidator`: image files get a validator that decodes
    /// them. Audio, video and all other files are rejected, since there is no
    /// content validation for them.
    fn create_copy_or_move_file_validator(
        &self,
        src: &FileSystemURL,
        platform_path: &Path,
    ) -> Box<dyn CopyOrMoveFileValidator<FileError>> {
        let src_path = Path::new(OsStr::from_bytes(src.virtual_path().value()));
        if SupportedImageTypeValidator::supports_file_type(src_path) {
            return Box::new(SupportedImageTypeValidator::new(
                platform_path.to_path_buf(),
                Rc::clone(&self.decoder),
                self.task_runner.clone(),
            ));
        }
        Box::new(InvalidFileValidator)
    }
}
