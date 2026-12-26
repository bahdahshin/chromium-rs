// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/resolve_host_request.h` and
//! `resolve_host_request.cc`.
//!
//! The C++ constructor reads `HostResolver::ResolveHostRequest`, which is in
//! `net/dns`, in no slice. The caller passes whether its address list is
//! empty, which is `completed_request.GetAddressResults().empty()`.

use chromium_base::value::Dict;
use chromium_base::value::Value;

/// `net::ResolveHostResult`: the result code of a completed DNS resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolveHostResult {
    /// The net error code of the resolution.
    pub result_code: i32,
    /// True if the resolution gave no addresses.
    pub is_address_list_empty: bool,
}

impl ResolveHostResult {
    /// `ResolveHostResult(result_code, completed_request)`.
    pub fn new(result_code: i32, is_address_list_empty: bool) -> ResolveHostResult {
        ResolveHostResult {
            result_code,
            is_address_list_empty,
        }
    }

    /// `AddToDict`: adds `net_error` and `is_address_list_empty` to `dict`.
    pub fn add_to_dict(&self, dict: &mut Dict) {
        dict.insert("net_error".to_string(), Value::Int(self.result_code));
        dict.insert(
            "is_address_list_empty".to_string(),
            Value::Bool(self.is_address_list_empty),
        );
    }
}
