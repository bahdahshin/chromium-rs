// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `thumbnail_image.rs`, ported from `thumbnail_image_unittest.cc`.
//!
//! The C++ tests wait in a `RunLoop`. Here the [`TaskQueue`] runs until the
//! background thread has posted its reply. The codec is a fake that stores the
//! pixels unchanged, so the tests check the flow of the notifications and not
//! the JPEG data.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use chromium_base::task::TaskQueue;
use third_party_api::skia::{Bitmap, ImageInfo};
use ui_gfx_s1::geometry::Size;
use ui_gfx_s1::image_skia::ImageSkia;

use crate::thumbnail_image::{
    compress_bitmap, crop_preview_image, uncompress_image, CaptureReadiness,
    CompressedThumbnailData, Delegate, DelegateSlot, ThumbnailCodec, ThumbnailImage,
};

const TEST_BITMAP_WIDTH: i32 = 200;
const TEST_BITMAP_HEIGHT: i32 = 123;

/// The magic bytes at the start of the data of [`FakeCodec`].
const FAKE_MAGIC: &[u8] = b"FAKEJPEG";

/// Stores the pixels unchanged, after a header with the size.
struct FakeCodec;

impl ThumbnailCodec for FakeCodec {
    fn encode(&self, bitmap: &Bitmap, _quality: i32) -> Option<Vec<u8>> {
        if bitmap.is_null() {
            return None;
        }
        let mut out = FAKE_MAGIC.to_vec();
        out.extend_from_slice(&bitmap.width().to_le_bytes());
        out.extend_from_slice(&bitmap.height().to_le_bytes());
        out.extend_from_slice(bitmap.pixels());
        Some(out)
    }

    fn decode(&self, data: &[u8]) -> Bitmap {
        let Some(header) = data.get(..FAKE_MAGIC.len() + 8) else {
            return Bitmap::default();
        };
        if header.get(..FAKE_MAGIC.len()) != Some(FAKE_MAGIC) {
            return Bitmap::default();
        }
        let read_i32 = |at: usize| -> Option<i32> {
            let bytes: [u8; 4] = header.get(at..at + 4)?.try_into().ok()?;
            Some(i32::from_le_bytes(bytes))
        };
        let (Some(width), Some(height)) = (read_i32(8), read_i32(12)) else {
            return Bitmap::default();
        };
        let info = ImageInfo::n32_premul(width, height);
        let Some(row_bytes) = info.min_row_bytes() else {
            return Bitmap::default();
        };
        let pixels = data.get(header.len()..).unwrap_or_default().to_vec();
        Bitmap::from_pixels(info, row_bytes, pixels).unwrap_or_default()
    }
}

/// `CreateBitmap`: a zeroed 32-bit bitmap.
fn create_bitmap(width: i32, height: i32) -> Bitmap {
    Bitmap::new(ImageInfo::n32_premul(width, height)).unwrap_or_default()
}

/// A flag that the tests set from a callback, and read.
#[derive(Clone, Default)]
struct CallbackWaiter {
    called: Rc<Cell<bool>>,
}

impl CallbackWaiter {
    fn callback(&self) -> impl Fn() + 'static {
        let called = Rc::clone(&self.called);
        move || called.set(true)
    }

    fn called(&self) -> bool {
        self.called.get()
    }

    fn reset(&self) {
        self.called.set(false);
    }

    /// Runs the queue until the callback has been called.
    fn wait(&self, queue: &TaskQueue) {
        wait_until(queue, || self.called());
    }
}

/// Runs the queue until `done` is true. Fails the test if no task of another
/// thread arrives for 10 seconds.
fn wait_until(queue: &TaskQueue, done: impl Fn() -> bool) {
    loop {
        queue.run_until_idle();
        if done() {
            return;
        }
        assert!(
            queue.run_until_remote_task(Duration::from_secs(10)),
            "no reply came from the background thread"
        );
    }
}

/// The delegate of the tests. It records the observed state.
#[derive(Default)]
struct StubDelegate {
    is_being_observed: Cell<bool>,
    slot: DelegateSlot,
}

impl Delegate for StubDelegate {
    fn thumbnail_image_being_observed_changed(&self, is_being_observed: bool) {
        self.is_being_observed.set(is_being_observed);
    }

    fn thumbnail_slot(&self) -> &DelegateSlot {
        &self.slot
    }
}

/// A delegate that does nothing, used where the test does not observe it.
#[derive(Default)]
struct NoopDelegate {
    slot: DelegateSlot,
}

