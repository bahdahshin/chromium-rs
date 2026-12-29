// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/image_annotation/public/cpp/image_processor.h` and `.cc`.
//!
//! The image processor gives the annotation service a JPEG of the pixels of an
//! image. The pixels come from a callback, so that large images are only held
//! while they are encoded.
//!
//! Two things differ from the C++, because this port has no Skia and no
//! background task runner:
//!
//! - Scaling and JPEG encoding run on the calling thread. The callback is not
//!   run there: it is posted to the [`TaskQueue`] that the processor is given,
//!   which is the current sequence, so it runs after
//!   [`ImageProcessor::get_jpg_image_data`] returns, as in C++. The C++ does
//!   the work on a background sequence and posts the callback back.
//! - Skia's canvas and JPEG encoder are supplied by the caller, through
//!   [`ImageBackend`] and [`SkiaCodecs`].

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, ReceiverSet};
use chromium_mojom::services::image_annotation::public::mojom::image_annotation as mojom;
use ui_gfx_codec_s1::jpeg_codec::JpegCodec;
use ui_gfx_codec_s1::skia::{SkBitmap, SkImageInfo, SkiaCodecs};

use crate::image_annotation_metrics::{report_encoded_jpeg_size, report_source_pixel_count};

/// The maximum number of pixels sent to the service. Larger images are scaled
/// down before they are sent.
pub const MAX_PIXELS: i32 = 512 * 512;

/// The JPEG quality used before the image is sent.
pub const JPG_QUALITY: i32 = 65;

/// The Skia parts that the processor needs beyond encoding: the canvas that
/// scales an image.
pub trait ImageBackend: SkiaCodecs {
    /// `SkCanvas::scale(scale, scale)` and `drawImage(source, 0, 0)` onto
    /// `dest`, which is already allocated and erased to zero. Returns `false`
    /// if the drawing fails.
    fn draw_scaled(&self, source: &SkBitmap, scale: f32, dest: &mut SkBitmap) -> bool;
}

/// `ImageAnnotation`'s `ScaleImage`. Returns `None` where the C++ would crash
/// on an allocation failure, and where the backend's drawing fails. The caller
/// then reports an empty encoding, as for a failed encode.
fn scale_image<B: ImageBackend>(backend: &B, source: &SkBitmap, scale: f32) -> Option<SkBitmap> {
    // Set up another bitmap to hold the scaled image. The size is truncated to
    // an int, as in the C++.
    let source_info = source.info();
    let width = (scale * source_info.width() as f32) as i32;
    let height = (scale * source_info.height() as f32) as i32;
    let info = SkImageInfo::make(
        width,
        height,
        source_info.color_type(),
        source_info.alpha_type(),
    )
    .make_color_space(source_info.color_space());
    let mut dest = SkBitmap::try_alloc_pixels(info)?;
    if !backend.draw_scaled(source, scale, &mut dest) {
        return None;
    }
    Some(dest)
}

/// The result of one encode: the JPEG bytes and the size of the scaled image.
/// Empty bytes with zero sizes mean failure.
pub type EncodeResult = (Vec<u8>, i32, i32);

/// `ScaleAndEncodeImage`, without the task runner. Reports the pixel count and
/// the JPEG size as the C++ does.
fn scale_and_encode_image<B: ImageBackend>(
    backend: &B,
    image: &SkBitmap,
    max_pixels: i32,
    jpg_quality: i32,
) -> EncodeResult {
    let num_pixels = i64::from(image.info().width()) * i64::from(image.info().height());
    report_source_pixel_count(usize::try_from(num_pixels).unwrap_or(0));

    if num_pixels == 0 {
        return (Vec::new(), 0, 0);
    }

    let scaled_owned;
    let scaled_image: &SkBitmap = if num_pixels <= i64::from(max_pixels) {
        image
    } else {
        // `std::sqrt(1.0 * max_pixels / num_pixels)`, as a float.
        let scale = ((1.0 * f64::from(max_pixels) / num_pixels as f64).sqrt()) as f32;
        let Some(scaled) = scale_image(backend, image, scale) else {
            report_encoded_jpeg_size(0);
            return (Vec::new(), 0, 0);
        };
        scaled_owned = scaled;
        &scaled_owned
    };

    let Some(encoded) = JpegCodec::encode_bitmap(backend, scaled_image, jpg_quality) else {
        report_encoded_jpeg_size(0);
        return (Vec::new(), 0, 0);
    };

    report_encoded_jpeg_size(encoded.len());
    (
        encoded,
        scaled_image.info().width(),
        scaled_image.info().height(),
    )
}

