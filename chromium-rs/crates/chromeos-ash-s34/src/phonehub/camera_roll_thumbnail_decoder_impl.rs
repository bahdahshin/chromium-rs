// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/camera_roll_thumbnail_decoder_impl.h`
//! and `.cc`: decodes the thumbnails of a `FetchCameraRollItemsResponse` in one
//! batch.
//!
//! ## Differences from the C++
//!
//! - The C++ `DecoderDelegate` decodes with the Mojo data decoder service, which is
//!   in no crate. [`PngDecoderDelegate`] decodes PNG bytes with
//!   `ui_gfx_s1::image::Image`. JPEG and WebP thumbnails come out empty, as the
//!   failed decodes do in the C++.
//! - The delegate gives back the decoded `Image`, not an `SkBitmap`. The conversion
//!   that `CompleteWithDecodedBitmap` does is done in the delegate.
//! - The delegate gets the request, as in the C++, so a fake can tell the requests
//!   apart by their keys.
//! - `base::WeakPtr` invalidation is a generation number. A callback from an
//!   earlier batch does nothing when it arrives.
//! - The C++ error log for thumbnails that cannot be decoded is not written.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chromeos_ash_s7::camera_roll_item::CameraRollItem;
use chromeos_ash_s8::phonehub::camera_roll_thumbnail_decoder::{
    BatchDecodeResult, CameraRollThumbnailDecoder,
};
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::{
    CameraRollItem as CameraRollItemProto, CameraRollItemMetadata, FetchCameraRollItemsResponse,
};
use ui_gfx_s1::image::Image;

/// Callback of a batch: the result and the decoded items.
type BatchDecodeCallback = Box<dyn FnOnce(BatchDecodeResult, Vec<CameraRollItem>)>;

/// A pending request to decode the thumbnail of a camera roll item.
/// `CameraRollThumbnailDecoderImpl::DecodeRequest`.
#[derive(Clone)]
pub struct DecodeRequest {
    item_proto: CameraRollItemProto,
    decoded_thumbnail: Image,
    is_completed: bool,
}

impl DecodeRequest {
    /// `DecodeRequest(item_proto)`.
    pub fn new(item_proto: CameraRollItemProto) -> Self {
        DecodeRequest {
            item_proto,
            decoded_thumbnail: Image::default(),
            is_completed: false,
        }
    }

    /// `GetMetadata()`.
    pub fn get_metadata(&self) -> &CameraRollItemMetadata {
        self.item_proto.metadata()
    }

    /// `CompleteWithDecodedBitmap`. The delegate has already made the image from
    /// the decoded bitmap. An empty image is kept as empty.
    pub fn complete_with_decoded_image(&mut self, image: Image) {
        self.decoded_thumbnail = image;
        self.is_completed = true;
    }

    /// `CompleteWithExistingImage`.
    pub fn complete_with_existing_image(&mut self, image: Image) {
        self.decoded_thumbnail = image;
        self.is_completed = true;
    }

    /// `is_completed()`.
    pub fn is_completed(&self) -> bool {
        self.is_completed
    }

    /// `GetEncodedThumbnail()`: the raw bytes of the thumbnail, empty when the
    /// phone did not send one.
    pub fn get_encoded_thumbnail(&self) -> &[u8] {
        &self.item_proto.thumbnail().data
    }

    /// `decoded_thumbnail()`: empty until the request is completed.
    pub fn decoded_thumbnail(&self) -> &Image {
        &self.decoded_thumbnail
    }
}

/// `CameraRollThumbnailDecoderImpl::DecoderDelegate`: decodes the thumbnail of one
/// request. Replaced by a fake in the tests.
pub trait DecoderDelegate {
    /// `DecodeThumbnail`. `callback` gets the decoded image, or an empty image when
    /// the bytes cannot be decoded. The callback may run before this returns.
    fn decode_thumbnail(&self, request: &DecodeRequest, callback: Box<dyn FnOnce(Image)>);
}

/// The default delegate. It decodes PNG bytes.
#[derive(Debug, Default)]
pub struct PngDecoderDelegate;

impl DecoderDelegate for PngDecoderDelegate {
    fn decode_thumbnail(&self, request: &DecodeRequest, callback: Box<dyn FnOnce(Image)>) {
        callback(Image::create_from_1x_png_bytes(
            request.get_encoded_thumbnail(),
        ));
    }
}

/// The state of a batch. It is shared with the callbacks of the delegate.
#[derive(Default)]
struct State {
    pending_requests: Vec<DecodeRequest>,
    pending_callback: Option<BatchDecodeCallback>,
    /// Increased by every cancel. Callbacks of an older generation do nothing.
    generation: u64,
}

/// `CameraRollThumbnailDecoderImpl`.
pub struct CameraRollThumbnailDecoderImpl {
    decoder_delegate: Rc<dyn DecoderDelegate>,
    state: Rc<RefCell<State>>,
}

impl Default for CameraRollThumbnailDecoderImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl CameraRollThumbnailDecoderImpl {
    /// `CameraRollThumbnailDecoderImpl()`, with the default delegate.
    pub fn new() -> Self {
        Self::with_decoder_delegate(Rc::new(PngDecoderDelegate))
    }

    /// A decoder that decodes with `decoder_delegate`.
    pub fn with_decoder_delegate(decoder_delegate: Rc<dyn DecoderDelegate>) -> Self {
        CameraRollThumbnailDecoderImpl {
            decoder_delegate,
            state: Rc::new(RefCell::new(State::default())),
        }
    }

    /// `CancelPendingRequests`. The pending callback runs with `kCancelled` and no
    /// items. No borrow is held while it runs.
    fn cancel_pending_requests(&self) {
        let callback = {
            let mut state = self.state.borrow_mut();
            state.generation += 1;
            state.pending_requests.clear();
            state.pending_callback.take()
        };
        if let Some(callback) = callback {
            callback(BatchDecodeResult::Cancelled, Vec::new());
        }
    }
}

/// `OnThumbnailDecoded`, called from a delegate callback of `generation`.
fn on_thumbnail_decoded(
    state: &Rc<RefCell<State>>,
    generation: u64,
    metadata: &CameraRollItemMetadata,
    image: Image,
) {
    {
        let mut state = state.borrow_mut();
        if state.generation != generation {
            return;
        }
        let Some(request) = state
            .pending_requests
            .iter_mut()
            .find(|request| request.get_metadata().key == metadata.key)
        else {
            return;
        };
        request.complete_with_decoded_image(image);
    }
    check_pending_thumbnail_requests(state);
}

/// `CheckPendingThumbnailRequests`: when every request is completed, the pending
/// callback gets the new items. Nothing is run while a borrow is held.
fn check_pending_thumbnail_requests(state: &Rc<RefCell<State>>) {
    let finished = {
        let mut state = state.borrow_mut();
        if state
            .pending_requests
            .iter()
            .any(|request| !request.is_completed())
        {
            return;
        }
        // Thumbnails that cannot be decoded are left out of the new items.
        let new_items: Vec<CameraRollItem> = state
            .pending_requests
            .iter()
            .filter(|request| !request.decoded_thumbnail().is_empty())
            .map(|request| {
                CameraRollItem::new(
                    request.get_metadata().clone(),
                    request.decoded_thumbnail().clone(),
                )
            })
            .collect();
        state.pending_requests.clear();
        state
            .pending_callback
            .take()
            .map(|callback| (callback, new_items))
    };
    if let Some((callback, new_items)) = finished {
        callback(BatchDecodeResult::Completed, new_items);
    }
}

impl CameraRollThumbnailDecoder<CameraRollItem> for CameraRollThumbnailDecoderImpl {
    /// `BatchDecode`.
    fn batch_decode(
        &self,
        response: &FetchCameraRollItemsResponse,
        current_items: &[CameraRollItem],
        callback: BatchDecodeCallback,
    ) {
        self.cancel_pending_requests();
        {
            let mut state = self.state.borrow_mut();
            for item_proto in &response.items {
                state
                    .pending_requests
                    .push(DecodeRequest::new(item_proto.clone()));
            }
            state.pending_callback = Some(callback);
        }

        // A later item with the same key replaces an earlier one, as the C++ map
        // assignment does.
        let mut existing_thumbnail_map: HashMap<String, Image> = HashMap::new();
        for item in current_items {
            existing_thumbnail_map.insert(item.metadata().key.clone(), item.thumbnail().clone());
        }

        let generation = self.state.borrow().generation;
        let mut index = 0;
        loop {
            // The delegate may complete requests while it runs, so the list is
            // read again for every index. No borrow is held while the delegate runs.
            let next = self.state.borrow().pending_requests.get(index).cloned();
            let Some(request) = next else {
                break;
            };
            index += 1;

            if !request.get_encoded_thumbnail().is_empty() {
                // The phone sent the thumbnail, because the item is new or changed.
                let weak = Rc::downgrade(&self.state);
                let callback_metadata = request.get_metadata().clone();
                self.decoder_delegate.decode_thumbnail(
                    &request,
                    Box::new(move |image| {
                        if let Some(state) = weak.upgrade() {
                            on_thumbnail_decoded(&state, generation, &callback_metadata, image);
                        }
                    }),
                );
            } else if let Some(existing) = existing_thumbnail_map.get(&request.get_metadata().key) {
                // An item that has not changed has its thumbnail already decoded.
                let mut state = self.state.borrow_mut();
                if let Some(request) = state.pending_requests.get_mut(index - 1) {
                    request.complete_with_existing_image(existing.clone());
                }
            } else {
                // No thumbnail for this item, and the phone did not send one. The
                // response is outdated. It is ignored until the next response.
                self.cancel_pending_requests();
                return;
            }
        }

        // Every request may already be completed at this point.
        check_pending_thumbnail_requests(&self.state);
    }
}

#[cfg(test)]
mod tests;
