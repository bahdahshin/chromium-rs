// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/signed_certificate_timestamp_and_status.h`. The
//! `ct::SignedCertificateTimestamp` class is in `net/cert/ct_*`, which has no
//! crate yet. Its methods are not used here, so [`SignedCertificateTimestamp`]
//! is a marker trait that the caller implements.

use std::fmt::Debug;
use std::sync::Arc;

use crate::sct_status_flags::SctVerifyStatus;

/// A signed certificate timestamp. The implementation is elsewhere.
pub trait SignedCertificateTimestamp: Debug + Send + Sync {}

/// A signed certificate timestamp and its verification status.
#[derive(Clone, Debug)]
pub struct SignedCertificateTimestampAndStatus {
    /// The SCT. `None` is the null pointer of the C++ class.
    pub sct: Option<Arc<dyn SignedCertificateTimestamp>>,
    pub status: SctVerifyStatus,
}

impl SignedCertificateTimestampAndStatus {
    /// Makes an entry from an SCT and its status.
    pub fn new(sct: Option<Arc<dyn SignedCertificateTimestamp>>, status: SctVerifyStatus) -> Self {
        SignedCertificateTimestampAndStatus { sct, status }
    }
}

impl Default for SignedCertificateTimestampAndStatus {
    /// The C++ status has no initializer. `None` is used here, so that the
    /// value is always defined.
    fn default() -> Self {
        SignedCertificateTimestampAndStatus {
            sct: None,
            status: SctVerifyStatus::None,
        }
    }
}

/// A list of signed certificate timestamps and their statuses.
pub type SignedCertificateTimestampAndStatusList = Vec<SignedCertificateTimestampAndStatus>;
