// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/carrier_lock/common.h`.

/// `ash::carrier_lock::Result`. The values are stored in logs and reported in
/// metrics, so they must not be reordered or renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Result {
    Success = 0,
    // Modem setup errors.
    InvalidSignature = 1,
    InvalidImei = 2,
    InvalidTimestamp = 3,
    NetworkListTooLarge = 4,
    AlgorithmNotSupported = 5,
    FeatureNotSupported = 6,
    DecodeOrParsingError = 7,
    HandlerNotInitialized = 8,
    OperationNotSupported = 9,
    ModemInternalError = 10,
    // Manager initialization errors.
    InvalidNetworkHandler = 11,
    InvalidModemHandler = 12,
    InvalidAuxHandlers = 13,
    ModemNotFound = 14,
    SerialProviderFailed = 15,
    // Common errors for FCM, PSM and config handlers.
    HandlerBusy = 16,
    RequestFailed = 17,
    InitializationFailed = 18,
    ConnectionError = 19,
    InvalidInput = 20,
    ServerInternalError = 21,
    InvalidResponse = 22,
    // PSM specific errors.
    CreatePsmClientFailed = 23,
    CreateOprfRequestFailed = 24,
    InvalidOprfReply = 25,
    CreateQueryRequestFailed = 26,
    InvalidQueryReply = 27,
    // Config parsing errors.
    NoLockConfiguration = 28,
    InvalidConfiguration = 29,
    LockedWithoutTopic = 30,
    EmptySignedConfiguration = 31,
}

/// `kMaxValue`: the last value of [`Result`].
pub const MAX_VALUE: Result = Result::EmptySignedConfiguration;

/// `ash::carrier_lock::Callback`.
pub type Callback = Box<dyn FnOnce(Result)>;
