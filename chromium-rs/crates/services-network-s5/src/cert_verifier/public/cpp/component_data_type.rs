// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/cert_verifier/public/cpp/component_data_type.h`.
//!
//! The C++ `kPKIMetadata` and `kMtcMetadata` are compiled in only with the
//! build flags `IS_CT_SUPPORTED`, `CHROME_KEY_PINNING_SUPPORTED` and
//! `CHROME_ROOT_STORE_SUPPORTED`, which are not in the tree. The enum here has
//! every value, as in a build with all of them set.

use std::collections::BTreeSet;

/// `cert_verifier::ComponentDataType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ComponentDataType {
    kPKIMetadata = 0,
    kMtcMetadata = 1,
    kCRLSet = 2,
}

impl ComponentDataType {
    /// `kMinValue`.
    pub const kMinValue: Self = Self::kPKIMetadata;
    /// `kMaxValue`.
    pub const kMaxValue: Self = Self::kCRLSet;
}

/// `cert_verifier::ComponentDataTypeSet`, which is `base::EnumSet`. There is no
/// `EnumSet` in the tree, so this is an ordered set.
pub type ComponentDataTypeSet = BTreeSet<ComponentDataType>;
