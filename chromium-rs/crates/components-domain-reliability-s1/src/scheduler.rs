// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the declarations in components/domain_reliability/scheduler.h.
//! `DomainReliabilityScheduler` itself is implemented in scheduler.cc, which
//! is not in this slice, so only its parameters are here.

use chromium_base::time::TimeDelta;

/// `DomainReliabilityScheduler::Params`. The defaults come from field trials,
/// see `Support::scheduler_params`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Params {
    pub minimum_upload_delay: TimeDelta,
    pub maximum_upload_delay: TimeDelta,
    pub upload_retry_interval: TimeDelta,
}
