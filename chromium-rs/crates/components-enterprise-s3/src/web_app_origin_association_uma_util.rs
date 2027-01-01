// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/webapps/services/web_app_origin_association/web_app_origin_association_uma_util.{h,cc}`.

use chromium_base::metrics::Histograms;

/// `WebAppOriginAssociationMetrics`.
pub struct WebAppOriginAssociationMetrics;

/// Result of fetching an origin association file. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchResult {
    FetchSucceed = 0,
    FetchFailedNoResponseBody = 1,
    FetchFailedInvalidUrl = 2,
}

/// Result of parsing an origin association file. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseResult {
    ParseSucceeded = 0,
    ParseFailedNotADictionary = 1,
    ParseFailedInvalidJson = 2,
}

impl WebAppOriginAssociationMetrics {
    /// Records `Webapp.WebAppOriginAssociationFetchResult`.
    pub fn record_fetch_result(histograms: &Histograms, result: FetchResult) {
        histograms.record(
            "Webapp.WebAppOriginAssociationFetchResult",
            i64::from(result as i32),
        );
    }

    /// Records `Webapp.WebAppOriginAssociationParseResult`.
    pub fn record_parse_result(histograms: &Histograms, result: ParseResult) {
        histograms.record(
            "Webapp.WebAppOriginAssociationParseResult",
            i64::from(result as i32),
        );
    }
}
