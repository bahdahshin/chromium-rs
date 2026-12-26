// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/zucchini.h`.
//!
//! The header declares the options, the status codes and the generate and apply
//! functions of the core library. Those functions are defined in
//! `zucchini_gen.cc` and `zucchini_apply.cc`, which are in no crate. So the
//! functions are the methods of the trait [`Zucchini`], which the caller
//! implements. The three deprecated overloads are default methods that set the
//! options the way the header comments say.

use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::OffsetT;

use crate::patch_reader::EnsemblePatchReader;
use crate::patch_writer::EnsemblePatchWriter;

/// `GenerateOptions`: the options of `GenerateBuffer`, with the default values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GenerateOptions {
    /// The file offset to start element detection. This is a kludge for
    /// self-extracting archives: the first bytes are skipped, so that the outer
    /// binary is not detected.
    pub start_scan_at: OffsetT,

    /// `"#+#=#+#,#+#=#+#,..."`, an encoded list of matches that overrides the
    /// default element detection. It is `[old offset, old size, new offset, new
    /// size]` for each match. Empty means default detection and matching.
    pub imposed_matches: String,

    /// Whether to generate a raw patch, which does not scan for elements.
    pub is_raw: bool,
}

/// `namespace status`.
pub mod status {
    /// `status::Code`: the status of a Zucchini operation. Success is 0, so the
    /// value can be a process exit code.
    ///
    /// The values are kept in step with the `LINT.ThenChange` of the mojom file
    /// in the C++ header, which is not in the source tree.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    #[repr(i32)]
    pub enum Code {
        /// `kStatusSuccess`.
        Success = 0,
        /// `kStatusInvalidParam`.
        InvalidParam = 1,
        /// `kStatusFileReadError`.
        FileReadError = 2,
        /// `kStatusFileWriteError`.
        FileWriteError = 3,
        /// `kStatusPatchReadError`.
        PatchReadError = 4,
        /// `kStatusPatchWriteError`.
        PatchWriteError = 5,
        /// `kStatusInvalidOldImage`.
        InvalidOldImage = 6,
        /// `kStatusInvalidNewImage`.
        InvalidNewImage = 7,
        /// `kStatusDiskFull`.
        DiskFull = 8,
        /// `kStatusIoError`.
        IoError = 9,
        /// `kStatusFatal`.
        Fatal = 10,
    }
}

/// The core Zucchini library: generates and applies ensemble patches. The
/// implementation is the part of `zucchini_gen.cc` and `zucchini_apply.cc` that
/// the caller provides.
pub trait Zucchini {
    /// `GenerateBuffer(old, new, options, patch_writer)`: generates the patch
    /// from `old_image` to `new_image` with `options`, and writes it to
    /// `patch_writer`. Returns `InvalidOldImage` or `InvalidNewImage` if an image
    /// exceeds `OFFSET_BOUND`.
    fn generate_buffer(
        &self,
        old_image: ConstBufferView<'_>,
        new_image: ConstBufferView<'_>,
        options: &GenerateOptions,
        patch_writer: &mut EnsemblePatchWriter,
    ) -> status::Code;

    /// Deprecated `GenerateBuffer(old, new, patch_writer)`: the default options.
    fn generate_buffer_with_default_options(
        &self,
        old_image: ConstBufferView<'_>,
        new_image: ConstBufferView<'_>,
        patch_writer: &mut EnsemblePatchWriter,
    ) -> status::Code {
        self.generate_buffer(
            old_image,
            new_image,
            &GenerateOptions::default(),
            patch_writer,
        )
    }

    /// Deprecated `GenerateBufferImposed`: the default options, with
    /// `imposed_matches` set.
    fn generate_buffer_imposed(
        &self,
        old_image: ConstBufferView<'_>,
        new_image: ConstBufferView<'_>,
        imposed_matches: String,
        patch_writer: &mut EnsemblePatchWriter,
    ) -> status::Code {
        let options = GenerateOptions {
            imposed_matches,
            ..GenerateOptions::default()
        };
        self.generate_buffer(old_image, new_image, &options, patch_writer)
    }

    /// Deprecated `GenerateBufferRaw`: the default options, with `is_raw` set.
    fn generate_buffer_raw(
        &self,
        old_image: ConstBufferView<'_>,
        new_image: ConstBufferView<'_>,
        patch_writer: &mut EnsemblePatchWriter,
    ) -> status::Code {
        let options = GenerateOptions {
            is_raw: true,
            ..GenerateOptions::default()
        };
        self.generate_buffer(old_image, new_image, &options, patch_writer)
    }

    /// `ApplyBuffer`: applies `patch_reader` to `old_image` and writes the result
    /// to `new_image`, which must be exactly `patch_reader.header().new_size`
    /// bytes. Returns `Success`, or the error of the validation or the
    /// application.
    fn apply_buffer(
        &self,
        old_image: ConstBufferView<'_>,
        patch_reader: &EnsemblePatchReader<'_>,
        new_image: MutableBufferView<'_>,
    ) -> status::Code;
}