impl Delegate for NoopDelegate {
    fn thumbnail_image_being_observed_changed(&self, _is_being_observed: bool) {}

    fn thumbnail_slot(&self) -> &DelegateSlot {
        &self.slot
    }
}

/// A fixture with a delegate, a queue and the fake codec.
struct Fixture {
    delegate: Rc<StubDelegate>,
    queue: TaskQueue,
}

impl Fixture {
    fn new() -> Self {
        Self {
            delegate: Rc::new(StubDelegate::default()),
            queue: TaskQueue::default(),
        }
    }

    fn image(&self) -> Rc<ThumbnailImage> {
        let delegate: Rc<dyn Delegate> = self.delegate.clone();
        ThumbnailImage::new(&delegate, None, &self.queue, Arc::new(FakeCodec))
    }

    fn is_being_observed(&self) -> bool {
        self.delegate.is_being_observed.get()
    }
}

#[test]
fn add_remove_subscriber() {
    let fixture = Fixture::new();
    let image = fixture.image();
    assert!(!fixture.is_being_observed());

    let subscription = image.subscribe();
    assert!(fixture.is_being_observed());

    drop(subscription);
    assert!(!fixture.is_being_observed());
}

#[test]
fn add_remove_multiple_observers() {
    let fixture = Fixture::new();
    let image = fixture.image();
    assert!(!fixture.is_being_observed());

    let subscription1 = image.subscribe();
    assert!(fixture.is_being_observed());

    let subscription2 = image.subscribe();
    assert!(fixture.is_being_observed());

    drop(subscription1);
    assert!(fixture.is_being_observed());

    drop(subscription2);
    assert!(!fixture.is_being_observed());
}

#[test]
fn assign_sk_bitmap_notifies_observers() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription1 = image.subscribe();
    let subscription2 = image.subscribe();

    let waiter1 = CallbackWaiter::default();
    subscription1.set_uncompressed_image_callback({
        let callback = waiter1.callback();
        move |_: ImageSkia| callback()
    });

    let waiter2 = CallbackWaiter::default();
    subscription2.set_uncompressed_image_callback({
        let callback = waiter2.callback();
        move |_: ImageSkia| callback()
    });

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);

    waiter1.wait(&fixture.queue);
    waiter2.wait(&fixture.queue);
    assert!(waiter1.called());
    assert!(waiter2.called());
}

#[test]
fn assign_sk_bitmap_notifies_observers_again() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription1 = image.subscribe();
    let subscription2 = image.subscribe();

    let waiter1 = CallbackWaiter::default();
    subscription1.set_uncompressed_image_callback({
        let callback = waiter1.callback();
        move |_: ImageSkia| callback()
    });

    let waiter2 = CallbackWaiter::default();
    subscription2.set_uncompressed_image_callback({
        let callback = waiter2.callback();
        move |_: ImageSkia| callback()
    });

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);

    waiter1.wait(&fixture.queue);
    waiter2.wait(&fixture.queue);
    assert!(waiter1.called());
    assert!(waiter2.called());

    waiter1.reset();
    waiter2.reset();

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);

    waiter1.wait(&fixture.queue);
    waiter2.wait(&fixture.queue);
    assert!(waiter1.called());
    assert!(waiter2.called());
}

#[test]
fn assign_sk_bitmap_notifies_compressed_observers() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription1 = image.subscribe();
    let subscription2 = image.subscribe();

    let waiter1 = CallbackWaiter::default();
    subscription1.set_compressed_image_callback({
        let callback = waiter1.callback();
        move |_: CompressedThumbnailData| callback()
    });

    let waiter2 = CallbackWaiter::default();
    subscription2.set_compressed_image_callback({
        let callback = waiter2.callback();
        move |_: CompressedThumbnailData| callback()
    });

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);

    waiter1.wait(&fixture.queue);
    waiter2.wait(&fixture.queue);
    assert!(waiter1.called());
    assert!(waiter2.called());
}

#[test]
fn assign_sk_bitmap_notifies_compressed_observers_again() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription1 = image.subscribe();
    let subscription2 = image.subscribe();

    let waiter1 = CallbackWaiter::default();
    subscription1.set_compressed_image_callback({
        let callback = waiter1.callback();
        move |_: CompressedThumbnailData| callback()
    });

    let waiter2 = CallbackWaiter::default();
    subscription2.set_compressed_image_callback({
        let callback = waiter2.callback();
        move |_: CompressedThumbnailData| callback()
    });

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);

    waiter1.wait(&fixture.queue);
    waiter2.wait(&fixture.queue);
    assert!(waiter1.called());
    assert!(waiter2.called());

    waiter1.reset();
    waiter2.reset();

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);

    waiter1.wait(&fixture.queue);
    waiter2.wait(&fixture.queue);
    assert!(waiter1.called());
    assert!(waiter2.called());
}

