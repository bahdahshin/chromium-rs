// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/media/capture/web_contents_auto_scaler.cc`.
//!
//! The C++ class keeps a `raw_ref` to its `Delegate`, which the caller owns and
//! which the caller reads back while the scaler is alive. Here the scaler holds
//! a shared reference, and the delegate keeps its own state behind `&self`.

use chromium_base::metrics::Histograms;
use media_base_s8::video_util::compute_letterbox_region;
use media_capture_s1::video_capture_feedback::VideoCaptureFeedback;
use ui_gfx_s1::geometry::size::{scale_to_ceiled_size_uniform, Size};
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect::Rect;

/// Histogram for the scale override, as in `UMA_HISTOGRAM_CUSTOM_COUNTS`.
pub const SCALE_OVERRIDE_HISTOGRAM: &str = "Media.VideoCapture.ScaleOverride";

/// A minimum factor of 1.0 means that no DPI scaling is applied.
const MIN_CAPTURE_SCALE_OVERRIDE: f32 = 1.0;

/// The maximum capture scale override.
///
/// A max factor above 2.0 would cause a quality degradation for local
/// rendering. The downscaling used by the compositor uses a linear filter
/// which only looks at 4 source pixels, so rendering more than 4 pixels per
/// destination pixel would result in information loss.
const MAX_CAPTURE_SCALE_OVERRIDE: f32 = 2.0;

/// `WebContentsAutoScaler::Delegate`: gets and sets the device scale ratio
/// override for the currently captured tab.
pub trait Delegate {
    /// Sets the capture scale override for the currently captured view.
    fn set_capture_scale_override(&self, new_value: f32);
    /// Gets the current capture scale override for the currently captured view.
    fn get_capture_scale_override(&self) -> f32;
}

/// `WebContentsAutoScaler`: adjusts the capture scale override of a tab so that
/// the captured frames fit the requested capture size.
pub struct WebContentsAutoScaler<'a> {
    /// Tracks the scale override that the heuristic wants. Whenever the value
    /// changes, the new scale is applied through the delegate. The value is
    /// kept so that it can be undone and re-applied later.
    desired_capture_scale_override: f32,
    /// Number of times the capture scale override mutated in this session.
    scale_override_change_count: i32,
    /// The maximum capture scale override, based on the last received feedback.
    max_capture_scale_override: f32,
    /// Delegate for getting and setting the scale override.
    delegate: &'a dyn Delegate,
    /// The consumer-requested capture size.
    capture_size: Size,
    /// The last reported content size, if any.
    content_size: Option<Size>,
    /// The last received video capture feedback, if any.
    capture_feedback: Option<VideoCaptureFeedback>,
    /// Receives the UMA samples.
    histograms: Histograms,
}

impl<'a> WebContentsAutoScaler<'a> {
    /// Creates a scaler for `capture_size`. `histograms` receives the samples
    /// that C++ records with `UMA_HISTOGRAM_CUSTOM_COUNTS`.
    pub fn new(delegate: &'a dyn Delegate, capture_size: Size, histograms: Histograms) -> Self {
        Self {
            desired_capture_scale_override: 1.0,
            scale_override_change_count: 0,
            max_capture_scale_override: MAX_CAPTURE_SCALE_OVERRIDE,
            delegate,
            capture_size,
            content_size: None,
            capture_feedback: None,
            histograms,
        }
    }

    /// Sets a new captured content size and recomputes the scale override.
    ///
    /// # Panics
    ///
    /// Panics if the delegate reports a scale override of 0.0, as the C++ CHECK
    /// does.
    pub fn set_captured_content_size(&mut self, content_size: Size) {
        // Now that we have a new content size, reset some related values.
        self.content_size = Some(content_size);
        self.max_capture_scale_override = MAX_CAPTURE_SCALE_OVERRIDE;

        // The unscaled content size can be determined by removing the scale
        // factor from the `content_size`.
        let scale_override = self.delegate.get_capture_scale_override();
        assert_ne!(0.0f32, scale_override);
        let unscaled_content_size =
            scale_to_ceiled_size_uniform(content_size, 1.0f32 / scale_override);

        // Check if the capture scale needs to be modified. The content_size
        // provided here is the final pixel size, with all scale factors such as
        // the device scale factor and HiDPI capture scale already applied.
        let factor = self.calculate_preferred_scale_factor(content_size, unscaled_content_size);
        self.set_capture_scale_override(factor);
    }

