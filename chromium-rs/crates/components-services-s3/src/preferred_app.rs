// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/preferred_app.h` and
//! `preferred_app.cc`.

use std::collections::BTreeMap;

use components_services_s2::intent_filter::{IntentFilterPtr, IntentFilters};

/// An app that is preferred for `intent_filter`.
#[derive(Debug)]
pub struct PreferredApp {
    pub intent_filter: IntentFilterPtr,
    pub app_id: String,
}

/// `PreferredAppPtr`.
pub type PreferredAppPtr = Box<PreferredApp>;

/// `PreferredApps`.
pub type PreferredApps = Vec<PreferredAppPtr>;

/// `ReplacedAppPreferences`: for each app id, the intent filters that it is
/// no longer preferred for. Sorted by app id, as the C++ `flat_map` is.
pub type ReplacedAppPreferences = BTreeMap<String, IntentFilters>;

impl PreferredApp {
    /// `PreferredApp(IntentFilterPtr intent_filter, const std::string& app_id)`.
    pub fn new(intent_filter: IntentFilterPtr, app_id: &str) -> Self {
        Self {
            intent_filter,
            app_id: app_id.to_owned(),
        }
    }

    /// `PreferredApp::Clone()`: a deep copy.
    pub fn clone_preferred_app(&self) -> PreferredAppPtr {
        Box::new(Self::new(
            self.intent_filter.clone_intent_filter(),
            &self.app_id,
        ))
    }
}

/// Compares the content of the intent filters, not their addresses.
impl PartialEq for PreferredApp {
    fn eq(&self, other: &Self) -> bool {
        *self.intent_filter == *other.intent_filter && self.app_id == other.app_id
    }
}

/// `ClonePreferredApps`: a deep copy.
pub fn clone_preferred_apps(preferred_apps: &PreferredApps) -> PreferredApps {
    preferred_apps
        .iter()
        .map(|preferred_app| preferred_app.clone_preferred_app())
        .collect()
}

/// `IsEqual(const PreferredApps&, const PreferredApps&)`.
pub fn is_equal(source: &PreferredApps, target: &PreferredApps) -> bool {
    source.len() == target.len()
        && source
            .iter()
            .zip(target.iter())
            .all(|(source, target)| source == target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_services_s2::intent_filter::IntentFilter;

    fn filter() -> IntentFilterPtr {
        Box::new(IntentFilter::default())
    }

    #[test]
    fn clone_and_compare() {
        let apps = vec![Box::new(PreferredApp::new(filter(), "app"))];
        let copy = clone_preferred_apps(&apps);
        assert!(is_equal(&apps, &copy));
        assert!(*apps[0] == *copy[0]);
        let other = vec![Box::new(PreferredApp::new(filter(), "other"))];
        assert!(!is_equal(&apps, &other));
        assert!(!is_equal(&apps, &PreferredApps::new()));
    }
}