#[test]
fn request_thumbnail_image() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription1 = image.subscribe();

    let waiter1 = CallbackWaiter::default();
    subscription1.set_uncompressed_image_callback({
        let callback = waiter1.callback();
        move |_: ImageSkia| callback()
    });

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);
    waiter1.wait(&fixture.queue);
    assert!(waiter1.called());
    waiter1.reset();

    let subscription2 = image.subscribe();

    let waiter2 = CallbackWaiter::default();
    subscription2.set_uncompressed_image_callback({
        let callback = waiter2.callback();
        move |_: ImageSkia| callback()
    });

    image.request_thumbnail_image();
    waiter1.wait(&fixture.queue);
    waiter2.wait(&fixture.queue);
    assert!(waiter1.called());
    assert!(waiter2.called());
}

#[test]
fn request_compressed_thumbnail_data() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription = image.subscribe();

    let waiter = CallbackWaiter::default();
    subscription.set_compressed_image_callback({
        let callback = waiter.callback();
        move |_: CompressedThumbnailData| callback()
    });

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);
    waiter.wait(&fixture.queue);
    assert!(waiter.called());
    waiter.reset();

    image.request_compressed_thumbnail_data();
    waiter.wait(&fixture.queue);
    assert!(waiter.called());
}

#[test]
fn clear_thumbnail_after_assign_bitmap() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription = image.subscribe();

    let uncompressed_image_waiter = CallbackWaiter::default();
    subscription.set_uncompressed_image_callback({
        let callback = uncompressed_image_waiter.callback();
        move |_: ImageSkia| callback()
    });

    let compressed_image_waiter = CallbackWaiter::default();
    subscription.set_compressed_image_callback({
        let callback = compressed_image_waiter.callback();
        move |_: CompressedThumbnailData| callback()
    });

    let async_operation_finished_waiter = CallbackWaiter::default();
    image.set_async_operation_finished_callback_for_testing(
        async_operation_finished_waiter.callback(),
    );

    // No observers should be notified if the thumbnail is cleared just after
    // assigning a bitmap.
    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);
    image.clear_data();
    async_operation_finished_waiter.wait(&fixture.queue);
    assert!(async_operation_finished_waiter.called());
    assert!(!uncompressed_image_waiter.called());
    assert!(!compressed_image_waiter.called());
}

#[test]
fn clear_existing_thumbnail_notifies_observers() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription = image.subscribe();

    let uncompressed_image_waiter = CallbackWaiter::default();
    subscription.set_uncompressed_image_callback({
        let callback = uncompressed_image_waiter.callback();
        move |_: ImageSkia| callback()
    });

    let compressed_image_waiter = CallbackWaiter::default();
    subscription.set_compressed_image_callback({
        let callback = compressed_image_waiter.callback();
        move |_: CompressedThumbnailData| callback()
    });

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);
    compressed_image_waiter.wait(&fixture.queue);
    uncompressed_image_waiter.wait(&fixture.queue);
    assert!(compressed_image_waiter.called());
    assert!(uncompressed_image_waiter.called());
    compressed_image_waiter.reset();
    uncompressed_image_waiter.reset();

    image.clear_data();
    compressed_image_waiter.wait(&fixture.queue);
    uncompressed_image_waiter.wait(&fixture.queue);
    assert!(compressed_image_waiter.called());
    assert!(uncompressed_image_waiter.called());
}

/// Regression test for crbug.com/40737604, for the case that the
/// delegate is gone.
#[test]
fn unsubscribe_after_delegate_destroyed() {
    let queue = TaskQueue::default();
    let delegate = Rc::new(NoopDelegate::default());
    let as_delegate: Rc<dyn Delegate> = delegate.clone();
    let image = ThumbnailImage::new(&as_delegate, None, &queue, Arc::new(FakeCodec));
    drop(as_delegate);

    let subscription = image.subscribe();

    // Normally the image notifies its delegate when the last subscription is
    // destroyed. Without a delegate it does nothing.
    drop(delegate);
    drop(subscription);
}

