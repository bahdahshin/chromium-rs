// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/camera_roll_thumbnail_decoder_impl_unittest.cc`.
//!
//! The C++ `FakeDecoderDelegate` is written here. It keeps the callback of each
//! request by its key, and runs it when the test completes or fails the request.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s7::camera_roll_item::CameraRollItem;
use chromeos_ash_s8::phonehub::camera_roll_thumbnail_decoder::{
    BatchDecodeResult, CameraRollThumbnailDecoder,
};
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::{
    CameraRollItem as CameraRollItemProto, CameraRollItemMetadata, CameraRollItemThumbnail,
    CameraRollItemThumbnail_Format, FetchCameraRollItemsResponse,
};
use third_party_api::skia::{AlphaType, Bitmap, ImageInfo, N32};
use ui_gfx_s1::image::Image;

use super::{CameraRollThumbnailDecoderImpl, DecodeRequest, DecoderDelegate};

/// `PopulateItemProto`.
fn populate_item(key: &str) -> CameraRollItemProto {
    CameraRollItemProto {
        metadata: Some(CameraRollItemMetadata {
            key: key.to_owned(),
            mime_type: "image/png".to_owned(),
            last_modified_millis: 123_456_789,
            file_size_bytes: 123_456_789,
            ..Default::default()
        }),
        thumbnail: Some(CameraRollItemThumbnail {
            format: CameraRollItemThumbnail_Format::JPEG,
            data: b"encoded_thumbnail_data".to_vec(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A 1x1 image, which is not empty.
fn test_thumbnail() -> Image {
    let info = ImageInfo {
        width: 1,
        height: 1,
        color_type: N32,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    let bitmap = Bitmap::from_pixels(info, 4, vec![0; 4]).expect("valid 1x1 bitmap");
    Image::create_from_1x_bitmap(bitmap).expect("valid image")
}

/// `CreateItem`: an item with an existing thumbnail.
fn create_item(key: &str) -> CameraRollItem {
    let metadata = CameraRollItemMetadata {
        key: key.to_owned(),
        mime_type: "image/png".to_owned(),
        last_modified_millis: 123_456_789,
        file_size_bytes: 123_456_789,
        ..Default::default()
    };
    CameraRollItem::new(metadata, test_thumbnail())
}

/// `VerifyMetadataEqual`.
fn verify_metadata_equal(expected: &CameraRollItemMetadata, actual: &CameraRollItemMetadata) {
    assert_eq!(expected.key, actual.key);
    assert_eq!(expected.mime_type, actual.mime_type);
    assert_eq!(expected.last_modified_millis, actual.last_modified_millis);
    assert_eq!(expected.file_size_bytes, actual.file_size_bytes);
}

type DecodeCallback = Box<dyn FnOnce(Image)>;

/// `FakeDecoderDelegate`. The handle can be cloned: the decoder owns one copy, and
/// the test completes the requests through the other.
#[derive(Clone, Default)]
struct FakeDecoderDelegate(Rc<RefCell<BTreeMap<String, DecodeCallback>>>);

impl FakeDecoderDelegate {
    /// `CompleteRequest`: decodes to a 1x1 image.
    fn complete_request(&self, key: &str) {
        let callback = self.0.borrow_mut().remove(key).expect("a pending request");
        callback(test_thumbnail());
    }

    /// `FailRequest`: the decoded bitmap is empty.
    fn fail_request(&self, key: &str) {
        let callback = self.0.borrow_mut().remove(key).expect("a pending request");
        callback(Image::default());
    }

    /// `CompleteAllRequests`.
    fn complete_all_requests(&self) {
        let pending = std::mem::take(&mut *self.0.borrow_mut());
        for (_, callback) in pending {
            callback(test_thumbnail());
        }
    }
}

impl DecoderDelegate for FakeDecoderDelegate {
    fn decode_thumbnail(&self, request: &DecodeRequest, callback: DecodeCallback) {
        self.0
            .borrow_mut()
            .insert(request.get_metadata().key.clone(), callback);
    }
}

/// What the test's batch callback saw most recently.
#[derive(Default)]
struct Recorder {
    completed_batch_count: usize,
    last_decode_result: Option<BatchDecodeResult>,
    last_decoded_items: Vec<CameraRollItem>,
}

struct Harness {
    decoder: CameraRollThumbnailDecoderImpl,
    delegate: FakeDecoderDelegate,
    recorder: Rc<RefCell<Recorder>>,
}

impl Harness {
    fn new() -> Self {
        let delegate = FakeDecoderDelegate::default();
        let decoder =
            CameraRollThumbnailDecoderImpl::with_decoder_delegate(Rc::new(delegate.clone()));
        Self {
            decoder,
            delegate,
            recorder: Rc::new(RefCell::new(Recorder::default())),
        }
    }

    /// `BatchDecode`.
    fn batch_decode(&self, response: &FetchCameraRollItemsResponse, current: &[CameraRollItem]) {
        let recorder = self.recorder.clone();
        self.decoder.batch_decode(
            response,
            current,
            Box::new(move |result, items| {
                let mut recorder = recorder.borrow_mut();
                recorder.completed_batch_count += 1;
                recorder.last_decode_result = Some(result);
                recorder.last_decoded_items = items;
            }),
        );
    }

    fn complete_decode_request(&self, key: &str) {
        self.delegate.complete_request(key);
    }

    fn fail_decode_request(&self, key: &str) {
        self.delegate.fail_request(key);
    }

    fn complete_all_decode_requests(&self) {
        self.delegate.complete_all_requests();
    }

    fn completed_batch_count(&self) -> usize {
        self.recorder.borrow().completed_batch_count
    }

    fn last_decode_result(&self) -> BatchDecodeResult {
        self.recorder
            .borrow()
            .last_decode_result
            .expect("a finished batch")
    }

    /// `VerifyDecodedItemsMatchResponse`.
    fn verify_decoded_items_match_response(&self, response: &FetchCameraRollItemsResponse) {
        let count = self.recorder.borrow().last_decoded_items.len();
        assert_eq!(response.items.len(), count);
        for index in 0..count {
            self.verify_decoded_item(index, &response.items[index]);
        }
    }

    /// `VerifyDecodedItem`.
    fn verify_decoded_item(&self, decoded_item_index: usize, input_item: &CameraRollItemProto) {
        let recorder = self.recorder.borrow();
        let decoded_item = &recorder.last_decoded_items[decoded_item_index];
        verify_metadata_equal(input_item.metadata(), decoded_item.metadata());
        assert!(!decoded_item.thumbnail().is_empty());
    }
}

fn response_with(items: Vec<CameraRollItemProto>) -> FetchCameraRollItemsResponse {
    FetchCameraRollItemsResponse {
        items,
        ..Default::default()
    }
}

#[test]
fn batch_decode_with_no_existing_items() {
    let h = Harness::new();
    let response = response_with(vec![
        populate_item("key3"),
        populate_item("key2"),
        populate_item("key1"),
    ]);
    h.batch_decode(&response, &[]);

    h.complete_decode_request("key3");
    h.complete_decode_request("key2");
    assert_eq!(0, h.completed_batch_count());

    // The batch is not added until every request is completed.
    h.complete_decode_request("key1");
    assert_eq!(1, h.completed_batch_count());
    assert_eq!(BatchDecodeResult::Completed, h.last_decode_result());
    h.verify_decoded_items_match_response(&response);
}

#[test]
fn batch_decode_with_out_of_order_completions() {
    let h = Harness::new();
    let response = response_with(vec![
        populate_item("key3"),
        populate_item("key2"),
        populate_item("key1"),
    ]);
    h.batch_decode(&response, &[]);

    h.complete_decode_request("key2");
    h.complete_decode_request("key1");
    h.complete_decode_request("key3");

    assert_eq!(1, h.completed_batch_count());
    assert_eq!(BatchDecodeResult::Completed, h.last_decode_result());
    // The order in which the thumbnails are decoded does not change the final order
    // of the items.
    h.verify_decoded_items_match_response(&response);
}

#[test]
fn batch_decode_with_errors() {
    let h = Harness::new();
    let response = response_with(vec![
        populate_item("key3"),
        populate_item("key2"),
        populate_item("key1"),
    ]);
    h.batch_decode(&response, &[]);

    h.complete_decode_request("key3");
    h.complete_decode_request("key1");
    h.fail_decode_request("key2");

    assert_eq!(1, h.completed_batch_count());
    assert_eq!(BatchDecodeResult::Completed, h.last_decode_result());
    h.verify_decoded_item(0, &response.items[0]);
    h.verify_decoded_item(1, &response.items[2]);
}

#[test]
fn batch_decode_with_missing_thumbnail_data() {
    let h = Harness::new();
    let existing_items = vec![create_item("key2"), create_item("key1")];
    // This is a new item, but its thumbnail data is missing.
    let mut first = populate_item("key3");
    first.thumbnail = None;
    let response = response_with(vec![first, populate_item("key2")]);

    h.batch_decode(&response, &existing_items);
    h.complete_all_decode_requests();

    assert_eq!(1, h.completed_batch_count());
    assert_eq!(BatchDecodeResult::Cancelled, h.last_decode_result());
}

#[test]
fn batch_decode_with_existing_items() {
    let h = Harness::new();
    let existing_items = vec![
        create_item("key3"),
        create_item("key2"),
        create_item("key1"),
    ];
    // Thumbnails are not sent with the proto if an item's data is already available
    // and up to date.
    let mut second = populate_item("key3");
    second.thumbnail = None;
    let mut third = populate_item("key2");
    third.thumbnail = None;
    let response = response_with(vec![populate_item("key4"), second, third]);

    h.batch_decode(&response, &existing_items);
    assert_eq!(0, h.completed_batch_count());

    // Only the thumbnail of the new item needs decoding.
    h.complete_decode_request("key4");
    assert_eq!(1, h.completed_batch_count());
    assert_eq!(BatchDecodeResult::Completed, h.last_decode_result());
    h.verify_decoded_items_match_response(&response);
}

#[test]
fn batch_decode_with_existing_items_in_different_order() {
    let h = Harness::new();
    let existing_items = vec![
        create_item("key3"),
        create_item("key2"),
        create_item("key1"),
    ];
    let mut first = populate_item("key2");
    first.thumbnail = None;
    let mut second = populate_item("key3");
    second.thumbnail = None;
    let mut third = populate_item("key1");
    third.thumbnail = None;
    let response = response_with(vec![first, second, third]);

    h.batch_decode(&response, &existing_items);

    // No more thumbnail decoding is needed, because the items are already available.
    assert_eq!(1, h.completed_batch_count());
    assert_eq!(BatchDecodeResult::Completed, h.last_decode_result());
    h.verify_decoded_items_match_response(&response);
}

#[test]
fn batch_decode_with_in_progress_requests() {
    let h = Harness::new();
    let first_response = response_with(vec![populate_item("key2"), populate_item("key1")]);
    h.batch_decode(&first_response, &[]);
    h.complete_decode_request("key1");

    let second_response = response_with(vec![populate_item("key3"), populate_item("key2")]);
    h.batch_decode(&second_response, &[]);

    // The first in-progress request is cancelled.
    assert_eq!(1, h.completed_batch_count());
    assert_eq!(BatchDecodeResult::Cancelled, h.last_decode_result());

    h.complete_all_decode_requests();
    assert_eq!(2, h.completed_batch_count());
    assert_eq!(BatchDecodeResult::Completed, h.last_decode_result());
    h.verify_decoded_items_match_response(&second_response);
}
