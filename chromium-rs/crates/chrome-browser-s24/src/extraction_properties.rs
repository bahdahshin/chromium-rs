// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The settings of an image extraction of the image writer extension API.
//!
//! Port of `chrome/browser/extensions/api/image_writer_private/extraction_properties.{h,cc}`.
//! The C++ callbacks are `base::OnceCallback` and `base::RepeatingCallback`;
//! here they are boxed or reference-counted closures, and an unset callback is
//! `None` (the C++ null callback).

use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The callback that gets the path of an opened file.
pub type OpenCallback = Box<dyn FnOnce(&Path)>;

/// The callback that gets the message of a failure.
pub type FailureCallback = Box<dyn FnOnce(&str)>;

/// `ExtractionProperties`: where to extract an image from, and what to call.
#[derive(Default)]
pub struct ExtractionProperties {
    /// `image_path`.
    pub image_path: PathBuf,
    /// `temp_dir_path`.
    pub temp_dir_path: PathBuf,
    /// `open_callback`: called with the path of the extracted file.
    pub open_callback: Option<OpenCallback>,
    /// `complete_callback`.
    pub complete_callback: Option<Box<dyn FnOnce()>>,
    /// `failure_callback`: called with the error message.
    pub failure_callback: Option<FailureCallback>,
    /// `progress_callback`: called many times with (progress, total).
    pub progress_callback: Option<Rc<dyn Fn(i64, i64)>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn default_has_empty_paths_and_no_callbacks() {
        let properties = ExtractionProperties::default();
        assert!(properties.image_path.as_os_str().is_empty());
        assert!(properties.temp_dir_path.as_os_str().is_empty());
        assert!(properties.open_callback.is_none());
        assert!(properties.complete_callback.is_none());
        assert!(properties.failure_callback.is_none());
        assert!(properties.progress_callback.is_none());
    }

    #[test]
    fn callbacks_keep_what_they_capture() {
        let seen = Rc::new(Cell::new(0));
        let sink = Rc::clone(&seen);
        let properties = ExtractionProperties {
            progress_callback: Some(Rc::new(move |done, total| {
                sink.set(done + total);
            })),
            ..ExtractionProperties::default()
        };
        if let Some(callback) = &properties.progress_callback {
            callback(3, 4);
        }
        assert_eq!(seen.get(), 7);
    }
}