/// Regression test for crbug.com/40165031: a blank thumbnail with a size hint
/// is not cropped.
#[test]
fn does_not_crop_blank_thumbnails() {
    let fixture = Fixture::new();
    let image = fixture.image();

    let subscription = image.subscribe();
    subscription.set_size_hint(Some(Size::new(
        TEST_BITMAP_WIDTH / 2,
        TEST_BITMAP_HEIGHT / 2,
    )));

    let uncompressed_image_waiter = CallbackWaiter::default();
    subscription.set_uncompressed_image_callback({
        let callback = uncompressed_image_waiter.callback();
        move |_: ImageSkia| callback()
    });

    image.assign_sk_bitmap(create_bitmap(TEST_BITMAP_WIDTH, TEST_BITMAP_HEIGHT), None);
    uncompressed_image_waiter.wait(&fixture.queue);
    assert!(uncompressed_image_waiter.called());
    uncompressed_image_waiter.reset();

    image.clear_data();
    uncompressed_image_waiter.wait(&fixture.queue);
    assert!(uncompressed_image_waiter.called());
}

// The tests below cover the codec, the cropping and the readiness of the image.

#[test]
fn capture_readiness_is_not_ready_without_a_delegate_override() {
    let fixture = Fixture::new();
    let image = fixture.image();
    assert_eq!(image.get_capture_readiness(), CaptureReadiness::NotReady);
    assert_eq!(CaptureReadiness::ReadyForInitialCapture as i32, 1);
    assert_eq!(CaptureReadiness::ReadyForFinalCapture as i32, 2);
}

#[test]
fn has_data_and_size_follow_assign_and_clear() {
    let fixture = Fixture::new();
    let image = fixture.image();
    let subscription = image.subscribe();
    let waiter = CallbackWaiter::default();
    subscription.set_compressed_image_callback({
        let callback = waiter.callback();
        move |_: CompressedThumbnailData| callback()
    });

    assert!(!image.has_data());
    assert_eq!(image.get_compressed_data_size_in_bytes(), 0);

    image.assign_sk_bitmap(create_bitmap(4, 3), None);
    waiter.wait(&fixture.queue);
    assert!(image.has_data());
    // The header is 16 bytes, and the pixels are 4 * 3 * 4.
    assert_eq!(image.get_compressed_data_size_in_bytes(), 16 + 48);

    image.clear_data();
    assert!(!image.has_data());
    assert_eq!(image.get_compressed_data_size_in_bytes(), 0);
}

#[test]
fn compressed_data_round_trips_through_the_codec() {
    let bitmap = create_bitmap(3, 2);
    let data = compress_bitmap(&FakeCodec, &bitmap, None);
    assert!(data.starts_with(FAKE_MAGIC));
    let image = uncompress_image(&FakeCodec, &data);
    assert_eq!(image.width(), 3);
    assert_eq!(image.height(), 2);
}

#[test]
fn compressing_a_null_bitmap_gives_no_data() {
    assert!(compress_bitmap(&FakeCodec, &Bitmap::default(), None).is_empty());
    assert!(uncompress_image(&FakeCodec, b"not data").is_null());
}

fn image_of(width: i32, height: i32) -> ImageSkia {
    ImageSkia::create_from_1x_bitmap(create_bitmap(width, height)).unwrap_or_default()
}

#[test]
fn crop_takes_the_centre_of_a_wider_image() {
    // 300x200 has an aspect of 1.5. A 100x100 hint is 1.0, so the width is cut
    // to 200 and centred: the x offset is (300 - 200) / 2.
    let cropped = crop_preview_image(&image_of(300, 200), Size::new(100, 100));
    assert_eq!((cropped.width(), cropped.height()), (200, 200));
    let bitmap = cropped.bitmap();
    assert_eq!(bitmap.width(), 200);
    assert_eq!(bitmap.height(), 200);
}

#[test]
fn crop_takes_the_top_of_a_taller_image() {
    let cropped = crop_preview_image(&image_of(200, 300), Size::new(100, 100));
    assert_eq!((cropped.width(), cropped.height()), (200, 200));
}

#[test]
fn crop_keeps_an_image_that_is_too_small_or_has_the_same_aspect() {
    let small = crop_preview_image(&image_of(100, 100), Size::new(200, 200));
    assert_eq!((small.width(), small.height()), (100, 100));
    let same = crop_preview_image(&image_of(200, 100), Size::new(100, 50));
    assert_eq!((same.width(), same.height()), (200, 100));
}

#[test]
fn crop_of_a_null_image_is_a_bug_in_the_caller() {
    let result = std::panic::catch_unwind(|| {
        crop_preview_image(&ImageSkia::default(), Size::new(1, 1));
    });
    assert!(result.is_err());
}
