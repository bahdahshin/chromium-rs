// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/integrity_policy.{h,cc}`.

use chromium_mojom::services::network::public::mojom::integrity_policy::{
    IntegrityPolicy_Destination, IntegrityPolicy_Source,
};

/// `network::IntegrityPolicy`: the data of a parsed `Integrity-Policy` or
/// `Integrity-Policy-Report-Only` header.
///
/// The C++ struct exists because the Blink public API cannot include the
/// generated mojom header. The fields are the same as the mojom struct.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IntegrityPolicy {
    pub blocked_destinations: Vec<IntegrityPolicy_Destination>,
    pub sources: Vec<IntegrityPolicy_Source>,
    pub endpoints: Vec<String>,
    pub parsing_errors: Vec<String>,
}
