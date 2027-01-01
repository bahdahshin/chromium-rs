// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Types of `ash/capture_mode/capture_mode_types.h`.

use std::cmp::Ordering;

/// `ash::CameraPreviewSnapPosition`: the corner that the camera preview snaps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CameraPreviewSnapPosition {
    TopLeft = 0,
    BottomLeft = 1,
    BottomRight = 2,
    TopRight = 3,
}

impl CameraPreviewSnapPosition {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TopRight;
}

/// `ash::CaptureModeType`: an image or a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CaptureModeType {
    Image = 0,
    Video = 1,
}

/// `ash::CaptureModeSource`: the area that is captured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CaptureModeSource {
    Fullscreen = 0,
    Region = 1,
    Window = 2,
}

/// `ash::CaptureAllowance`: whether capture mode may be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CaptureAllowance {
    /// Capture mode is allowed.
    Allowed = 0,
    /// Capture mode is blocked due to admin-enforced device policy.
    DisallowedByPolicy = 1,
    /// Video recording is blocked due to app- or content- enforced content
    /// protection. Applies only to video recording.
    DisallowedByHdcp = 2,
}

/// `ash::FineTunePosition`: what a press on the selected region grabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum FineTunePosition {
    /// The initial press was outside region. Subsequent drags will do nothing.
    None = 0,
    /// The initial press was inside the select region. Subsequent drags will
    /// move the entire region.
    Center = 1,
    /// The initial press was on one of the drag affordance circles in the
    /// corners. Subsequent drags will resize the region. These are sorted
    /// clockwise starting at the top left.
    TopLeftVertex = 2,
    TopRightVertex = 3,
    BottomRightVertex = 4,
    BottomLeftVertex = 5,
    /// The initial press was along the edges of the region. Subsequent drags
    /// will resize the region, but only along one dimension. These are sorted
    /// clockwise starting at the top.
    TopEdge = 6,
    RightEdge = 7,
    BottomEdge = 8,
    LeftEdge = 9,
}

/// `ash::RecordingType`: the format of a screen recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RecordingType {
    WebM = 0,
    Gif = 1,
}

/// `ash::ToInt(RecordingType)`: the numeric value of a recording type.
pub const fn to_int(recording_type: RecordingType) -> i32 {
    recording_type as i32
}

/// `ash::AudioRecordingMode`: which audio sources a recording takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AudioRecordingMode {
    Off = 0,
    System = 1,
    Microphone = 2,
    SystemAndMicrophone = 3,
}

impl AudioRecordingMode {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SystemAndMicrophone;
}

/// `ash::BehaviorType`: the feature that started capture mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum BehaviorType {
    Default = 0,
    Projector = 1,
    GameDashboard = 2,
    Sunfish = 3,
}

/// `ash::SessionType`: whether a capture session is real or null.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SessionType {
    Null = 0,
    Real = 1,
}

/// `ash::ActionButtonType`: the kind of an action button. The order of the
/// variants is the order of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ActionButtonType {
    Other = 0,
    Scanner = 1,
    CopyText = 2,
    Sunfish = 3,
}

/// `ash::PerformCaptureType`: why a capture was performed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PerformCaptureType {
    /// Captured from normal capture mode to take a screenshot.
    Capture = 0,
    /// Captured when the "search" button is pressed from normal capture mode.
    /// The captured image will be sent to a search service.
    Search = 1,
    /// Captured when the "smart actions" button is pressed from normal capture
    /// mode. The captured image will be sent to the Scanner service.
    Scanner = 2,
    /// Captured when a region is selected from normal capture mode. The
    /// captured image will be processed by on-device OCR to detect text.
    TextDetection = 3,
    /// Captured when a region is selected from Sunfish mode. The captured image
    /// will be sent to a search service and the Scanner service.
    Sunfish = 4,
}

/// `ash::ActionButtonRank`: the position of an action button. Buttons compare
/// by `type` first, then by `weight`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionButtonRank {
    pub r#type: ActionButtonType,
    /// Buttons are weighted against other buttons of the same
    /// `ActionButtonType`. For example, an `ActionButtonType::Other` button with
    /// weight 1 has a higher rank than an `ActionButtonType::Other` button with
    /// weight 0, and so it is placed to its right.
    pub weight: i32,
}

