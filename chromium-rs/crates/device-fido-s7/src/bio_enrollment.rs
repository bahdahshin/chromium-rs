// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `device/fido/bio/enrollment.h` that `fido_authenticator.h`
//! needs: the response of a biometric enrollment command and the enums that
//! it uses. The request types and `BioEnrollmentResponse::Parse` are not in
//! this slice.

use std::collections::BTreeMap;

/// `device::BioEnrollmentModality`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BioEnrollmentModality {
    Fingerprint = 0x01,
}

/// `device::BioEnrollmentFingerprintKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BioEnrollmentFingerprintKind {
    Touch = 0x01,
    Swipe = 0x02,
}

/// `device::BioEnrollmentSampleStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BioEnrollmentSampleStatus {
    Good = 0x00,
    TooHigh = 0x01,
    TooLow = 0x02,
    TooLeft = 0x03,
    TooRight = 0x04,
    TooFast = 0x05,
    TooSlow = 0x06,
    PoorQuality = 0x07,
    TooSkewed = 0x08,
    TooShort = 0x09,
    MergeFailure = 0x0A,
    Exists = 0x0B,
    NoUserActivity = 0x0D,
    NoUserPresenceTransition = 0x0E,
}

/// `device::BioEnrollmentResponse`: the fields of a biometric enrollment
/// response. Each field is present only if the authenticator sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BioEnrollmentResponse {
    pub modality: Option<BioEnrollmentModality>,
    pub fingerprint_kind: Option<BioEnrollmentFingerprintKind>,
    pub max_samples_for_enroll: Option<u8>,
    pub template_id: Option<Vec<u8>>,
    pub last_status: Option<BioEnrollmentSampleStatus>,
    pub remaining_samples: Option<u8>,
    pub template_infos: Option<BTreeMap<Vec<u8>, String>>,
    pub max_template_friendly_name: Option<u32>,
}
