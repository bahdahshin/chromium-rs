// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/data_decoder/public/cpp/decode_image.{h,cc}`: helpers that
//! decode an image or an animation with the Data Decoder service.
//!
//! The isolated functions make their own [`DataDecoder`], which lives until the
//! callback has run. The other functions use the `DataDecoder` that the caller
//! gives. In each case the callback runs exactly once: with the reply, or with
//! the null result when the decoder disconnects first.
//!
//! Differences from the C++:
//! - The callback of [`DecodeImageCallback`] gets the mojom `BitmapN32`, and
//!   `None` where the C++ gets the null `SkBitmap`. The C++ turns the mojom
//!   struct into an `SkBitmap` with the Skia struct traits, which are not in
//!   this slice.
//! - `desired_image_frame_size` is the mojom `gfx::Size`, which is the type the
//!   mojom message carries.
//! - `DataDecoder` does not expose its task queue, so the functions take the
//!   queue for the pipe to the image decoder.
//! - `max_size_in_bytes` is sent as the `int64` of the mojom message, as the
//!   C++ implicit conversion sends it.
//! - The encoded bytes are copied into the request, as the mojo message copies
//!   them.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Remote};
use chromium_mojom::services::data_decoder::public::mojom::image_decoder::{
    AnimationFrame, ImageCodec, ImageDecoder,
};
use chromium_mojom::skia::public::mojom::bitmap::BitmapN32;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Size as MojomSize;
use services_device_s3::data_decoder::DataDecoder;

/// `kDefaultMaxSizeInBytes`: 128 MiB.
pub const DEFAULT_MAX_SIZE_IN_BYTES: u64 = 128 * 1024 * 1024;

/// `DecodeImageCallback`. It gets the decoded image, or `None` on failure.
pub type DecodeImageCallback = Box<dyn FnOnce(Option<BitmapN32>)>;

/// `mojom::ImageDecoder::DecodeAnimationCallback`. It gets the frames, which
/// are empty on failure.
pub type DecodeAnimationCallback = Box<dyn FnOnce(Vec<AnimationFrame>)>;

/// The arguments of `DecodeImage` and `DecodeImageIsolated`.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodeImageRequest {
    /// `encoded_bytes`.
    pub encoded_bytes: Vec<u8>,
    /// `codec`.
    pub codec: ImageCodec,
    /// `shrink_to_fit`.
    pub shrink_to_fit: bool,
    /// `max_size_in_bytes`.
    pub max_size_in_bytes: u64,
    /// `desired_image_frame_size`: the frame closest to it is chosen. An empty
    /// size chooses the smallest frame.
    pub desired_image_frame_size: MojomSize,
}

/// `DecodeImageIsolated`: decodes with a new `DataDecoder`, which is kept alive
/// until `callback` has run.
pub fn decode_image_isolated(
    queue: &TaskQueue,
    request: DecodeImageRequest,
    callback: DecodeImageCallback,
) {
    let data_decoder = Rc::new(DataDecoder::new(queue.clone()));
    let keep_alive = data_decoder.clone();
    let wrapped: DecodeImageCallback = Box::new(move |bitmap| {
        callback(bitmap);
        drop(keep_alive);
    });
    decode_image_using_service_process(&data_decoder, queue, request, wrapped);
}

/// `DecodeImage`: decodes with `data_decoder`, which may be shared with other
/// operations.
pub fn decode_image(
    data_decoder: &DataDecoder,
    queue: &TaskQueue,
    request: DecodeImageRequest,
    callback: DecodeImageCallback,
) {
    decode_image_using_service_process(data_decoder, queue, request, callback);
}

