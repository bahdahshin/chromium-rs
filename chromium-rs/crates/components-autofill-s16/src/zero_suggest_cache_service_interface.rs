// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/zero_suggest_cache_service_interface.h`
//! and `.cc`: the minimal interface of `ZeroSuggestCacheService`, so that
//! users need not depend on `components/omnibox/browser`.
//!
//! The C++ `std::u16string` of the suggestion is a `Vec<u16>` here, since
//! the text is UTF-16 code units and may hold any of them.
//!
//! The C++ `EstimateMemoryUsage` of a string is counted as the memory
//! estimator counts a string that is not stored inline. Rust has no inline
//! storage for `String`, so it always counts the heap buffer.

use std::rc::Rc;

/// `ZeroSuggestCacheServiceInterface::CacheEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheEntry {
    /// JSON response received from the remote Suggest service.
    pub response_json: String,
}

impl CacheEntry {
    /// `CacheEntry(std::string response_json)`.
    pub fn new(response_json: String) -> Self {
        Self { response_json }
    }

    /// `CacheEntry::EstimateMemoryUsage`: the capacity of the JSON buffer plus
    /// its terminating byte, as `base::trace_event::EstimateMemoryUsage` counts
    /// a string.
    pub fn estimate_memory_usage(&self) -> usize {
        self.response_json.capacity() + 1
    }
}

/// `ZeroSuggestCacheServiceInterface::CacheEntrySuggestResult`: a partial view
/// of `SearchSuggestionParser::Result`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheEntrySuggestResult {
    /// The subtypes of the suggestion.
    pub subtypes: Vec<i32>,
    /// The suggestion, as UTF-16 code units.
    pub suggestion: Vec<u16>,
}

impl CacheEntrySuggestResult {
    /// `CacheEntrySuggestResult(std::vector<int> subtypes, std::u16string
    /// suggestion)`.
    pub fn new(subtypes: Vec<i32>, suggestion: Vec<u16>) -> Self {
        Self {
            subtypes,
            suggestion,
        }
    }
}

/// `ZeroSuggestCacheServiceInterface::Observer`.
pub trait Observer {
    /// `OnZeroSuggestResponseUpdated`: notifies listeners when a particular
    /// cache entry has been updated. The default does nothing, as in C++.
    fn on_zero_suggest_response_updated(&self, _page_url: &str, _response: &CacheEntry) {}
}

/// `ZeroSuggestCacheServiceInterface`.
pub trait ZeroSuggestCacheServiceInterface {
    /// `GetSuggestResults`. Parses the stored JSON response in order to extract
    /// the list of suggestions received from the remote Suggest service.
    fn get_suggest_results(&self, cache_entry: &CacheEntry) -> Vec<CacheEntrySuggestResult>;

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer>);

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_memory_usage_counts_the_buffer() {
        let entry = CacheEntry::new("[\"query\",[]]".to_string());
        assert_eq!(
            entry.response_json.capacity() + 1,
            entry.estimate_memory_usage()
        );
        assert!(entry.estimate_memory_usage() > entry.response_json.len());
    }

    #[test]
    fn default_entry_is_empty() {
        let entry = CacheEntry::default();
        assert!(entry.response_json.is_empty());
        assert_eq!(CacheEntry::new(String::new()), entry);
    }

    #[test]
    fn copy_keeps_the_json() {
        let entry = CacheEntry::new("{}".to_string());
        assert_eq!(entry.clone(), entry);
    }

    #[test]
    fn suggest_result_keeps_subtypes_and_text() {
        let result = CacheEntrySuggestResult::new(vec![1, 2], vec![0x61, 0xD83D]);
        assert_eq!(vec![1, 2], result.subtypes);
        assert_eq!(vec![0x61, 0xD83D], result.suggestion);
        assert_eq!(result.clone(), result);
    }
}
