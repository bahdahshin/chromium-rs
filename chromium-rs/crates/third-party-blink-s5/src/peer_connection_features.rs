// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `modules/peerconnection/peer_connection_features.h` and `.cc`: the
//! WebRTC feature flags.

use chromium_base::feature::Feature;

/// Keep the metadata of RTC encoded frames after they are neutered.
pub const WEB_RTC_ENCODED_TRANSFORM_REMEMBER_METADATA: Feature = Feature {
    name: "WebRtcEncodedTransformRememberMetadata",
    enabled_by_default: true,
};

/// Keep the type ("key" or "delta") of an RTCEncodedVideoFrame after it is
/// neutered.
pub const WEB_RTC_ENCODED_TRANSFORM_REMEMBER_VIDEO_FRAME_TYPE: Feature = Feature {
    name: "WebRtcEncodedTransformRememberVideoFrameType",
    enabled_by_default: true,
};

/// Encrypting RTP header extensions using RFC 6904, if requested.
pub const WEB_RTC_ENCRYPTED_RTP_HEADER_EXTENSIONS: Feature = Feature {
    name: "WebRtcEncryptedRtpHeaderExtensions",
    enabled_by_default: true,
};

/// Re-enable after the standards-compliant behavior covers stats updates.
pub const WEB_RTC_GENERATE_REMOTE_TRACK_IDS: Feature = Feature {
    name: "WebRtcGenerateRemoteTrackIds",
    enabled_by_default: false,
};

/// Kill switch: keeps pendingRemoteDescription null during the implicit
/// rollback to "stable".
pub const WEB_RTC_IMPLICIT_ROLLBACK_CLEARS_PENDING_REMOTE_DESCRIPTION: Feature = Feature {
    name: "WebRtcImplicitRollbackClearsPendingRemoteDescription",
    enabled_by_default: true,
};

/// Kill switch: an operation on the operations chain stays on the chain until
/// its promise has settled on the main thread.
pub const WEB_RTC_OPERATIONS_CHAIN_TRACKS_UNSETTLED_PROMISES: Feature = Feature {
    name: "WebRtcOperationsChainTracksUnsettledPromises",
    enabled_by_default: true,
};

/// Kill switch: the RTCIceTransport adapter reports the states that the native
/// transport has passed through.
pub const WEB_RTC_REPLAY_MISSED_ICE_TRANSPORT_STATES: Feature = Feature {
    name: "WebRtcReplayMissedIceTransportStates",
    enabled_by_default: true,
};

/// Frames sent to an RTCRtpScriptTransformer's writable must come from the
/// transformer's readable, in the same order.
pub const WEB_RTC_RTP_SCRIPT_TRANSFORMER_FRAME_RESTRICTIONS: Feature = Feature {
    name: "WebRtcRtpScriptTransformerFrameRestrictions",
    enabled_by_default: true,
};
