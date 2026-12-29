// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manager_metrics_recorder.h`
//! and `.cc`.
//!
//! The C++ `PasswordManagerMetricsRecorder` flushes its UKM entry in the
//! destructor, to `ukm::UkmRecorder::Get()`. Here the destructor (`Drop`)
//! flushes to [`services_network_s8::metrics::public::cpp::ukm_recorder::get`],
//! which is the recorder of this thread.
//!
//! The C++ move operations are defaulted. A Rust move leaves nothing behind, so
//! a moved-from recorder is never dropped twice. In C++ a moved-from recorder
//! has a null builder, and its destructor would dereference it.
//!
//! The UKM setters of the generated `ukm::builders::PageWithPassword` class
//! are the metrics of this port: `UserModifiedPasswordField`,
//! `FormManagerAvailable`, `ProvisionalSaveFailure` and `PageLevelUserAction`.
//! The `ukm.xml` file is not in the source tree, so these names come from the
//! setter names, and they are not compared with the XML.

use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder;

use crate::uma::histograms;

/// The UKM event of `ukm::builders::PageWithPassword::kEntryName`.
const PAGE_WITH_PASSWORD_ENTRY_NAME: &str = "PageWithPassword";
/// `PageWithPassword::kUserModifiedPasswordFieldName`.
const USER_MODIFIED_PASSWORD_FIELD_NAME: &str = "UserModifiedPasswordField";
/// `PageWithPassword::kFormManagerAvailableName`.
const FORM_MANAGER_AVAILABLE_NAME: &str = "FormManagerAvailable";
/// `PageWithPassword::kProvisionalSaveFailureName`.
const PROVISIONAL_SAVE_FAILURE_NAME: &str = "ProvisionalSaveFailure";
/// `PageWithPassword::kPageLevelUserActionName`.
const PAGE_LEVEL_USER_ACTION_NAME: &str = "PageLevelUserAction";

/// The histogram of `UMA_HISTOGRAM_ENUMERATION` in
/// `RecordProvisionalSaveFailure`.
const PROVISIONAL_SAVE_FAILURE_HISTOGRAM: &str = "PasswordManager.ProvisionalSaveFailure2";

/// `PasswordManagerMetricsRecorder::ProvisionalSaveFailure`. These values are
/// persisted to logs. Entries should not be renumbered and numeric values
/// should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProvisionalSaveFailure {
    /// Password manager is disabled or user is in incognito mode.
    SavingDisabled = 0,
    /// Submitted form contains an empty password.
    EmptyPassword = 1,
    /// No PasswordFormManager exists for this form.
    NoMatchingForm = 2,
    /// FormFetcher of PasswordFormManager is still loading.
    MatchingNotComplete = 3,
    /// <unknown purpose>. Obsolete since M48.
    InvalidForm = 4,
    /// A Google credential cannot be saved by policy because it is the Chrome
    /// Sync credential and therefore acts as a master password that gives
    /// access to all other credentials on https://passwords.google.com.
    SyncCredential = 5,
    /// Credentials are not offered to be saved on HTTP pages if a credential
    /// is stored for the corresponding HTTPS page.
    SavingOnHttpAfterHttps = 6,
}

/// `PasswordManagerMetricsRecorder::MAX_FAILURE_VALUE`: the boundary of the
/// histogram of [`ProvisionalSaveFailure`].
pub const MAX_FAILURE_VALUE: i32 = 7;

/// `PasswordManagerMetricsRecorder::FormManagerAvailable`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum FormManagerAvailable {
    /// This value is never reported but reserved to mean "not set".
    NotSet = -1,
    /// The corresponding form manager was always available.
    Success = 0,
    /// There was no corresponding form manager when Chrome attempted to
    /// provisionally save the form.
    MissingProvisionallySave = 1,
    /// There was no corresponding form manager when Chrome attempted to show a
    /// saving fallback UI for the form.
    MissingManual = 2,
}

/// `PasswordManagerMetricsRecorder::PageLevelUserAction`. This enum represents
/// user actions on a page with a password form that cannot (reliably) be
/// attributed to a specific form manager. It is recorded in UKM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum PageLevelUserAction {
    /// `kUnknown`.
    Unknown = 0,
    /// User chose to open the password viewer as part of a manual fallback.
    ShowAllPasswordsWhileSomeAreSuggested = 1,
    // Deprecated: kShowAllPasswordsWhileNoneAreSuggested = 2.
}

/// `PasswordManagerMetricsRecorder`. It records UKM metrics and reports them
/// on destruction.
pub struct PasswordManagerMetricsRecorder {
    /// `ukm_entry_builder_`: records URL keyed metrics (UKMs) and submits them
    /// on its destruction.
    ukm_entry_builder: UkmEntryBuilder,
    user_modified_password_field: bool,
    /// Stores the value most recently reported via
    /// [`Self::record_form_manager_available`].
    form_manager_availability: FormManagerAvailable,
}

impl PasswordManagerMetricsRecorder {
    /// `PasswordManagerMetricsRecorder(ukm::SourceId)`.
    pub fn new(source_id: SourceId) -> Self {
        Self {
            ukm_entry_builder: UkmEntryBuilder::new(source_id, PAGE_WITH_PASSWORD_ENTRY_NAME),
            user_modified_password_field: false,
            form_manager_availability: FormManagerAvailable::NotSet,
        }
    }

    /// `RecordUserModifiedPasswordField`. This may be called many times, but a
    /// single metric is reported.
    pub fn record_user_modified_password_field(&mut self) {
        self.user_modified_password_field = true;
    }

