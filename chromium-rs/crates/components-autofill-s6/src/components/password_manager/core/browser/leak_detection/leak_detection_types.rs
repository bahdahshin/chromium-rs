// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/
//! leak_detection_types.h`.

/// `LeakDetectionError`: why a leak check failed. Used in metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum LeakDetectionError {
    /// The user isn't signed-in to Chrome.
    NotSignIn = 0,
    /// Error obtaining a token.
    TokenRequestFailure = 1,
    /// Error in hashing/encrypting for the request.
    HashingFailure = 2,
    /// Error obtaining a valid server response.
    InvalidServerResponse = 3,
    /// Error related to network connection.
    NetworkError = 4,
    /// The user ran out of quota.
    QuotaLimit = 5,
}

impl LeakDetectionError {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::QuotaLimit;
}

/// `LeakDetectionUrlType`: the kind of URL a leak check was made for. Used in
/// metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum LeakDetectionUrlType {
    Https = 0,
    Localhost = 1,
    Http = 2,
    PrivateOrIntranetIp = 3,
    AndroidApp = 4,
    Other = 5,
}

impl LeakDetectionUrlType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Other;
}

/// `IsLeaked`: `base::StrongAlias<IsLeakedTag, bool>`. The newtype keeps the
/// result of a check distinct from other booleans.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IsLeaked(pub bool);
