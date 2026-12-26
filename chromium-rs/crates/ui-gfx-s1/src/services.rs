// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Services that the image code uses but that are not ported here.
//!
//! The C++ calls `skia::ImageOperations::Resize` and `gfx::PNGCodec`, which are
//! free functions. Skia does the resampling, and libpng does the PNG coding, so
//! both are traits here. The application installs one implementation of each
//! for the current thread, once. Images use the installed ones when they scale
//! or decode, as the C++ does. Nothing is installed by default.

use std::cell::RefCell;
use std::rc::Rc;

use third_party_api::skia::{Bitmap, ImageCodec};

/// `skia::ImageOperations::Resize` with `RESIZE_LANCZOS3`. Skia does the
/// resampling.
pub trait ImageResizer {
    /// Returns a copy of `bitmap` scaled to `width` by `height`, as N32. `None`
    /// if the resize fails.
    fn resize_lanczos3(&self, bitmap: &Bitmap, width: i32, height: i32) -> Option<Bitmap>;
}

thread_local! {
    static IMAGE_RESIZER: RefCell<Option<Rc<dyn ImageResizer>>> = const { RefCell::new(None) };
    static PNG_CODEC: RefCell<Option<Rc<dyn ImageCodec>>> = const { RefCell::new(None) };
}

/// Installs the resizer that images use on this thread. `None` removes it.
/// Returns the one that was installed before.
pub fn set_image_resizer(resizer: Option<Rc<dyn ImageResizer>>) -> Option<Rc<dyn ImageResizer>> {
    IMAGE_RESIZER.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), resizer))
}

/// Installs the PNG codec that images use on this thread. `None` removes it.
/// Returns the one that was installed before.
pub fn set_png_codec(codec: Option<Rc<dyn ImageCodec>>) -> Option<Rc<dyn ImageCodec>> {
    PNG_CODEC.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), codec))
}

/// The installed resizer, if any.
pub(crate) fn image_resizer() -> Option<Rc<dyn ImageResizer>> {
    IMAGE_RESIZER.with(|cell| cell.borrow().clone())
}

/// The installed PNG codec, if any.
pub(crate) fn png_codec() -> Option<Rc<dyn ImageCodec>> {
    PNG_CODEC.with(|cell| cell.borrow().clone())
}
