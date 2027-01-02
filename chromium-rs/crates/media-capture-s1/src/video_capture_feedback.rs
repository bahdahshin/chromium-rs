// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/video_capture_feedback.cc`.

use std::rc::Rc;

/// `VideoCaptureFeedbackCB`: a repeating callback that receives feedback.
pub type VideoCaptureFeedbackCB = Rc<dyn Fn(&VideoCaptureFeedback)>;

/// `VideoCaptureFeedback`: what a consumer reports back to the producer.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoCaptureFeedback {
    /// The fraction of the tolerable maximum resources that were used for this
    /// frame. 1.0 is a sustainable maximum. A negative value means that no
    /// utilization was measured.
    pub resource_utilization: f64,
    /// The highest frame rate that the consumer can take. Negative values are
    /// ignored.
    pub max_framerate_fps: f32,
    /// The highest resolution that the consumer asks for, in pixels. Negative
    /// values are ignored.
    pub max_pixels: i32,
    /// Set by the consumer to ask for a CPU readable frame.
    pub require_mapped_frame: bool,
    /// The frame that this feedback belongs to, if the caller sets it.
    pub frame_id: Option<i32>,
}

impl Default for VideoCaptureFeedback {
    fn default() -> Self {
        Self {
            resource_utilization: -1.0,
            max_framerate_fps: f32::INFINITY,
            max_pixels: i32::MAX,
            require_mapped_frame: false,
            frame_id: None,
        }
    }
}

impl VideoCaptureFeedback {
    /// The explicit constructor: the utilization, the frame rate limit and the
    /// pixel limit. The other fields have their defaults.
    pub fn new(resource_utilization: f64, max_framerate_fps: f32, max_pixels: i32) -> Self {
        Self {
            resource_utilization,
            max_framerate_fps,
            max_pixels,
            ..Self::default()
        }
    }

    /// `WithUtilization`.
    pub fn with_utilization(mut self, utilization: f32) -> Self {
        self.resource_utilization = f64::from(utilization);
        self
    }

    /// `WithMaxFramerate`.
    pub fn with_max_framerate(mut self, framerate_fps: f32) -> Self {
        self.max_framerate_fps = framerate_fps;
        self
    }

    /// `WithMaxPixels`.
    pub fn with_max_pixels(mut self, pixels: i32) -> Self {
        self.max_pixels = pixels;
        self
    }

    /// `RequireMapped`.
    pub fn require_mapped(mut self, require: bool) -> Self {
        self.require_mapped_frame = require;
        self
    }

    /// `Combine`: the constraints of two sinks, which fit both of them.
    pub fn combine(&mut self, other: &Self) {
        // The maximum of the non-negative, finite utilization values.
        if other.resource_utilization >= 0.0
            && other.resource_utilization.is_finite()
            && (!self.resource_utilization.is_finite()
                || self.resource_utilization < other.resource_utilization)
        {
            self.resource_utilization = other.resource_utilization;
        }

        // The smallest positive pixel limit.
        if other.max_pixels > 0 && (self.max_pixels <= 0 || self.max_pixels > other.max_pixels) {
            self.max_pixels = other.max_pixels;
        }

        // The smallest non-negative frame rate limit.
        if other.max_framerate_fps >= 0.0
            && (self.max_framerate_fps < 0.0 || self.max_framerate_fps > other.max_framerate_fps)
        {
            self.max_framerate_fps = other.max_framerate_fps;
        }

        // If any consumer wants mapped frames, all of them get them.
        self.require_mapped_frame |= other.require_mapped_frame;
    }

    /// `Empty`: no actionable feedback. The frame id is not looked at.
    pub fn empty(&self) -> bool {
        !self.max_framerate_fps.is_finite()
            && self.max_pixels == i32::MAX
            && self.resource_utilization < 0.0
            && !self.require_mapped_frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let feedback = VideoCaptureFeedback::default();
        assert_eq!(feedback.resource_utilization, -1.0);
        assert!(feedback.max_framerate_fps.is_infinite());
        assert_eq!(feedback.max_pixels, i32::MAX);
        assert!(!feedback.require_mapped_frame);
        assert_eq!(feedback.frame_id, None);
        assert!(feedback.empty());
    }

    #[test]
    fn constructor_sets_the_three_limits() {
        let feedback = VideoCaptureFeedback::new(0.5, 30.0, 1280 * 720);
        assert_eq!(feedback.resource_utilization, 0.5);
        assert_eq!(feedback.max_framerate_fps, 30.0);
        assert_eq!(feedback.max_pixels, 1280 * 720);
        assert!(!feedback.empty());
    }

    #[test]
    fn with_methods_set_fields() {
        let feedback = VideoCaptureFeedback::default()
            .with_utilization(0.25)
            .with_max_framerate(15.0)
            .with_max_pixels(640 * 480)
            .require_mapped(true);
        assert_eq!(feedback.resource_utilization, 0.25);
        assert_eq!(feedback.max_framerate_fps, 15.0);
        assert_eq!(feedback.max_pixels, 640 * 480);
        assert!(feedback.require_mapped_frame);
        assert!(!feedback.empty());
    }