    /// `RecordProvisionalSaveFailure`. Logs the failure to provisionally save
    /// a password to UMA and UKM.
    pub fn record_provisional_save_failure(&mut self, failure: ProvisionalSaveFailure) {
        histograms().record(
            PROVISIONAL_SAVE_FAILURE_HISTOGRAM,
            i64::from(failure as i32),
        );
        self.ukm_entry_builder
            .set_metric(PROVISIONAL_SAVE_FAILURE_NAME, failure as i64);
    }

    /// `RecordFormManagerAvailable`. Only the last value is reported.
    pub fn record_form_manager_available(&mut self, availability: FormManagerAvailable) {
        self.form_manager_availability = availability;
    }

    /// `RecordPageLevelUserAction`.
    pub fn record_page_level_user_action(&mut self, action: PageLevelUserAction) {
        self.ukm_entry_builder
            .set_metric(PAGE_LEVEL_USER_ACTION_NAME, action as i64);
    }
}

impl Drop for PasswordManagerMetricsRecorder {
    /// `~PasswordManagerMetricsRecorder`.
    fn drop(&mut self) {
        if self.user_modified_password_field {
            self.ukm_entry_builder
                .set_metric(USER_MODIFIED_PASSWORD_FIELD_NAME, 1);
        }
        if self.form_manager_availability != FormManagerAvailable::NotSet {
            self.ukm_entry_builder.set_metric(
                FORM_MANAGER_AVAILABLE_NAME,
                self.form_manager_availability as i64,
            );
        }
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
    use services_metrics_s1::ukm_source_id::INVALID_SOURCE_ID;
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

    const TEST_SOURCE_ID: SourceId = 0x1234;

    /// Installs a recorder for this thread and returns it.
    fn install_recorder() -> Rc<TestUkmRecorder> {
        let recorder = Rc::new(TestUkmRecorder::default());
        set_delegating_recorder(Some(recorder.clone()));
        recorder
    }

    #[test]
    fn user_modified_password_field() {
        let recorder = install_recorder();
        {
            let mut metrics = PasswordManagerMetricsRecorder::new(TEST_SOURCE_ID);
            metrics.record_user_modified_password_field();
        }
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        assert_eq!(TEST_SOURCE_ID, entries[0].source_id);
        assert_eq!(
            hash_metric_name(PAGE_WITH_PASSWORD_ENTRY_NAME),
            entries[0].event_hash
        );
        assert_eq!(
            Some(&1),
            entries[0]
                .metrics
                .get(&hash_metric_name(USER_MODIFIED_PASSWORD_FIELD_NAME))
        );
    }

    #[test]
    fn user_modified_password_field_multiple_times() {
        let recorder = install_recorder();
        {
            let mut metrics = PasswordManagerMetricsRecorder::new(TEST_SOURCE_ID);
            // Multiple calls should not create more than one entry.
            metrics.record_user_modified_password_field();
            metrics.record_user_modified_password_field();
        }
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        assert_eq!(TEST_SOURCE_ID, entries[0].source_id);
        assert_eq!(
            Some(&1),
            entries[0]
                .metrics
                .get(&hash_metric_name(USER_MODIFIED_PASSWORD_FIELD_NAME))
        );
    }

    #[test]
    fn user_modified_password_field_not_called() {
        let recorder = install_recorder();
        {
            let _metrics = PasswordManagerMetricsRecorder::new(TEST_SOURCE_ID);
        }
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        assert_eq!(TEST_SOURCE_ID, entries[0].source_id);
        assert!(!entries[0]
            .metrics
            .contains_key(&hash_metric_name(USER_MODIFIED_PASSWORD_FIELD_NAME)));
    }

    #[test]
    fn provisional_save_failure_is_recorded_in_uma_and_ukm() {
        crate::uma::reset_histograms_for_testing();
        let recorder = install_recorder();
        {
            let mut metrics = PasswordManagerMetricsRecorder::new(TEST_SOURCE_ID);
            metrics.record_provisional_save_failure(ProvisionalSaveFailure::EmptyPassword);
        }
        assert_eq!(
            1,
            crate::uma::histograms().count("PasswordManager.ProvisionalSaveFailure2", 1)
        );
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        assert_eq!(
            Some(&1),
            entries[0]
                .metrics
                .get(&hash_metric_name(PROVISIONAL_SAVE_FAILURE_NAME))
        );
    }

    #[test]
    fn form_manager_availability_keeps_the_last_value() {
        let recorder = install_recorder();
        {
            let mut metrics = PasswordManagerMetricsRecorder::new(TEST_SOURCE_ID);
            metrics.record_form_manager_available(FormManagerAvailable::Success);
            metrics.record_form_manager_available(FormManagerAvailable::MissingManual);
            metrics.record_page_level_user_action(
                PageLevelUserAction::ShowAllPasswordsWhileSomeAreSuggested,
            );
        }
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        assert_eq!(
            Some(&2),
            entries[0]
                .metrics
                .get(&hash_metric_name(FORM_MANAGER_AVAILABLE_NAME))
        );
        assert_eq!(
            Some(&1),
            entries[0]
                .metrics
                .get(&hash_metric_name(PAGE_LEVEL_USER_ACTION_NAME))
        );
    }

    #[test]
    fn invalid_source_id_is_still_recorded() {
        let recorder = install_recorder();
        {
            let _metrics = PasswordManagerMetricsRecorder::new(INVALID_SOURCE_ID);
        }
        assert_eq!(1, recorder.entries.borrow().len());
    }
}
