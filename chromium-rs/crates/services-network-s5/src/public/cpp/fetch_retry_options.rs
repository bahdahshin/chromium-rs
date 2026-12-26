// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/fetch_retry_options.{h,cc}`.
//!
//! The C++ special members (copy, move and destruction) and `operator==` are
//! the ones Rust derives for the struct.

use chromium_base::time::TimeDelta;

/// `network::FetchRetryOptions`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FetchRetryOptions {
    pub max_attempts: u32,
    pub initial_delay: Option<TimeDelta>,
    pub backoff_factor: Option<f64>,
    pub max_age: Option<TimeDelta>,
    pub retry_after_unload: bool,
    pub retry_non_idempotent: bool,
    pub retry_only_if_server_unreached: bool,
}
