// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/renderer/platform/peerconnection/rtc_video_decoder_fallback_recorder.h` and `.cc`.
//!
//! `base::UmaHistogramEnumeration` records into the process histograms. Here
//! the histograms are passed in as a [`Histograms`] recorder, which the tests
//! read back.

use chromium_base::metrics::Histograms;
use media_base_s3::video_codecs::VideoCodec;

/// `blink::RTCVideoDecoderFallbackReason`. The values are recorded in
/// histograms, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum RTCVideoDecoderFallbackReason {
    SpatialLayers = 0,
    ConsecutivePendingBufferOverflow = 1,
    ReinitializationFailed = 2,
    PreviousErrorOnDecode = 3,
    PreviousErrorOnRegisterCallback = 4,
    ConsecutivePendingBufferOverflowDuringInit = 5,
    ParseErrorOnResolutionCheck = 6,
    TooManyInstancesAndSmallResolution = 7,
    UnsupportedResolution = 8,
}

impl RTCVideoDecoderFallbackReason {
    /// `kMaxValue`: the last reason, which the histograms use as their bound.
    pub const MAX_VALUE: Self = Self::UnsupportedResolution;
}

/// `blink::RecordRTCVideoDecoderFallbackReason`: records `fallback_reason` in
/// the histogram of `codec`. Codecs other than H.264, VP8 and VP9 go to the
/// `Other` histogram.
pub fn record_rtc_video_decoder_fallback_reason(
    histograms: &Histograms,
    codec: VideoCodec,
    fallback_reason: RTCVideoDecoderFallbackReason,
) {
    let name = match codec {
        VideoCodec::H264 => "Media.RTCVideoDecoderFallbackReason.H264",
        VideoCodec::VP8 => "Media.RTCVideoDecoderFallbackReason.Vp8",
        VideoCodec::VP9 => "Media.RTCVideoDecoderFallbackReason.Vp9",
        _ => "Media.RTCVideoDecoderFallbackReason.Other",
    };
    histograms.record(name, i64::from(fallback_reason as i32));
}
