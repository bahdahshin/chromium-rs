// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/visited_url_ranking/public/fetch_result.h` and `fetch_result.cc`.

use std::collections::BTreeMap;

use components_visited_url_ranking_s1::url_visit::URLVisitVariant;

/// `visited_url_ranking::URLMergeKey`: the key that ties URL visit data to a
/// URL.
pub type URLMergeKey = String;

/// `visited_url_ranking::FetchResult`: the outcome of a fetch, with the URL
/// visit data that it found.
#[derive(Debug)]
pub struct FetchResult {
    /// Captures the fetch operation's outcome, being either success or failure.
    pub status: FetchResultStatus,
    /// URL visit data tied to a specific URL key and used for computing
    /// `URLVisit` entries. A `std::map` is ordered by key, so this is a
    /// `BTreeMap`.
    pub data: BTreeMap<URLMergeKey, URLVisitVariant>,
}

/// `FetchResult::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchResultStatus {
    Error = 0,
    Success = 1,
}

impl FetchResult {
    /// `FetchResult(Status status_arg, std::map<URLMergeKey, URLVisitVariant>
    /// data_arg)`.
    pub fn new(status: FetchResultStatus, data: BTreeMap<URLMergeKey, URLVisitVariant>) -> Self {
        Self { status, data }
    }
}
