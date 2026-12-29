// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/first_cct_page_load_passwords_ukm_recorder.h`
//! and `.cc`.

use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder;

/// The event name of `ukm::builders::PasswordManager_FirstCCTPageLoad`. The
/// generated header is not in the source tree, so the name follows the naming
/// rule of the generator and was not compared with `ukm.xml`.
pub const FIRST_CCT_PAGE_LOAD_ENTRY_NAME: &str = "PasswordManager.FirstCCTPageLoad";

/// The metric name of `kHasPasswordFormName`, see
/// [`FIRST_CCT_PAGE_LOAD_ENTRY_NAME`] for its origin.
pub const HAS_PASSWORD_FORM_NAME: &str = "HasPasswordForm";

/// Records UKM metrics and reports them on destruction.
pub struct FirstCctPageLoadPasswordsUkmRecorder {
    /// Records URL keyed metrics (UKMs) for the first CCT page load upon its
    /// destruction.
    ukm_entry_builder: UkmEntryBuilder,
}

impl FirstCctPageLoadPasswordsUkmRecorder {
    /// Creates the recorder for `source_id` and sets `HasPasswordForm` to 0.
    pub fn new(source_id: SourceId) -> Self {
        let mut ukm_entry_builder = UkmEntryBuilder::new(source_id, FIRST_CCT_PAGE_LOAD_ENTRY_NAME);
        ukm_entry_builder.set_metric(HAS_PASSWORD_FORM_NAME, 0);
        Self { ukm_entry_builder }
    }

    /// Records that the page has a password form. Only used for the first page
    /// load of a CCT on Android.
    pub fn record_has_password_form(&mut self) {
        self.ukm_entry_builder.set_metric(HAS_PASSWORD_FORM_NAME, 1);
    }
}

impl Drop for FirstCctPageLoadPasswordsUkmRecorder {
    fn drop(&mut self) {
        let recorder = ukm_recorder::get();
        self.ukm_entry_builder.record(recorder.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::observers::ObserverList;
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use services_network_s8::metrics::public::cpp::ukm_recorder::{
        set_delegating_recorder, AppType, Observer, UkmRecorder,
    };
    use services_tracing_s4::ukm_source::NavigationData;
    use url_s2::gurl::GURL;

    use super::*;

    /// The `ukm::TestAutoSetUkmRecorder` of these tests: it keeps the entries
    /// that are recorded.
    #[derive(Default)]
    struct TestUkmRecorder {
        observers: ObserverList<dyn Observer>,
        entries: RefCell<Vec<UkmEntry>>,
    }

    impl UkmRecorder for TestUkmRecorder {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }
        fn add_entry(&self, entry: Box<UkmEntry>) {
            self.entries.borrow_mut().push(*entry);
        }
        fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {}
        fn update_source_url(&self, _: SourceId, _: &GURL) {}
        fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {}
        fn record_navigation(&self, _: SourceId, _: &NavigationData) {}
        fn mark_source_for_deletion(&self, _: SourceId) {}
    }

    /// Installs a recorder for this thread and returns it.
    fn install_recorder() -> Rc<TestUkmRecorder> {
        let recorder = Rc::new(TestUkmRecorder::default());
        set_delegating_recorder(Some(recorder.clone()));
        recorder
    }

    /// `GetMetricEntry`: the only entry with the name `entry_name`.
    fn get_metric_entry(recorder: &TestUkmRecorder, entry_name: &str) -> UkmEntry {
        let entries = recorder.entries.borrow();
        let matching: Vec<&UkmEntry> = entries
            .iter()
            .filter(|e| e.event_hash == hash_metric_name(entry_name))
            .collect();
        assert_eq!(1, matching.len());
        matching[0].clone()
    }

    /// `ExpectEntryMetric`: the metric exists and has `value`.
    fn expect_entry_metric(entry: &UkmEntry, metric_name: &str, value: i64) {
        assert_eq!(
            Some(&value),
            entry.metrics.get(&hash_metric_name(metric_name))
        );
    }

    #[test]
    fn records_has_no_pwd_form_if_not_set() {
        let recorder = install_recorder();
        let first_cct_page_recorder = Box::new(FirstCctPageLoadPasswordsUkmRecorder::new(1));
        drop(first_cct_page_recorder);
        set_delegating_recorder(None);

        let entry = get_metric_entry(&recorder, FIRST_CCT_PAGE_LOAD_ENTRY_NAME);
        expect_entry_metric(&entry, HAS_PASSWORD_FORM_NAME, 0);
    }

    #[test]
    fn records_has_pwd_form_if_set() {
        let recorder = install_recorder();
        let mut first_cct_page_recorder = Box::new(FirstCctPageLoadPasswordsUkmRecorder::new(1));
        first_cct_page_recorder.record_has_password_form();
        drop(first_cct_page_recorder);
        set_delegating_recorder(None);

        let entry = get_metric_entry(&recorder, FIRST_CCT_PAGE_LOAD_ENTRY_NAME);
        expect_entry_metric(&entry, HAS_PASSWORD_FORM_NAME, 1);
    }
}
