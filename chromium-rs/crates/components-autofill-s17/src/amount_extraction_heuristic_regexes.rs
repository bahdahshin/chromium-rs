// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/amount_extraction_heuristic_regexes.{h,cc}`.
//!
//! The C++ class is a process-wide singleton, `GetInstance()`. Here it is a
//! thread-local, reached through [`with_instance`]. The patterns are only
//! strings: this crate does not run them.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;
use chromium_proto::components::autofill::core::browser::payments::amount_extraction_heuristic_regexes::HeuristicRegexes;
use chromium_proto::wire::Message;

use crate::amount_extraction_metrics::{
    log_amount_extraction_component_installation_result,
    AmountExtractionComponentInstallationResult,
};

/// `kDefaultKeywordPattern`.
const DEFAULT_KEYWORD_PATTERN: &str = "^(Order Total|Total):?$";
/// `kDefaultAmountPatternPattern`.
const DEFAULT_AMOUNT_PATTERN: &str = r"(?:\$)\s*\d{1,3}(?:[.,]\d{3})*(?:[.,]\d{2})?";
/// `kDefaultNumberOfAncestorLevelsToSearch`.
const DEFAULT_NUMBER_OF_ANCESTOR_LEVELS_TO_SEARCH: u32 = 6;

/// `AmountExtractionHeuristicRegexes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmountExtractionHeuristicRegexes {
    /// A keyword pattern used in the DOM search. `None` means the default.
    keyword_pattern: Option<String>,
    /// An amount pattern used in the DOM search. `None` means the default.
    amount_pattern: Option<String>,
    /// The number of ancestor levels to search.
    number_of_ancestor_levels_to_search: u32,
}

impl Default for AmountExtractionHeuristicRegexes {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    static INSTANCE: RefCell<AmountExtractionHeuristicRegexes> =
        RefCell::new(AmountExtractionHeuristicRegexes::new());
}

/// `GetInstance()`: runs `f` with this thread's instance.
///
/// # Panics
///
/// Panics if `f` calls `with_instance` again on the same thread.
pub fn with_instance<R>(f: impl FnOnce(&mut AmountExtractionHeuristicRegexes) -> R) -> R {
    INSTANCE.with(|instance| f(&mut instance.borrow_mut()))
}

impl AmountExtractionHeuristicRegexes {
    /// The constructor: all patterns are the defaults.
    pub fn new() -> Self {
        Self {
            keyword_pattern: None,
            amount_pattern: None,
            number_of_ancestor_levels_to_search: DEFAULT_NUMBER_OF_ANCESTOR_LEVELS_TO_SEARCH,
        }
    }

    /// `PopulateStringFromComponent`: updates the patterns from a serialized
    /// `HeuristicRegexes` proto. Returns false if the bytes do not parse or the
    /// proto has no generic details. The patterns are unchanged in that case.
    /// A pattern that the proto leaves out becomes the default.
    pub fn populate_string_from_component(
        &mut self,
        histograms: &Histograms,
        binary_pb: &[u8],
    ) -> bool {
        let Ok(heuristic_regexes) = HeuristicRegexes::decode(binary_pb) else {
            log_amount_extraction_component_installation_result(
                histograms,
                AmountExtractionComponentInstallationResult::ParsingToProtoFailed,
            );
            return false;
        };
        if !heuristic_regexes.has_generic_details() {
            log_amount_extraction_component_installation_result(
                histograms,
                AmountExtractionComponentInstallationResult::EmptyGenericDetails,
            );
            return false;
        }
        let details = heuristic_regexes.generic_details();
        self.keyword_pattern = details
            .has_keyword_pattern()
            .then(|| details.keyword_pattern().to_owned());
        self.amount_pattern = details
            .has_amount_pattern()
            .then(|| details.amount_pattern().to_owned());
        self.number_of_ancestor_levels_to_search = details.number_of_ancestor_levels_to_search();
        log_amount_extraction_component_installation_result(
            histograms,
            AmountExtractionComponentInstallationResult::Successful,
        );
        true
    }

    /// `keyword_pattern()`.
    pub fn keyword_pattern(&self) -> &str {
        self.keyword_pattern
            .as_deref()
            .unwrap_or(DEFAULT_KEYWORD_PATTERN)
    }

    /// `amount_pattern()`.
    pub fn amount_pattern(&self) -> &str {
        self.amount_pattern
            .as_deref()
            .unwrap_or(DEFAULT_AMOUNT_PATTERN)
    }

    /// `number_of_ancestor_levels_to_search()`.
    pub fn number_of_ancestor_levels_to_search(&self) -> u32 {
        self.number_of_ancestor_levels_to_search
    }

    /// `ResetRegexStringPatternsForTesting`.
    pub fn reset_regex_string_patterns_for_testing(&mut self) {
        self.keyword_pattern = None;
        self.amount_pattern = None;
        self.number_of_ancestor_levels_to_search = DEFAULT_NUMBER_OF_ANCESTOR_LEVELS_TO_SEARCH;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::autofill::core::browser::payments::amount_extraction_heuristic_regexes::HeuristicRegexes_GenericDetails;

    const RESULT: &str = "Autofill.AmountExtraction.HeuristicRegexesComponentInstallationResult";

    fn details(keyword: Option<&str>, amount: Option<&str>, levels: Option<u32>) -> Vec<u8> {
        let generic = HeuristicRegexes_GenericDetails {
            keyword_pattern: keyword.map(str::to_owned),
            amount_pattern: amount.map(str::to_owned),
            number_of_ancestor_levels_to_search: levels,
            ..Default::default()
        };
        let regexes = HeuristicRegexes {
            generic_details: Some(generic),
            ..Default::default()
        };
        regexes.encode()
    }

    #[test]
    fn empty_proto() {
        let histograms = Histograms::default();
        let mut regexes = AmountExtractionHeuristicRegexes::new();
        assert!(!regexes.populate_string_from_component(&histograms, &[]));
        assert_eq!(1, histograms.count(RESULT, 5));
    }

    #[test]
    fn bad_proto() {
        let histograms = Histograms::default();
        let mut regexes = AmountExtractionHeuristicRegexes::new();
        assert!(!regexes.populate_string_from_component(&histograms, b"rrr"));
        assert_eq!(1, histograms.count(RESULT, 4));
    }

    #[test]
    fn parsing_successful() {
        let histograms = Histograms::default();
        let mut regexes = AmountExtractionHeuristicRegexes::new();
        let bytes = details(Some("Total Amount"), Some("$123.00"), Some(4));
        assert!(regexes.populate_string_from_component(&histograms, &bytes));
        assert_eq!(regexes.keyword_pattern(), "Total Amount");
        assert_eq!(regexes.amount_pattern(), "$123.00");
        assert_eq!(regexes.number_of_ancestor_levels_to_search(), 4);
        assert_eq!(1, histograms.count(RESULT, 0));
    }

    #[test]
    fn parsing_successful_with_default_values() {
        let mut regexes = AmountExtractionHeuristicRegexes::new();
        regexes.reset_regex_string_patterns_for_testing();
        assert_eq!(regexes.keyword_pattern(), "^(Order Total|Total):?$");
        assert_eq!(
            regexes.amount_pattern(),
            r"(?:\$)\s*\d{1,3}(?:[.,]\d{3})*(?:[.,]\d{2})?"
        );
        assert_eq!(regexes.number_of_ancestor_levels_to_search(), 6);
    }
}
