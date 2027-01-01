// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Names of `components/webapps/services/web_app_origin_association/web_app_origin_association_uma_util.{h,cc}`.
//!
//! That file is ported in `components_enterprise_s3`, which owns it. This
//! module gives the names that the parser of this crate uses, and does not
//! port the file again.

use chromium_base::metrics::Histograms;

pub use components_enterprise_s3::web_app_origin_association_uma_util::{
    FetchResult, ParseResult, WebAppOriginAssociationMetrics,
};

/// `Webapp.WebAppOriginAssociationFetchResult`.
pub const FETCH_RESULT_HISTOGRAM: &str = "Webapp.WebAppOriginAssociationFetchResult";

/// `Webapp.WebAppOriginAssociationParseResult`.
pub const PARSE_RESULT_HISTOGRAM: &str = "Webapp.WebAppOriginAssociationParseResult";

/// `WebAppOriginAssociationMetrics::ParseResult::kMaxValue`.
pub const PARSE_RESULT_MAX_VALUE: ParseResult = ParseResult::ParseFailedInvalidJson;

/// `WebAppOriginAssociationMetrics::RecordParseResult`.
pub fn record_parse_result(histograms: &Histograms, result: ParseResult) {
    WebAppOriginAssociationMetrics::record_parse_result(histograms, result);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_parse_result_records_the_enum_value() {
        let histograms = Histograms::default();
        record_parse_result(&histograms, ParseResult::ParseSucceeded);
        record_parse_result(&histograms, ParseResult::ParseFailedInvalidJson);
        assert_eq!(histograms.samples(PARSE_RESULT_HISTOGRAM), vec![0, 2]);
    }

    #[test]
    fn max_value_is_the_last_parse_result() {
        assert_eq!(PARSE_RESULT_MAX_VALUE as i64, 2);
        assert_eq!(
            FETCH_RESULT_HISTOGRAM,
            "Webapp.WebAppOriginAssociationFetchResult"
        );
    }
}
