// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/quads/frame_interval_inputs.{h,cc}`.

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::{Dict, List, Value};

/// `viz::ContentFrameIntervalType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContentFrameIntervalType {
    #[default]
    Video,
    /// Gifs.
    AnimatingImage,
    ScrollBarFadeOutAnimation,
    CompositorScroll,
    SteppedCompositorAnimation,
}

/// `ContentFrameIntervalTypeToString`.
pub fn content_frame_interval_type_to_string(r#type: ContentFrameIntervalType) -> &'static str {
    match r#type {
        ContentFrameIntervalType::Video => "video",
        ContentFrameIntervalType::AnimatingImage => "animating_image",
        ContentFrameIntervalType::ScrollBarFadeOutAnimation => "scrollbar_fade_out",
        ContentFrameIntervalType::CompositorScroll => "compositor_scroll",
        ContentFrameIntervalType::SteppedCompositorAnimation => "stepped_compositor_animation",
    }
}

/// `ContentFrameIntervalInfo`: content that has a fixed frame interval.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContentFrameIntervalInfo {
    /// Type of content that has fixed content frame interval.
    pub r#type: ContentFrameIntervalType,
    /// Content frame interval. Must not be negative. Can be very large, up to
    /// `TimeDelta::MAX`.
    pub frame_interval: TimeDelta,
    /// Number of _additional_ content this entry refers to.
    pub duplicate_count: u32,
}

impl ContentFrameIntervalInfo {
    /// `AsValueInto`.
    pub fn as_value_into(&self, dict: &mut Dict) {
        dict.insert(
            "type".into(),
            Value::String(content_frame_interval_type_to_string(self.r#type).into()),
        );
        dict.insert(
            "frame_interval_us".into(),
            Value::Double(self.frame_interval.in_micros() as f64),
        );
        dict.insert(
            "duplicate_count".into(),
            Value::Int(self.duplicate_count as i32),
        );
    }
}

/// `FrameIntervalInputs`: what a client tells viz about its frame rate needs.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameIntervalInputs {
    /// Frame time used to produce this frame.
    pub frame_time: TimeTicks,
    /// Ported from old system that client has received user input recently.
    pub has_input: bool,
    /// Frame has input from user, excluding non-user input such as fling.
    pub has_user_input: bool,
    /// The maximum of x or y scroll speed.
    pub major_scroll_speed_in_pixels_per_second: f32,
    /// Content that has a fixed or specified content frame interval.
    pub content_interval_info: Vec<ContentFrameIntervalInfo>,
    /// True when `content_interval_info` lists all updating content.
    pub has_only_content_frame_interval_updates: bool,
}

impl Default for FrameIntervalInputs {
    fn default() -> Self {
        Self {
            frame_time: TimeTicks::default(),
            has_input: false,
            has_user_input: false,
            major_scroll_speed_in_pixels_per_second: 0.0,
            content_interval_info: Vec::new(),
            has_only_content_frame_interval_updates: false,
        }
    }
}

impl FrameIntervalInputs {
    /// `AsValueInto`.
    pub fn as_value_into(&self, dict: &mut Dict) {
        dict.insert(
            "frame_time_us".into(),
            Value::Double((self.frame_time - TimeTicks::default()).in_micros() as f64),
        );
        dict.insert("has_input".into(), Value::Bool(self.has_input));
        dict.insert("has_user_input".into(), Value::Bool(self.has_user_input));
        dict.insert(
            "major_scroll_speed_in_pixels_per_second".into(),
            Value::Double(f64::from(self.major_scroll_speed_in_pixels_per_second)),
        );
        let list: List = self
            .content_interval_info
            .iter()
            .map(|info| {
                let mut entry = Dict::new();
                info.as_value_into(&mut entry);
                Value::Dict(entry)
            })
            .collect();
        dict.insert("content_interval_info".into(), Value::List(list));
        dict.insert(
            "has_only_content_frame_interval_updates".into(),
            Value::Bool(self.has_only_content_frame_interval_updates),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_names() {
        assert_eq!(
            "video",
            content_frame_interval_type_to_string(ContentFrameIntervalType::Video)
        );
        assert_eq!(
            "animating_image",
            content_frame_interval_type_to_string(ContentFrameIntervalType::AnimatingImage)
        );
        assert_eq!(
            "scrollbar_fade_out",
            content_frame_interval_type_to_string(
                ContentFrameIntervalType::ScrollBarFadeOutAnimation
            )
        );
        assert_eq!(
            "compositor_scroll",
            content_frame_interval_type_to_string(ContentFrameIntervalType::CompositorScroll)
        );
        assert_eq!(
            "stepped_compositor_animation",
            content_frame_interval_type_to_string(
                ContentFrameIntervalType::SteppedCompositorAnimation
            )
        );
    }

    #[test]
    fn default_inputs_as_value() {
        let inputs = FrameIntervalInputs::default();
        let mut dict = Dict::new();
        inputs.as_value_into(&mut dict);
        assert_eq!(Some(&Value::Bool(false)), dict.get("has_input"));
        assert_eq!(
            Some(&Value::List(Vec::new())),
            dict.get("content_interval_info")
        );
    }

    #[test]
    fn content_info_as_value() {
        let info = ContentFrameIntervalInfo {
            r#type: ContentFrameIntervalType::CompositorScroll,
            frame_interval: TimeDelta::from_micros(16_000),
            duplicate_count: 2,
        };
        let mut dict = Dict::new();
        info.as_value_into(&mut dict);
        assert_eq!(
            Some(&Value::String("compositor_scroll".into())),
            dict.get("type")
        );
        assert_eq!(
            Some(&Value::Double(16_000.0)),
            dict.get("frame_interval_us")
        );
        assert_eq!(Some(&Value::Int(2)), dict.get("duplicate_count"));
    }
}