/// `DecodeAnimationIsolated`: decodes with a new `DataDecoder`, which is kept
/// alive until `callback` has run.
pub fn decode_animation_isolated(
    queue: &TaskQueue,
    encoded_bytes: Vec<u8>,
    shrink_to_fit: bool,
    max_size_in_bytes: u64,
    callback: DecodeAnimationCallback,
) {
    let data_decoder = Rc::new(DataDecoder::new(queue.clone()));
    let keep_alive = data_decoder.clone();
    let wrapped: DecodeAnimationCallback = Box::new(move |frames| {
        callback(frames);
        drop(keep_alive);
    });
    decode_animation(
        &data_decoder,
        queue,
        encoded_bytes,
        shrink_to_fit,
        max_size_in_bytes,
        wrapped,
    );
}

/// `DecodeAnimation`: decodes with `data_decoder`, which may be shared with
/// other operations.
pub fn decode_animation(
    data_decoder: &DataDecoder,
    queue: &TaskQueue,
    encoded_bytes: Vec<u8>,
    shrink_to_fit: bool,
    max_size_in_bytes: u64,
    callback: DecodeAnimationCallback,
) {
    let decoder = bind_image_decoder(data_decoder, queue);

    // `callback` runs once: from the reply, or from the disconnect handler if
    // the decoder goes away first. Both share the callback, which is taken.
    let slot: Rc<RefCell<Option<DecodeAnimationCallback>>> = Rc::new(RefCell::new(Some(callback)));
    let on_disconnect = slot.clone();
    decoder.set_disconnect_handler(move || {
        let callback = on_disconnect.borrow_mut().take();
        if let Some(callback) = callback {
            callback(Vec::new());
        }
    });

    let keep_alive = decoder.clone();
    decoder.call(move |image_decoder| {
        image_decoder.decode_animation(
            encoded_bytes,
            shrink_to_fit,
            // The uint64 is sent as the int64 of the mojom message.
            max_size_in_bytes as i64,
            Box::new(move |frames| {
                // The reply owns the decoder until it has run.
                let _decoder = keep_alive;
                let callback = slot.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(frames);
                }
            }),
        );
    });
}

/// `DecodeImageUsingServiceProcess`.
fn decode_image_using_service_process(
    data_decoder: &DataDecoder,
    queue: &TaskQueue,
    request: DecodeImageRequest,
    callback: DecodeImageCallback,
) {
    let decoder = bind_image_decoder(data_decoder, queue);

    // `callback` runs once: from the reply, or from the disconnect handler if
    // the decoder goes away first. Both share the callback, which is taken.
    let slot: Rc<RefCell<Option<DecodeImageCallback>>> = Rc::new(RefCell::new(Some(callback)));
    let on_disconnect = slot.clone();
    decoder.set_disconnect_handler(move || {
        let callback = on_disconnect.borrow_mut().take();
        if let Some(callback) = callback {
            callback(None);
        }
    });

    let DecodeImageRequest {
        encoded_bytes,
        codec,
        shrink_to_fit,
        max_size_in_bytes,
        desired_image_frame_size,
    } = request;
    let desired = desired_image_frame_size;
    let keep_alive = decoder.clone();
    decoder.call(move |image_decoder| {
        image_decoder.decode_image(
            encoded_bytes,
            codec,
            shrink_to_fit,
            // The uint64 is sent as the int64 of the mojom message.
            max_size_in_bytes as i64,
            desired,
            Box::new(move |bitmap| {
                // The reply owns the decoder until it has run.
                let _decoder = keep_alive;
                let callback = slot.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(bitmap);
                }
            }),
        );
    });
}

/// `data_decoder->GetService()->BindImageDecoder(decoder.BindNewPipeAndPassReceiver())`.
fn bind_image_decoder(
    data_decoder: &DataDecoder,
    queue: &TaskQueue,
) -> Rc<Remote<dyn ImageDecoder>> {
    let decoder = data_decoder.with_service(|service| {
        let (pending, receiver) = pipe::<dyn ImageDecoder>(queue);
        service.call(move |service| service.bind_image_decoder(receiver));
        pending.bind()
    });
    Rc::new(decoder)
}

#[cfg(test)]
mod tests;