    /// Applies a utilization report. The report does not change the desired
    /// value, but may lower the current scale factor by capping it to a lower
    /// `max_capture_scale_override` after processing the feedback.
    ///
    /// NOTE: the way this report gets applied assumes that it is updated
    /// relatively infrequently (e.g. multiple seconds between reports).
    pub fn on_utilization_report(&mut self, feedback: VideoCaptureFeedback) {
        self.capture_feedback = Some(feedback);
        self.set_capture_scale_override(self.desired_capture_scale_override);
    }

    /// Returns the desired capture scale override.
    pub fn get_desired_capture_scale_override(&self) -> f32 {
        self.desired_capture_scale_override
    }

    /// Returns the number of times the scale override changed.
    pub fn get_scale_override_change_count(&self) -> i32 {
        self.scale_override_change_count
    }

    fn set_capture_scale_override(&mut self, new_value: f32) {
        // First, record the desired value for future lookup.
        self.desired_capture_scale_override = new_value;

        // Then, if the value adjusted by max is not the same as the current
        // value, apply it to the context.
        let current_value = self.delegate.get_capture_scale_override();
        let bounded_value = new_value.min(self.determine_max_scale_override());
        if bounded_value != current_value {
            self.delegate.set_capture_scale_override(bounded_value);

            self.scale_override_change_count += 1;
            // The C++ macro takes an int sample, so the fraction is cut off.
            self.histograms.record(
                SCALE_OVERRIDE_HISTOGRAM,
                i64::from((new_value * 100.0f32) as i32),
            );
        }
    }

    fn calculate_preferred_scale_factor(
        &self,
        current_content_size: Size,
        unscaled_current_content_size: Size,
    ) -> f32 {
        // The content size does not include letterboxing, meaning that there
        // may be an aspect ratio difference between the content size and the
        // final capture size. In order to preserve the aspect ratio of the web
        // contents, we use the letterboxed size with the same aspect ratio
        // instead of the requested capture size's aspect ratio.
        let letterbox_size = *compute_letterbox_region(
            Rect::from_size(self.capture_size),
            unscaled_current_content_size,
        )
        .size();

        // Ideally the `current_content_size` should be the same as
        // `letterbox_size`, so if we are achieving that with current settings
        // we can exit early. Since we only scale by factors of 1/4, we accept a
        // difference here of up to 1/8th of the letterboxed size.
        if (current_content_size.width() - letterbox_size.width()).abs()
            <= letterbox_size.width() / 8
            && (current_content_size.height() - letterbox_size.height()).abs()
                <= letterbox_size.height() / 8
        {
            return self.desired_capture_scale_override;
        }

        // Next, determine what the ideal scale factors in each direction would
        // have been for this frame.
        assert_ne!(0, unscaled_current_content_size.width());
        assert_ne!(0, unscaled_current_content_size.height());
        let factors = Vector2dF::new(
            letterbox_size.width() as f32 / unscaled_current_content_size.width() as f32,
            letterbox_size.height() as f32 / unscaled_current_content_size.height() as f32,
        );

        // We prefer to err on the side of having to downscale in one direction
        // rather than upscale in the other direction, so we use the largest
        // scale factor.
        let largest_factor = factors.x().max(factors.y());

        // Finally, return a value bounded by [MIN, MAX] rounded to the nearest
        // quarter.
        ((largest_factor * 4.0).round() / 4.0)
            .clamp(MIN_CAPTURE_SCALE_OVERRIDE, MAX_CAPTURE_SCALE_OVERRIDE)
    }

