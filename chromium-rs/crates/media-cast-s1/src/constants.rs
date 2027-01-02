// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cast/constants.h`.

use chromium_base::time::TimeDelta;

/// `media::cast::Specifications`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Specifications {
    /// This is an important system-wide constant. This limits how much history
    /// the implementation must retain in order to process the acknowledgements
    /// of past frames.
    ///
    /// This value is carefully chosen such that it fits in the 8-bits range for
    /// frame IDs. It is also less than half of the full 8-bits range such that
    /// logic can handle wrap around and compare two frame IDs meaningfully.
    MaxUnackedFrames = 120,
    /// The spec declares RTP timestamps must always have a timebase of 90000
    /// ticks per second for video.
    VideoFrequency = 90000,
}

/// `kRtcpReportInterval`.
pub const RTCP_REPORT_INTERVAL: TimeDelta = TimeDelta::from_millis(500);

/// `media::cast::OperationalStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationalStatus {
    /// Client should not send frames yet (sender), or should not expect to
    /// receive frames yet (receiver).
    StatusUninitialized,
    /// Client may now send or receive frames.
    StatusInitialized,
    /// Codec is being re-initialized. Client may continue sending frames, but
    /// some may be ignored/dropped until a transition back to
    /// `StatusInitialized`.
    StatusCodecReinitPending,
    /// Session has halted due to invalid configuration.
    StatusInvalidConfiguration,
    /// Session has halted due to an unsupported codec.
    StatusUnsupportedCodec,
    /// Session has halted due to a codec initialization failure. This can be
    /// reported after `StatusInitialized` or `StatusCodecReinitPending` if the
    /// codec was re-initialized during the session.
    StatusCodecInitFailed,
    /// Session has halted due to a codec runtime failure.
    StatusCodecRuntimeError,
}

/// `media::cast::CastStreamingFrameDropReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastStreamingFrameDropReason {
    /// The frame was not dropped.
    NotDropped = 0,
    /// Reported by the FrameSender implementation.
    TooManyFramesInFlight = 1,
    BurstThresholdExceeded = 2,
    InFlightDurationTooHigh = 3,
    /// Reported by openscreen::Sender as the EnqueueFrameResult. The payload is
    /// too large, typically meaning several dozen megabytes or more.
    PayloadTooLarge = 4,
    /// Surpassed the max number of FrameIds in flight.
    ReachedIdSpanLimit = 5,
    /// Too large of a media duration in flight. Dropping the frame before
    /// encoding (`InFlightDurationTooHigh`) is strongly preferred, but in some
    /// rare cases the frame may be dropped after encoding instead.
    InFlightDurationTooHighAfterEncoding = 6,
    /// Reported by the OpenscreenFrameSender.
    InvalidReferencedFrameId = 7,
    /// Reported by the VideoSender when the encoder dropped the frame (e.g. due
    /// to rate control) and produced no output.
    DroppedByEncoder = 8,
}

impl CastStreamingFrameDropReason {
    /// `CastStreamingFrameDropReason::kMaxValue`: the maximum enum value above.
    pub const MAX_VALUE: Self = Self::DroppedByEncoder;
}
