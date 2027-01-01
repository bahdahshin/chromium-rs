// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/remoting/triggers.h`.
//!
//! The reasons why remoting starts and stops. The values are the ones of the
//! C++ enums, which are also used in metrics.

/// Why remoting starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartTrigger {
    UnknownStartTrigger = 0,
    EnteredFullscreen = 1,
    BecameDominantContent = 2,
    EnabledByPage = 3,
    SinkAvailable = 4,
    PlayCommand = 5,
    RequestedByBrowser = 10,
    SupportedAudioCodec = 6,
    SupportedVideoCodec = 7,
    SupportedAudioAndVideoCodecs = 8,
    CdmReady = 9,
    PixelRateReady = 11,
}

/// The largest value of `StartTrigger`.
pub const START_TRIGGER_MAX: StartTrigger = StartTrigger::PixelRateReady;

/// Why remoting stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopTrigger {
    UnknownStopTrigger = 0,
    RouteTerminated = 1,
    MediaElementDestroyed = 2,
    ExitedFullscreen = 3,
    BecameAuxiliaryContent = 4,
    DisabledByPage = 5,
    StartRace = 6,
    UnsupportedAudioCodec = 7,
    UnsupportedVideoCodec = 8,
    UnsupportedAudioAndVideoCodecs = 9,
    DecryptionError = 10,
    ReceiverInitializeFailed = 11,
    ReceiverPipelineError = 12,
    FrameDropRateHigh = 13,
    PacingTooSlowly = 14,
    PeersOutOfSync = 15,
    RpcInvalid = 16,
    DataPipeCreateError = 17,
    MojoDisconnected = 18,
    DataPipeWriteError = 24,
    MessageSendFailed = 19,
    DataSendFailed = 20,
    UnexpectedFailure = 21,
    ServiceGone = 22,
    UserDisabled = 23,
    MediaElementFrozen = 25,
}

/// The largest value of `StopTrigger`.
pub const STOP_TRIGGER_MAX: StopTrigger = StopTrigger::MediaElementFrozen;