    #[test]
    fn only_a_mapped_request_is_not_empty() {
        let feedback = VideoCaptureFeedback::default().require_mapped(true);
        assert!(!feedback.empty());
    }

    #[test]
    fn combine_takes_the_maximum_utilization() {
        let mut feedback = VideoCaptureFeedback::new(0.2, f32::INFINITY, i32::MAX);
        feedback.combine(&VideoCaptureFeedback::new(0.7, f32::INFINITY, i32::MAX));
        assert_eq!(feedback.resource_utilization, 0.7);
        feedback.combine(&VideoCaptureFeedback::new(0.1, f32::INFINITY, i32::MAX));
        assert_eq!(feedback.resource_utilization, 0.7);
    }

    #[test]
    fn combine_ignores_negative_and_infinite_utilization() {
        let mut feedback = VideoCaptureFeedback::new(-1.0, f32::INFINITY, i32::MAX);
        feedback.combine(&VideoCaptureFeedback::new(-0.5, f32::INFINITY, i32::MAX));
        assert_eq!(feedback.resource_utilization, -1.0);
        feedback.combine(&VideoCaptureFeedback::new(
            f64::INFINITY,
            f32::INFINITY,
            i32::MAX,
        ));
        assert_eq!(feedback.resource_utilization, -1.0);
        feedback.combine(&VideoCaptureFeedback::new(0.0, f32::INFINITY, i32::MAX));
        assert_eq!(feedback.resource_utilization, 0.0);
    }

    #[test]
    fn combine_replaces_infinite_utilization() {
        let mut feedback = VideoCaptureFeedback::new(f64::INFINITY, f32::INFINITY, i32::MAX);
        feedback.combine(&VideoCaptureFeedback::new(0.3, f32::INFINITY, i32::MAX));
        assert_eq!(feedback.resource_utilization, 0.3);
    }

    #[test]
    fn combine_takes_the_smallest_positive_pixels() {
        let mut feedback = VideoCaptureFeedback::new(-1.0, f32::INFINITY, 1000);
        feedback.combine(&VideoCaptureFeedback::new(-1.0, f32::INFINITY, 500));
        assert_eq!(feedback.max_pixels, 500);
        feedback.combine(&VideoCaptureFeedback::new(-1.0, f32::INFINITY, 800));
        assert_eq!(feedback.max_pixels, 500);
        feedback.combine(&VideoCaptureFeedback::new(-1.0, f32::INFINITY, 0));
        assert_eq!(feedback.max_pixels, 500);
    }

    #[test]
    fn combine_replaces_a_nonpositive_pixel_limit() {
        let mut feedback = VideoCaptureFeedback::new(-1.0, f32::INFINITY, 0);
        feedback.combine(&VideoCaptureFeedback::new(-1.0, f32::INFINITY, 400));
        assert_eq!(feedback.max_pixels, 400);
    }

    #[test]
    fn combine_takes_the_smallest_nonnegative_framerate() {
        let mut feedback = VideoCaptureFeedback::new(-1.0, 30.0, i32::MAX);
        feedback.combine(&VideoCaptureFeedback::new(-1.0, 15.0, i32::MAX));
        assert_eq!(feedback.max_framerate_fps, 15.0);
        feedback.combine(&VideoCaptureFeedback::new(-1.0, -1.0, i32::MAX));
        assert_eq!(feedback.max_framerate_fps, 15.0);
        feedback.combine(&VideoCaptureFeedback::new(-1.0, 20.0, i32::MAX));
        assert_eq!(feedback.max_framerate_fps, 15.0);
    }

    #[test]
    fn combine_replaces_negative_framerate() {
        let mut feedback = VideoCaptureFeedback::new(-1.0, -1.0, i32::MAX);
        feedback.combine(&VideoCaptureFeedback::new(-1.0, 24.0, i32::MAX));
        assert_eq!(feedback.max_framerate_fps, 24.0);
    }

    #[test]
    fn combine_ors_the_mapped_request() {
        let mut feedback = VideoCaptureFeedback::default();
        feedback.combine(&VideoCaptureFeedback::default().require_mapped(true));
        assert!(feedback.require_mapped_frame);
        feedback.combine(&VideoCaptureFeedback::default());
        assert!(feedback.require_mapped_frame);
    }

    #[test]
    fn empty_needs_every_field_at_its_default() {
        assert!(!VideoCaptureFeedback::new(0.0, f32::INFINITY, i32::MAX).empty());
        assert!(!VideoCaptureFeedback::new(-1.0, 30.0, i32::MAX).empty());
        assert!(!VideoCaptureFeedback::new(-1.0, f32::INFINITY, 100).empty());
    }

    #[test]
    fn frame_id_is_not_part_of_empty() {
        let feedback = VideoCaptureFeedback {
            frame_id: Some(7),
            ..VideoCaptureFeedback::default()
        };
        assert!(feedback.empty());
        assert_ne!(feedback, VideoCaptureFeedback::default());
    }
}
