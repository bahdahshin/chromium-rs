// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The frame-state part of `PhishingVisualFeatureExtractor`.
//!
//! Before a capture, the C++ code classifies the frame into one of four
//! states. It records the state in a histogram and a crash key, then decides
//! whether to capture. Only the classification is ported here. The capture,
//! the paint playback and the metrics are not.

/// The state of a frame before a visual capture. Values match the C++ enum
/// `FrameCaptureState`, which is persisted in logs. The C++ `kMaxValue`
/// sentinel is not ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameCaptureState {
    Ready = 0,
    MissingView = 1,
    MissingWidget = 2,
    ProvisionalWidget = 3,
}

impl FrameCaptureState {
    /// The name used in the crash key. These strings are read by crash
    /// reports, so they must not change.
    pub fn as_str(self) -> &'static str {
        match self {
            FrameCaptureState::Ready => "Ready",
            FrameCaptureState::MissingView => "MissingView",
            FrameCaptureState::MissingWidget => "MissingWidget",
            FrameCaptureState::ProvisionalWidget => "ProvisionalWidget",
        }
    }
}

/// Classifies a frame from three facts about it.
///
/// The checks run in the C++ order. A missing view takes priority over a
/// missing widget, and the provisional check runs only when a widget exists.
/// The C++ reads the frame in the same order, so the result is the same.
pub fn frame_capture_state(
    has_view: bool,
    has_widget: bool,
    is_provisional: bool,
) -> FrameCaptureState {
    if !has_view {
        FrameCaptureState::MissingView
    } else if !has_widget {
        FrameCaptureState::MissingWidget
    } else if is_provisional {
        FrameCaptureState::ProvisionalWidget
    } else {
        FrameCaptureState::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_frames_in_cpp_order() {
        assert_eq!(
            frame_capture_state(false, false, true),
            FrameCaptureState::MissingView
        );
        assert_eq!(
            frame_capture_state(true, false, true),
            FrameCaptureState::MissingWidget
        );
        assert_eq!(
            frame_capture_state(true, true, true),
            FrameCaptureState::ProvisionalWidget
        );
        assert_eq!(
            frame_capture_state(true, true, false),
            FrameCaptureState::Ready
        );
    }

    #[test]
    fn crash_key_names_match_cpp() {
        assert_eq!(FrameCaptureState::Ready.as_str(), "Ready");
        assert_eq!(FrameCaptureState::MissingView.as_str(), "MissingView");
        assert_eq!(FrameCaptureState::MissingWidget.as_str(), "MissingWidget");
        assert_eq!(
            FrameCaptureState::ProvisionalWidget.as_str(),
            "ProvisionalWidget"
        );
    }
}
