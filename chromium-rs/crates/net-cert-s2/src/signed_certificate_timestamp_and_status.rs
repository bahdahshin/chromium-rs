// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/signed_certificate_timestamp_and_status.h` and
//! `net/cert/signed_certificate_timestamp_and_status.cc`.
//!
//! The struct and its constructor are in `net-ssl-s1`, which `SSLInfo` uses,
//! so this module re-exports them. The constructor is the one that the .cc file
//! defines. The SCT type of this crate implements the trait
//! `SignedCertificateTimestamp` of that crate.

pub use net_ssl_s1::signed_certificate_timestamp_and_status::{
    SignedCertificateTimestampAndStatus, SignedCertificateTimestampAndStatusList,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use net_ssl_s1::sct_status_flags::SctVerifyStatus;

    use super::SignedCertificateTimestampAndStatus;
    use crate::signed_certificate_timestamp::SignedCertificateTimestamp;

    #[test]
    fn constructor_keeps_sct_and_status() {
        let sct = Arc::new(SignedCertificateTimestamp::default());
        let entry =
            SignedCertificateTimestampAndStatus::new(Some(sct.clone()), SctVerifyStatus::Ok);
        assert_eq!(entry.status, SctVerifyStatus::Ok);
        assert!(entry.sct.is_some());
    }
}