/// `image_annotation::ImageProcessor`: serves the pixels of one image as JPEG
/// over the `mojom::ImageProcessor` interface.
pub struct ImageProcessor<B: ImageBackend> {
    get_pixels: Box<dyn Fn() -> SkBitmap>,
    backend: B,
    receivers: ReceiverSet<dyn mojom::ImageProcessor>,
    /// The current sequence, where the callbacks are posted.
    task_queue: TaskQueue,
}

impl<B: ImageBackend + 'static> ImageProcessor<B> {
    /// `ImageProcessor(get_pixels)`. The callback is run for each request, so
    /// that the pixels are only held while they are encoded. The callbacks of
    /// the requests are posted to `task_queue`, as `BindPostTaskToCurrentDefault`
    /// does in C++.
    pub fn new(backend: B, get_pixels: Box<dyn Fn() -> SkBitmap>, task_queue: TaskQueue) -> Self {
        Self {
            get_pixels,
            backend,
            receivers: ReceiverSet::default(),
            task_queue,
        }
    }

    /// `GetPendingRemote()`: a new remote for this processor. The receiver
    /// set keeps the processor alive while the remote is connected.
    pub fn get_pending_remote(
        self: &Rc<Self>,
        queue: &TaskQueue,
    ) -> PendingRemote<dyn mojom::ImageProcessor> {
        let (remote, receiver) = pipe::<dyn mojom::ImageProcessor>(queue);
        let target: Rc<dyn mojom::ImageProcessor> = self.clone();
        self.receivers.add(target, receiver);
        remote
    }
}

