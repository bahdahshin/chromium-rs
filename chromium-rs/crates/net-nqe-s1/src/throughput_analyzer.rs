// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the declarations in `net/nqe/throughput_analyzer.h`.
//!
//! `ThroughputAnalyzer` depends on `NetworkQualityEstimator` (not ported),
//! `URLRequest` (not ported) and its methods are in
//! `net/nqe/throughput_analyzer.cc`, which no crate has. Only the types and the
//! accessor for the testing flag are ported here.

use std::rc::Rc;

use chromium_base::time::TimeTicks;

/// `ThroughputObservationCallback`: called with each new throughput observation,
/// in kilobits per second.
pub type ThroughputObservationCallback = Rc<dyn Fn(i32)>;

/// `ThroughputAnalyzer::AsyncNotifyStartTransactionInfo`: the time and the
/// number of bits received when a transaction starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsyncNotifyStartTransactionInfo {
    /// The time of the start of the transaction.
    pub time: TimeTicks,
    /// The number of bits received at that time.
    pub bits_received: i64,
}

/// `ThroughputAnalyzer`: makes throughput observations. Only the state read by
/// the ported accessor is kept here.
pub struct ThroughputAnalyzer {
    /// True if throughput measurements are disabled.
    disable_throughput_measurements: bool,
}

impl ThroughputAnalyzer {
    /// `disable_throughput_measurements_for_testing`.
    pub fn disable_throughput_measurements_for_testing(&self) -> bool {
        self.disable_throughput_measurements
    }
}
