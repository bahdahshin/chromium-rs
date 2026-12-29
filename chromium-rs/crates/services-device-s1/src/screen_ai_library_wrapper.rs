// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/screen_ai/screen_ai_library_wrapper.h`.
//!
//! The C++ class has only pure virtual methods, and the library is loaded
//! from a file, so it is a trait. The implementation that loads the shared
//! library is elsewhere.
//!
//! The C++ passes C strings and buffers to the callbacks. Here a relative path
//! is `&[u8]`, and the buffer is a `&mut [u8]` whose length is the buffer size.
//! `SkBitmap` is `third_party_api::skia::Bitmap`.

use std::path::Path;

use chromium_proto::services::screen_ai::proto::chrome_screen_ai::VisualAnnotation;
use third_party_api::skia::Bitmap;

/// `screen_ai::ScreenAILibraryWrapper`.
pub trait ScreenAILibraryWrapper {
    /// Loads the library from disk.
    fn load(&mut self, library_path: &Path) -> bool;

    /// Enables generating debug data when the library runs. Call this once,
    /// in `ScreenAIService::LoadLibrary`.
    fn enable_debug_mode(&mut self);

    /// Returns the major and minor version of the library.
    fn get_library_version(&mut self) -> (u32, u32);

    /// Sets the callbacks that the library uses to read its files. The first
    /// returns the size of a file, and the second fills the buffer with it.
    fn set_file_content_functions(
        &mut self,
        get_file_content_size: fn(relative_file_path: &[u8]) -> u32,
        get_file_content: fn(relative_file_path: &[u8], buffer: &mut [u8]),
    );

    /// Sets the logger of the library (ChromeOS only in the C++).
    fn set_logger(&mut self);

    /// Initialises main content extraction.
    fn init_main_content_extraction(&mut self) -> bool;

    /// Extracts the main content from a serialised view hierarchy. Returns the
    /// ids of the content nodes.
    fn extract_main_content(&mut self, serialized_view_hierarchy: &[u8]) -> Option<Vec<i32>>;

    /// Initialises OCR.
    fn init_ocr(&mut self) -> bool;

    /// Sets OCR light mode.
    fn set_ocr_light_mode(&mut self, enabled: bool);

    /// Returns the largest image dimension that OCR accepts.
    fn get_max_image_dimension(&mut self) -> u32;

    /// Performs OCR on `image`. The image is expected to be non-empty and to
    /// draw something.
    fn perform_ocr(&mut self, image: &Bitmap) -> Option<VisualAnnotation>;
}
