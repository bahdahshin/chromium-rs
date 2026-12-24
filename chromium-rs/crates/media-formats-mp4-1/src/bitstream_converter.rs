// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interface for converting bitstreams. Port of
//! `media/formats/mp4/bitstream_converter.{h,cc}`.
//!
//! The C++ class is reference counted. Rust owns the converter directly, so
//! there is no reference count here. The C++ `Analyze()` is a protected
//! virtual method. It is an inherent method of the H.264 converter in this
//! crate, not part of this trait.

use crate::subsample_entry::SubsampleEntry;

/// What a conversion found about a frame. The C++ uses `std::optional`
/// because not every analysis is implemented for every converter.
#[derive(Debug, Default)]
pub struct AnalysisResult {
    pub is_conformant: Option<bool>,
    pub is_keyframe: Option<bool>,
    pub is_sei_recovery_point: Option<bool>,
}

impl Clone for AnalysisResult {
    /// Copies `is_conformant` and `is_keyframe`. Like the C++ copy
    /// constructor, the copy does not carry `is_sei_recovery_point`.
    fn clone(&self) -> Self {
        Self {
            is_conformant: self.is_conformant,
            is_keyframe: self.is_keyframe,
            is_sei_recovery_point: None,
        }
    }
}

/// Converts frames to the format a decoder needs.
pub trait BitstreamConverter {
    /// Converts one frame in place and analyzes it.
    ///
    /// `frame_buf` holds the input frame and receives the converted frame.
    /// `subsamples` describes the clear and encrypted bytes of the frame, and
    /// is updated to match the converted frame. `is_keyframe` is the caller's
    /// view of whether the frame is a key frame; the analysis overrides it
    /// when it can tell. Returns `false` when the conversion fails.
    fn convert_and_analyze_frame(
        &self,
        frame_buf: &mut Vec<u8>,
        is_keyframe: bool,
        subsamples: &mut Vec<SubsampleEntry>,
        analysis_result: &mut AnalysisResult,
    ) -> bool;
}
