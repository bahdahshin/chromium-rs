// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/common/client_side_detection_enums.h`.

/// An event of client-side detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum ClientSideDetectionEvent {
    TriggerStartsPreClassification = 0,
    PreClassificationCheckComplete = 1,
    ImageClassificationBegin = 2,
    ImageClassificationComplete = 3,
    VerdictProtoParseComplete = 4,
    LocalModelResultComplete = 5,
    ImageEmbeddingBegin = 6,
    ImageEmbeddingComplete = 7,
    IntelligentScanBegin = 8,
    IntelligentScanComplete = 9,
    MiscellaneousFieldsAdded = 10,
    NetworkRequestSent = 11,
    NetworkResponseReceived = 12,
    WarningShown = 13,
}

impl ClientSideDetectionEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: ClientSideDetectionEvent = ClientSideDetectionEvent::WarningShown;
}

/// How a client-side allowlist matched a URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum ClientSideAllowlistMatchResult {
    NoMatch = 0,
    CsdMatch = 1,
    HighConfidenceMatch = 2,
    /// Deprecated.
    DeprecatedCsdAndHighConfidenceMatch = 3,
}

impl ClientSideAllowlistMatchResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: ClientSideAllowlistMatchResult =
        ClientSideAllowlistMatchResult::DeprecatedCsdAndHighConfidenceMatch;
}

/// The order of a forced ping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum ForceRequestPingOrder {
    FirstPing = 0,
    SecondPing = 1,
}

impl ForceRequestPingOrder {
    /// `kMaxValue`.
    pub const MAX_VALUE: ForceRequestPingOrder = ForceRequestPingOrder::SecondPing;
}

/// An event of a delayed forced ping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum DelayedForceRequestPingEvent {
    Scheduled = 0,
    Started = 1,
    Cancelled = 2,
    Sent = 3,
    SkippedUrlChanged = 4,
    SkippedInnerTextUnchanged = 5,
}

impl DelayedForceRequestPingEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: DelayedForceRequestPingEvent =
        DelayedForceRequestPingEvent::SkippedInnerTextUnchanged;
}

/// The status of capturing a screenshot for a multimodal request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum MultimodalScreenshotCaptureStatus {
    Success = 0,
    TabNotVisibleOrUrlChanged = 1,
    RenderWidgetHostViewUnavailable = 2,
    CopyFromSurfaceFailed = 3,
    EmptyBitmap = 4,
    EncodingFailed = 5,
    WebStateUnavailable = 6,
    PageContextFailed = 7,
    SnapshotMissing = 8,
    Base64DecodeFailed = 9,
    CopyFromSurfaceTimedOut = 10,
}

impl MultimodalScreenshotCaptureStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: MultimodalScreenshotCaptureStatus =
        MultimodalScreenshotCaptureStatus::CopyFromSurfaceTimedOut;
}
