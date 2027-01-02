// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/mojom/image_capture_types.{h,cc}`.

use chromium_mojom::media::capture::mojom::image_capture::{PhotoState, Range};

/// `mojo::CreateEmptyPhotoState`: a photo state with every range set to its
/// empty value, no torch, red eye reduction set to `NEVER`, and no supported
/// modes.
pub fn create_empty_photo_state() -> PhotoState {
    PhotoState {
        height: Range::default(),
        width: Range::default(),
        exposure_compensation: Range::default(),
        exposure_time: Range::default(),
        color_temperature: Range::default(),
        iso: Range::default(),
        brightness: Range::default(),
        contrast: Range::default(),
        saturation: Range::default(),
        sharpness: Range::default(),
        pan: Range::default(),
        tilt: Range::default(),
        zoom: Range::default(),
        focus_distance: Range::default(),
        torch: false,
        red_eye_reduction: Default::default(),
        supported_background_blur_modes: Vec::new(),
        supported_eye_gaze_correction_modes: Vec::new(),
        supported_face_framing_modes: Vec::new(),
        supported_background_segmentation_mask_states: Vec::new(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::media::capture::mojom::image_capture::RedEyeReduction;

    #[test]
    fn empty_photo_state_has_no_modes_and_no_torch() {
        let state = create_empty_photo_state();
        assert!(!state.torch);
        assert_eq!(state.red_eye_reduction, RedEyeReduction::NEVER);
        assert!(state.supported_background_blur_modes.is_empty());
        assert!(state.supported_eye_gaze_correction_modes.is_empty());
        assert!(state.supported_face_framing_modes.is_empty());
        assert!(state
            .supported_background_segmentation_mask_states
            .is_empty());
        assert_eq!(state.zoom, Range::default());
        assert_eq!(state.focus_distance, Range::default());
    }
}
