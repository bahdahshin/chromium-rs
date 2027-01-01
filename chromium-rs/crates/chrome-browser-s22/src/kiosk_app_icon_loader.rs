// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/kiosk_app_icon_loader.{h,cc}`.
//!
//! Loads a locally stored icon file and decodes it. A new loader is made for
//! each request.
//!
//! The C++ reads the file on a thread pool, then decodes it with the Data
//! Decoder service and replies on the UI thread. Here the file is read on a
//! background thread, and the decoding starts on the UI thread, where the
//! decoder's task queue is.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::ipc::constants::kChannelMaximumMessageSize;
use chromium_mojom::services::data_decoder::public::mojom::image_decoder::ImageCodec;
use chromium_mojom::skia::public::mojom::bitmap::BitmapN32;
use chromium_mojom::skia::public::mojom::image_info::AlphaType as MojomAlphaType;
use services_device_s6::decode_image::{decode_image_isolated, DecodeImageRequest};
use third_party_api::skia::{AlphaType, Bitmap, ImageInfo, N32};
use ui_gfx_s1::image_skia::ImageSkia;

use crate::background::post_task_and_reply;

/// The callback of [`KioskAppIconLoader::start`]. It gets the icon, or `None`
/// on an error.
pub type ResultCallback = Box<dyn FnOnce(Option<ImageSkia>)>;

/// `CreateResultFromBitmap`: an image of the decoded bitmap. A null bitmap gives
/// `None`. The image is made thread safe, as in C++.
fn create_result_from_bitmap(bitmap: Option<Bitmap>) -> Option<ImageSkia> {
    let bitmap = bitmap?;
    if bitmap.is_null() {
        return None;
    }
    let mut image = ImageSkia::create_from_1x_bitmap(bitmap)?;
    image.make_thread_safe();
    Some(image)
}

/// The conversion of a decoded mojom `BitmapN32` to a Skia bitmap, as the
/// C++ `SkBitmap` struct traits do. `None` if the data does not fit the image.
pub fn bitmap_from_mojom(bitmap: BitmapN32) -> Option<Bitmap> {
    let image_info = &bitmap.image_info;
    let alpha_type = match image_info.alpha_type {
        MojomAlphaType::UNKNOWN => AlphaType::Unknown,
        MojomAlphaType::ALPHA_TYPE_OPAQUE => AlphaType::Opaque,
        MojomAlphaType::PREMUL => AlphaType::Premul,
        MojomAlphaType::UNPREMUL => AlphaType::Unpremul,
    };
    let info = ImageInfo {
        width: i32::try_from(image_info.width).ok()?,
        height: i32::try_from(image_info.height).ok()?,
        color_type: N32,
        alpha_type,
        color_space: None,
    };
    let row_bytes = info.min_row_bytes()?;
    Bitmap::from_pixels(info, row_bytes, bitmap.pixel_data)
}

/// Reads the icon file. `None` if it cannot be read. Runs on a background
/// thread.
fn load_icon_file(icon_path: &Path) -> Option<Vec<u8>> {
    std::fs::read(icon_path).ok()
}

/// Loads locally stored icon data and decodes it.
///
/// The callback is not called when the loader is dropped before the reply.
/// A loader can be started only once.
pub struct KioskAppIconLoader {
    /// `started_`.
    started: bool,
    /// The owner of the weak reference that the reply holds. Dropping the
    /// loader drops it, which cancels the reply, as the C++ `WeakPtr` does.
    liveness: Rc<()>,
}

impl Default for KioskAppIconLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl KioskAppIconLoader {
    /// `KioskAppIconLoader()`.
    pub fn new() -> Self {
        Self {
            started: false,
            liveness: Rc::new(()),
        }
    }

    /// `Start(icon_path, callback)`: starts loading `icon_path`, then decoding
    /// the icon. `callback` gets `None` on an error. It does not run when this
    /// loader is dropped first.
    ///
    /// `queue` is the task queue of the UI thread. Calling this twice panics,
    /// as the C++ `CHECK(!started_)` does.
    pub fn start(&mut self, queue: &TaskQueue, icon_path: PathBuf, callback: ResultCallback) {
        assert!(!self.started, "CHECK(!started_)");
        self.started = true;

        let alive = Rc::downgrade(&self.liveness);
        let decode_queue = queue.clone();
        post_task_and_reply(
            queue,
            move || load_icon_file(&icon_path),
            move |data| {
                if alive.upgrade().is_none() {
                    return;
                }
                let Some(data) = data else {
                    callback(None);
                    return;
                };
                let request = DecodeImageRequest {
                    encoded_bytes: data,
                    codec: ImageCodec::kDefault,
                    shrink_to_fit: false,
                    max_size_in_bytes: u64::from(kChannelMaximumMessageSize),
                    desired_image_frame_size: Default::default(),
                };
                let decoded_alive = alive.clone();
                decode_image_isolated(
                    &decode_queue,
                    request,
                    Box::new(move |bitmap: Option<BitmapN32>| {
                        if decoded_alive.upgrade().is_none() {
                            return;
                        }
                        let bitmap = bitmap.and_then(bitmap_from_mojom);
                        callback(create_result_from_bitmap(bitmap));
                    }),
                );
            },
        );
    }
}
