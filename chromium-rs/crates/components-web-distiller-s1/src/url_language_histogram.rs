// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/language/core/browser/url_language_histogram.h` and `.cc`: the
//! histogram of the languages of the pages that the user visits, kept as
//! counters in a profile preference.
//!
//! Differences from the C++:
//!
//! - The preference service is borrowed, as the C++ raw pointer is.
//! - `std::sort` is not stable, so the order of two languages with the same
//!   frequency is the order of their codes here. The C++ order for ties is not
//!   specified.
//! - The sum of the counters saturates at `i32::MAX`. The C++ sums in an `int`.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s1::writeable_pref_store::LOSSY_PREF_WRITE_FLAG;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;

/// `kUrlLanguageHistogramCounters`.
const URL_LANGUAGE_HISTOGRAM_COUNTERS: &str = "language_model_counters";
/// `kMaxCountersSum`.
const MAX_COUNTERS_SUM: i32 = 1000;
/// `kMinCountersSum`.
const MIN_COUNTERS_SUM: i32 = 10;
/// `kCutoffRatio`.
const CUTOFF_RATIO: f32 = 0.005;
/// `kDiscountFactor`.
const DISCOUNT_FACTOR: f32 = 0.75;

/// `UrlLanguageHistogram::LanguageInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LanguageInfo {
    /// The ISO 639 language code.
    pub language_code: String,
    /// The estimated frequency of the language, between 0 and 1. The
    /// frequencies of the top languages sum to 1, unless there are none yet.
    pub frequency: f32,
}

impl LanguageInfo {
    /// `LanguageInfo(language_code, frequency)`.
    pub fn new(language_code: &str, frequency: f32) -> Self {
        Self {
            language_code: language_code.to_string(),
            frequency,
        }
    }
}

/// `GetCountersSum`: the sum of the integer counters.
fn get_counters_sum(dict: &Dict) -> i32 {
    dict.values()
        .filter_map(Value::as_int)
        .fold(0, i32::saturating_add)
}

/// `DiscountAndCleanCounters`: removes the languages with an invalid or small
/// counter, and discounts the others.
fn discount_and_clean_counters(dict: &mut Dict) {
    let mut remove_keys = Vec::new();
    for (key, value) in dict.iter_mut() {
        // Remove the languages with invalid or small values.
        match value.as_int() {
            Some(count) if (count as f32) >= CUTOFF_RATIO * MAX_COUNTERS_SUM as f32 => {
                // Discount the value.
                *value = Value::Int(((count as f32) * DISCOUNT_FACTOR) as i32);
            }
            _ => remove_keys.push(key.clone()),
        }
    }
    for key in remove_keys {
        dict.remove(&key);
    }
}

/// `GetAllLanguages`: the languages with their frequencies, in the key order of
/// the dictionary. Empty while the sample is too small.
fn get_all_languages(dict: &Dict) -> Vec<LanguageInfo> {
    let counters_sum = get_counters_sum(dict);
    // If the sample is not large enough yet, pretend there are no top languages.
    if counters_sum < MIN_COUNTERS_SUM {
        return Vec::new();
    }
    dict.iter()
        .filter_map(|(key, value)| {
            value
                .as_int()
                .map(|count| LanguageInfo::new(key, count as f32 / counters_sum as f32))
        })
        .collect()
}

/// `UrlLanguageHistogram`.
pub struct UrlLanguageHistogram<'a> {
    pref_service: &'a PrefService,
}

impl<'a> UrlLanguageHistogram<'a> {
    /// `UrlLanguageHistogram(pref_service)`.
    pub fn new(pref_service: &'a PrefService) -> Self {
        Self { pref_service }
    }

    /// `RegisterProfilePrefs`.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
        registry.register_dictionary_pref(URL_LANGUAGE_HISTOGRAM_COUNTERS, LOSSY_PREF_WRITE_FLAG);
    }

    /// `GetTopLanguages`: the languages by frequency, highest first. The list
    /// is empty while the histogram has too few data points.
    pub fn get_top_languages(&self) -> Vec<LanguageInfo> {
        let dict = self.pref_service.get_dict(URL_LANGUAGE_HISTOGRAM_COUNTERS);
        let mut top_languages = get_all_languages(&dict);
        top_languages.sort_by(|a, b| b.frequency.total_cmp(&a.frequency));
        top_languages
    }

    /// `GetLanguageFrequency`: the estimated frequency of a language, or 0 if
    /// it is not among the languages of the histogram.
    pub fn get_language_frequency(&self, language_code: &str) -> f32 {
        let dict = self.pref_service.get_dict(URL_LANGUAGE_HISTOGRAM_COUNTERS);
        let counters_sum = get_counters_sum(&dict);
        // If the sample is not large enough yet, pretend there are no top languages.
        if counters_sum < MIN_COUNTERS_SUM {
            return 0.0;
        }
        // If the key does not exist, the counter stays 0.
        let counter_value = dict.get(language_code).and_then(Value::as_int).unwrap_or(0);
        counter_value as f32 / counters_sum as f32
    }

    /// `OnPageVisited`: counts a page of the language.
    pub fn on_page_visited(&self, language_code: &str) {
        let mut update =
            ScopedDictPrefUpdate::new(self.pref_service, URL_LANGUAGE_HISTOGRAM_COUNTERS);
        update.get(|dict| {
            // If the key does not exist, the counter stays 0.
            let counter_value = dict.get(language_code).and_then(Value::as_int).unwrap_or(0);
            dict.insert(
                language_code.to_string(),
                Value::Int(counter_value.saturating_add(1)),
            );
            if get_counters_sum(dict) > MAX_COUNTERS_SUM {
                discount_and_clean_counters(dict);
            }
        });
    }

    /// `ClearHistory`: only the removal of the entire history clears the
    /// histogram.
    pub fn clear_history(&self, begin: Time, end: Time) {
        // Ignore all partial removals and react only to "entire" history removal.
        let is_entire_history = begin.is_null() && end == Time::MAX;
        if !is_entire_history {
            return;
        }
        self.pref_service
            .clear_pref(URL_LANGUAGE_HISTOGRAM_COUNTERS);
    }
}

impl KeyedService for UrlLanguageHistogram<'_> {}

#[cfg(test)]
mod tests;