impl ActionButtonRank {
    /// The C++ constructor `ActionButtonRank(type, weight)`.
    pub const fn new(r#type: ActionButtonType, weight: i32) -> Self {
        Self { r#type, weight }
    }
}

impl PartialOrd for ActionButtonRank {
    /// The C++ `operator<`: `self < rhs` if the types differ and `self`'s type is
    /// smaller, or if the types are equal and `self`'s weight is smaller.
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(
            self.r#type
                .cmp(&rhs.r#type)
                .then(self.weight.cmp(&rhs.weight)),
        )
    }
}

/// `ash::ActionButtonViewID`: the view ids of action buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ActionButtonViewId {
    SmartActionsButton = 1,
    CopyTextButton = 2,
    SearchButton = 3,
    /// Placeholder view ID for unknown Scanner buttons. Replace with explicit
    /// buttons as they are known.
    ScannerButton = 4,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_the_c_plus_plus_enums() {
        assert_eq!(CameraPreviewSnapPosition::TopLeft as i32, 0);
        assert_eq!(CameraPreviewSnapPosition::TopRight as i32, 3);
        assert_eq!(
            CameraPreviewSnapPosition::MAX_VALUE,
            CameraPreviewSnapPosition::TopRight
        );
        assert_eq!(CaptureModeType::Video as i32, 1);
        assert_eq!(CaptureModeSource::Window as i32, 2);
        assert_eq!(CaptureAllowance::DisallowedByHdcp as i32, 2);
        assert_eq!(FineTunePosition::None as i32, 0);
        assert_eq!(FineTunePosition::LeftEdge as i32, 9);
        assert_eq!(AudioRecordingMode::SystemAndMicrophone as i32, 3);
        assert_eq!(
            AudioRecordingMode::MAX_VALUE,
            AudioRecordingMode::SystemAndMicrophone
        );
        assert_eq!(BehaviorType::Sunfish as i32, 3);
        assert_eq!(SessionType::Real as i32, 1);
        assert_eq!(PerformCaptureType::Sunfish as i32, 4);
        assert_eq!(ActionButtonViewId::SmartActionsButton as i32, 1);
        assert_eq!(ActionButtonViewId::ScannerButton as i32, 4);
    }

    #[test]
    fn to_int_gives_the_recording_value() {
        assert_eq!(to_int(RecordingType::WebM), 0);
        assert_eq!(to_int(RecordingType::Gif), 1);
    }

    #[test]
    fn rank_compares_by_type_then_weight() {
        let other_zero = ActionButtonRank::new(ActionButtonType::Other, 0);
        let other_one = ActionButtonRank::new(ActionButtonType::Other, 1);
        let scanner_zero = ActionButtonRank::new(ActionButtonType::Scanner, 0);
        let sunfish_five = ActionButtonRank::new(ActionButtonType::Sunfish, 5);

        assert_eq!(other_zero.partial_cmp(&other_one), Some(Ordering::Less));
        assert_eq!(other_one.partial_cmp(&other_zero), Some(Ordering::Greater));
        assert_eq!(other_zero.partial_cmp(&other_zero), Some(Ordering::Equal));
        // A higher type is greater, whatever the weights.
        assert_eq!(other_one.partial_cmp(&scanner_zero), Some(Ordering::Less));
        assert_eq!(
            scanner_zero.partial_cmp(&other_one),
            Some(Ordering::Greater)
        );
        assert_eq!(
            scanner_zero.partial_cmp(&sunfish_five),
            Some(Ordering::Less)
        );
        assert_eq!(
            sunfish_five.partial_cmp(&scanner_zero),
            Some(Ordering::Greater)
        );
    }

    #[test]
    fn rank_keeps_the_fields_it_was_built_with() {
        let rank = ActionButtonRank::new(ActionButtonType::CopyText, -3);
        assert_eq!(rank.r#type, ActionButtonType::CopyText);
        assert_eq!(rank.weight, -3);
    }
}
