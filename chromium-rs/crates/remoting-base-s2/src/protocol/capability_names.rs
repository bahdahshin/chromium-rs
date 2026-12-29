// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The names of the capabilities that the client and the host advertise. Ports
//! `remoting/protocol/capability_names.h`.

pub const TOUCH_EVENTS_CAPABILITY: &str = "touchEvents";
pub const SEND_INITIAL_RESOLUTION: &str = "sendInitialResolution";
pub const RATE_LIMIT_RESIZE_REQUESTS: &str = "rateLimitResizeRequests";
pub const FILE_TRANSFER_CAPABILITY: &str = "fileTransfer";
pub const RTC_LOG_TRANSFER_CAPABILITY: &str = "rtcLogTransfer";
pub const REMOTE_OPEN_URL_CAPABILITY: &str = "remoteOpenUrl";
pub const REMOTE_WEBAUTHN_CAPABILITY: &str = "remoteWebAuthn";
pub const LOCK_WORKSTATION_ACTION: &str = "lockWorkstationAction";
pub const SEND_ATTENTION_SEQUENCE_ACTION: &str = "sendAttentionSequenceAction";
pub const WEBRTC_ICE_SDP_RESTART_ACTION: &str = "webrtcIceSdpRestartAction";
pub const MULTI_STREAM_CAPABILITY: &str = "multiStream";
pub const CLIENT_CONTROLLED_LAYOUT_CAPABILITY: &str = "clientControlledLayout";
pub const FRACTIONAL_COORDINATES_CAPABILITY: &str = "fractionalCoordinates";
pub const HIGH_DPI_CAPABILITY: &str = "highDpi";
pub const DEFAULT_RESIZE_CAPABILITY: &str = "defaultResize";
pub const MICROPHONE_REMOTING_CAPABILITY: &str = "microphoneRemoting";
pub const TERMINAL_MODE_CAPABILITY: &str = "terminalMode_beta";
pub const AGENT_INTEGRATION_CAPABILITY: &str = "agentIntegration";
pub const SECURITY_KEY_V2_CAPABILITY: &str = "securityKeyV2";
pub const PRIVACY_OVERLAY_CAPABILITY: &str = "privacyOverlay_alpha";