impl<B: ImageBackend + 'static> mojom::ImageProcessor for ImageProcessor<B> {
    /// `GetJpgImageData`. The pixels are fetched first, then encoded, and the
    /// callback gets the bytes and the size of the scaled image.
    fn get_jpg_image_data(&self, callback: Box<dyn FnOnce(Vec<u8>, i32, i32)>) {
        let pixels = (self.get_pixels)();
        let (bytes, width, height) =
            scale_and_encode_image(&self.backend, &pixels, MAX_PIXELS, JPG_QUALITY);
        self.task_queue.post(move || callback(bytes, width, height));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uma::histograms;
    use std::cell::RefCell;
    use ui_gfx_codec_s1::skia::{
        SkCodec, SkCodecResult, SkISize, SkJpegEncoderOptions, SkPixmap, SkPixmapMut,
        SkPngEncoderOptions, SkWStream,
    };

    /// A backend that records the size of each encoded image. The encoder
    /// writes the bytes `jpeg`, so the output is known.
    #[derive(Default)]
    struct FakeBackend {
        encoded_sizes: RefCell<Vec<(i32, i32)>>,
    }

    /// The decoder of the fake backend. It never decodes anything.
    struct FakeCodec;

    impl SkCodec for FakeCodec {
        fn get_info(&self) -> SkImageInfo {
            SkImageInfo::make(0, 0, Default::default(), Default::default())
        }
        fn dimensions(&self) -> SkISize {
            SkISize {
                width: 0,
                height: 0,
            }
        }
        fn get_pixels(&mut self, _dst: &mut SkPixmapMut<'_>) -> SkCodecResult {
            SkCodecResult::Failure
        }
    }

    impl SkiaCodecs for FakeBackend {
        type Codec = FakeCodec;

        fn is_rusty_jpeg_enabled(&self) -> bool {
            false
        }

        fn jpeg_decode(&self, _input: &[u8], _rust: bool) -> (Option<FakeCodec>, SkCodecResult) {
            (None, SkCodecResult::Failure)
        }

        fn jpeg_encode(
            &self,
            dst: &mut dyn SkWStream,
            src: &SkPixmap<'_>,
            _options: &SkJpegEncoderOptions<'_>,
            _rust: bool,
        ) -> bool {
            self.encoded_sizes
                .borrow_mut()
                .push((src.info().width(), src.info().height()));
            dst.write(b"jpeg")
        }

        fn png_decode(&self, _input: &[u8]) -> (Option<FakeCodec>, SkCodecResult) {
            (None, SkCodecResult::Failure)
        }

        fn png_encode(
            &self,
            _dst: &mut dyn SkWStream,
            _src: &SkPixmap<'_>,
            _options: &SkPngEncoderOptions,
        ) -> bool {
            false
        }

        fn read_pixels(&self, _src: &SkPixmap<'_>, _dst: &mut SkPixmapMut<'_>) -> bool {
            false
        }
    }

    impl ImageBackend for FakeBackend {
        fn draw_scaled(&self, _source: &SkBitmap, _scale: f32, _dest: &mut SkBitmap) -> bool {
            // The fake does not draw. The scaled size is what is tested.
            true
        }
    }

    fn bitmap(width: i32, height: i32) -> SkBitmap {
        SkBitmap::try_alloc_n32_pixels(width, height, true).unwrap_or_default()
    }

    #[test]
    fn null_image_gives_empty_bytes_and_records_zero_pixels() {
        let backend = FakeBackend::default();
        let result = scale_and_encode_image(&backend, &SkBitmap::default(), MAX_PIXELS, 65);
        assert_eq!((Vec::new(), 0, 0), result);
        assert!(backend.encoded_sizes.borrow().is_empty());
        assert_eq!(
            vec![0],
            histograms().samples("ImageAnnotationService.AccessibilityV1.SourcePixelCount")
        );
    }

    #[test]
    fn small_image_is_encoded_without_scaling() {
        let backend = FakeBackend::default();
        let result = scale_and_encode_image(&backend, &bitmap(16, 8), MAX_PIXELS, 65);
        assert_eq!((b"jpeg".to_vec(), 16, 8), result);
        assert_eq!(vec![(16, 8)], *backend.encoded_sizes.borrow());
    }

    #[test]
    fn large_image_is_scaled_to_the_pixel_limit() {
        // 1024 x 1024 is 4 times MAX_PIXELS, so the scale is 0.5.
        let backend = FakeBackend::default();
        let result = scale_and_encode_image(&backend, &bitmap(1024, 1024), MAX_PIXELS, 65);
        assert_eq!((b"jpeg".to_vec(), 512, 512), result);
        assert_eq!(vec![(512, 512)], *backend.encoded_sizes.borrow());
    }

    #[test]
    fn source_pixel_count_is_recorded_for_each_image() {
        // As in ImageContent: an image of sqrt(kMaxPixels) squares a side, and
        // an image twice that side, which needs scaling. Only the pixel counts
        // are checked here. The error of the JPEG needs the real codec.
        let max_dim = 512;
        for side in [max_dim, max_dim * 2] {
            let queue = TaskQueue::default();
            let processor = ImageProcessor::new(
                FakeBackend::default(),
                Box::new(move || bitmap(side, side)),
                queue.clone(),
            );
            mojom::ImageProcessor::get_jpg_image_data(&processor, Box::new(|_, _, _| {}));
            queue.run_until_idle();
        }
        let histogram = crate::image_annotation_metrics::metrics_internal::K_SOURCE_PIXEL_COUNT;
        let h = histograms();
        assert_eq!(vec![262_144, 1_048_576], h.samples(histogram));
        assert_eq!(2, h.total(histogram));
    }

    #[test]
    fn processor_calls_the_callback_with_the_encoded_image() {
        let queue = TaskQueue::default();
        let processor = ImageProcessor::new(
            FakeBackend::default(),
            Box::new(|| bitmap(4, 4)),
            queue.clone(),
        );
        let seen: Rc<RefCell<Option<EncodeResult>>> = Rc::new(RefCell::new(None));
        let sink = seen.clone();
        mojom::ImageProcessor::get_jpg_image_data(
            &processor,
            Box::new(move |bytes, width, height| {
                *sink.borrow_mut() = Some((bytes, width, height));
            }),
        );
        // The callback is posted, so it has not run when the call returns.
        assert_eq!(None, *seen.borrow());
        queue.run_until_idle();
        assert_eq!(Some((b"jpeg".to_vec(), 4, 4)), *seen.borrow());
    }
}