    fn determine_max_scale_override(&mut self) -> f32 {
        // If we have no feedback or don't want to apply a scale factor, leave it
        // unchanged.
        let (resource_utilization, max_pixels, content_size) =
            match (&self.capture_feedback, self.content_size) {
                (Some(feedback), Some(content_size)) => (
                    feedback.resource_utilization,
                    feedback.max_pixels,
                    content_size,
                ),
                _ => return self.max_capture_scale_override,
            };
        let area = i64::from(content_size.width()) * i64::from(content_size.height());

        // First, determine if we need to lower the max scale override.
        // Clue 1: we are above 80% resource utilization. The C++ compares with
        // the float literal 0.8f, so the same value is used here.
        let mut should_decrease_override = resource_utilization > f64::from(0.8f32);

        // Clue 2: we are using too many pixels.
        should_decrease_override |= area > i64::from(max_pixels);

        if should_decrease_override {
            self.max_capture_scale_override =
                MIN_CAPTURE_SCALE_OVERRIDE.max(self.max_capture_scale_override - 0.25);
        }

        // Second, determine if conditions have gotten better to the point where
        // we can increase the maximum scale override.
        if !should_decrease_override && self.max_capture_scale_override < MAX_CAPTURE_SCALE_OVERRIDE
        {
            // Clue A: using less than 50% of resources.
            let mut should_increase_override = resource_utilization < 0.5;

            // Clue B: we are ALSO significantly below the max pixels.
            should_increase_override &= (area as f64) < f64::from(max_pixels) * 0.8;

            if should_increase_override {
                self.max_capture_scale_override =
                    MAX_CAPTURE_SCALE_OVERRIDE.min(self.max_capture_scale_override + 0.25);
            }
        }

        self.max_capture_scale_override
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use ui_gfx_s1::geometry::size::scale_to_rounded_size_uniform;

    // Standardized screen resolutions to test common scenarios.
    fn size_720p() -> Size {
        Size::new(1280, 720)
    }
    fn size_1080p() -> Size {
        Size::new(1920, 1080)
    }

    struct FakeDelegate {
        scale_override: Cell<f32>,
    }

    impl FakeDelegate {
        fn new() -> Self {
            Self {
                scale_override: Cell::new(1.0),
            }
        }
    }

    impl Delegate for FakeDelegate {
        fn set_capture_scale_override(&self, scale: f32) {
            self.scale_override.set(scale);
        }
        fn get_capture_scale_override(&self) -> f32 {
            self.scale_override.get()
        }
    }

    struct Fixture {
        delegate: FakeDelegate,
        histograms: Histograms,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                delegate: FakeDelegate::new(),
                histograms: Histograms::default(),
            }
        }
        fn scale(&self) -> f32 {
            self.delegate.get_capture_scale_override()
        }
        fn scaler(&self, capture_size: Size) -> WebContentsAutoScaler<'_> {
            WebContentsAutoScaler::new(&self.delegate, capture_size, self.histograms.clone())
        }
    }

    #[test]
    fn sets_scale_override() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        // Capture starts at 1080p size, there should be no scale override.
        assert_eq!(fixture.scale(), 1.0f32);

        // Adjust the captured content size to a smaller size. This should
        // activate a scale override correlative to the difference between the
        // two resolutions.
        scaler.set_captured_content_size(size_720p());
        assert_eq!(fixture.scale(), 1.5);

        // Scaling should go up to a maximum of 2.0.
        scaler.set_captured_content_size(Size::new(960, 540));
        assert_eq!(fixture.scale(), 2.0f32);

        // The tracker should assume that we are now already scaled by the
        // override value, and so shouldn't change the override if we start
        // getting frames that are large enough.
        scaler.set_captured_content_size(Size::new(1920, 1080));
        assert_eq!(fixture.scale(), 2.0f32);

        // If a frame ends up being larger than the capture_size, the scale
        // should get adjusted downwards.
        scaler.set_captured_content_size(Size::new(2560, 1440));
        assert_eq!(fixture.scale(), 1.5f32);

        // The scaled size should now match the capture size with a scale
        // override of 1.5.
        scaler.set_captured_content_size(Size::new(1920, 1080));
        assert_eq!(fixture.scale(), 1.5f32);

        // If the content size changes in a way that doesn't affect the scale
        // factor (i.e. letterboxing or pillarboxing), the scale override
        // remains unchanged.
        scaler.set_captured_content_size(Size::new(1080, 1080));
        assert_eq!(fixture.scale(), 1.5f32);
        scaler.set_captured_content_size(Size::new(1920, 540));
        assert_eq!(fixture.scale(), 1.5f32);
    }

    #[test]
    fn setting_scale_factor_maintains_stable_capture() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        scaler.set_captured_content_size(size_720p());
        assert_eq!(fixture.scale(), 1.5);

        // It should now be scaled to the capture_size, meaning 1080P. The scale
        // override factor should be unaffected.
        scaler.set_captured_content_size(size_1080p());
        assert_eq!(fixture.scale(), 1.5);
    }

    #[test]
    fn high_dpi_is_rounded_if_between_bounds() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        // Both factors should be 1.4f, which should be between bounds and
        // rounded up.
        scaler.set_captured_content_size(Size::new(1370, 771));
        assert_eq!(fixture.scale(), 1.5);
    }

    #[test]
    fn high_dpi_is_rounded_if_between_different_bounds() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        // Both factors should be 1.6f, which should be between bounds and
        // rounded down.
        scaler.set_captured_content_size(Size::new(1200, 675));
        assert_eq!(fixture.scale(), 1.5f32);
    }

    #[test]
    fn high_dpi_is_rounded_to_minimum() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        // Both factors should be 1.3f, which should be between bounds and
        // rounded down.
        scaler.set_captured_content_size(Size::new(1477, 831));
        assert_eq!(fixture.scale(), 1.25f32);
    }

    #[test]
    fn high_dpi_is_rounded_to_maximum() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        // Both factors should be well over the maximum of 2.0f.
        scaler.set_captured_content_size(Size::new(320, 240));
        assert_eq!(fixture.scale(), 2.0f32);
    }

    #[test]
    fn high_dpi_scaling_is_stable() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        // Both factors should be 1.25f, which should be exactly a scaling factor.
        let content_size = Size::new(1536, 864);
        scaler.set_captured_content_size(content_size);
        assert_eq!(fixture.scale(), 1.25f32);

        // Now that its applied, it should stay the same.
        let scaled_content_size = scale_to_rounded_size_uniform(content_size, 1.25f32);
        scaler.set_captured_content_size(scaled_content_size);
        assert_eq!(fixture.scale(), 1.25f32);

        // If it varies slightly that shouldn't result in any changes.
        let scaled_larger_content_size = scale_to_rounded_size_uniform(content_size, 1.27f32);
        scaler.set_captured_content_size(scaled_larger_content_size);
        assert_eq!(fixture.scale(), 1.25f32);

        let scaled_smaller_content_size = scale_to_rounded_size_uniform(content_size, 1.23f32);
        scaler.set_captured_content_size(scaled_smaller_content_size);
        assert_eq!(fixture.scale(), 1.25f32);
    }

    #[test]
    fn high_dpi_adjusts_for_resource_utilization() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        // Both factors should be 2.0f, which should be exactly a scaling factor.
        scaler.set_captured_content_size(Size::new(960, 540));
        assert_eq!(fixture.scale(), 2.0f32);

        // Start with default feedback, which should be ignored.
        let mut feedback = VideoCaptureFeedback::default();
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 2.0f32);

        // As the feedback continues to be poor, the scale override should lower.
        feedback.resource_utilization = 0.9f32 as f64;
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.75f32);
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.5f32);
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.25f32);
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.0f32);

        // If things get significantly better, it should go back up.
        feedback.resource_utilization = 0.49f32 as f64;
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.25f32);
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.5f32);
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.75f32);
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 2.0f32);
    }

    #[test]
    fn high_dpi_adjusts_for_max_pixel_rate() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        scaler.set_captured_content_size(size_720p());
        assert_eq!(fixture.scale(), 1.5f32);

        // Test using too many pixels.
        let mut feedback = VideoCaptureFeedback {
            max_pixels: size_720p().width() * size_720p().height() - 1,
            ..VideoCaptureFeedback::default()
        };

        // We should lower the maximum, which should eventually lower the
        // override. First, max is now 1.75f.
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.5f32);

        // Now max is 1.5f.
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.5f32);

        // Now max is 1.25f.
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.25f32);

        // Now max is 1.0f.
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.0f32);
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.0f32);

        // Things should only change if it gets significantly better.
        feedback.max_pixels = size_720p().width() * size_720p().height() + 1;
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.0f32);

        feedback.max_pixels =
            ((size_720p().width() * size_720p().height()) as f32 * 1.33f32) as i32;
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.25f32);
        scaler.on_utilization_report(feedback.clone());
        assert_eq!(fixture.scale(), 1.5f32);
    }

    #[test]
    fn records_scale_override_changes() {
        let fixture = Fixture::new();
        let mut scaler = fixture.scaler(size_1080p());

        scaler.set_captured_content_size(size_720p());
        assert_eq!(scaler.get_scale_override_change_count(), 1);
        assert_eq!(scaler.get_desired_capture_scale_override(), 1.5f32);
        assert_eq!(
            fixture.histograms.samples(SCALE_OVERRIDE_HISTOGRAM),
            vec![150]
        );

        // A size that needs no change records nothing.
        scaler.set_captured_content_size(size_1080p());
        assert_eq!(scaler.get_scale_override_change_count(), 1);
        assert_eq!(fixture.histograms.total(SCALE_OVERRIDE_HISTOGRAM), 1);
    }
}
