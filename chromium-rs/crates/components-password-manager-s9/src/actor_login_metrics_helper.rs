// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_metrics_helper.{h,cc}`.
//!
//! The helper records the metrics of an actor login request. Each
//! `Record...` call writes a histogram, and the values of the request are
//! collected in one UKM entry, which is recorded when the helper is dropped.
//!
//! The histograms go to a [`Histograms`] sink and the times come from a
//! [`Clock`], which stand in for the global `UmaHistogram*` functions and for
//! `base::TimeTicks::Now()`. The UKM entry is built with
//! [`UkmEntryBuilder`] with the event name `Actor.Login`.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use components_optimization_guide_s11::actor_login_metrics::{
    ActorLoginAccountTypes, ActorLoginFederatedLoginResult, ActorLoginSelectedAccountType,
};
use components_password_manager_s4::browser::actor_login::internal::actor_login_metrics_helper_interface::ActorLoginMetricsHelperInterface;
use services_metrics_s1::ukm_source_id::{SourceId, INVALID_SOURCE_ID};
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder;

/// The event name of the entry, which is `ukm::builders::Actor_Login`.
const EVENT_NAME: &str = "Actor.Login";

/// `ActorLoginMetricsHelper`. Recording happens on the thread of the caller.
pub struct ActorLoginMetricsHelper {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// `get_credentials_start_time_`: `None` is the null time.
    get_credentials_start_time: Option<TimeTicks>,
    /// `get_credentials_completed_time_`: `None` is the null time.
    get_credentials_completed_time: Option<TimeTicks>,
    source_id: SourceId,
    /// `builder_`: the values of the UKM entry.
    builder: UkmEntryBuilder,
    /// `ukm_recorded_`: the entry is recorded once.
    ukm_recorded: bool,
}

impl ActorLoginMetricsHelper {
    /// The constructor. The clock gives the times of the requests, and the
    /// histograms receive the samples.
    pub fn new(source_id: SourceId, clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            clock,
            histograms,
            get_credentials_start_time: None,
            get_credentials_completed_time: None,
            source_id,
            builder: UkmEntryBuilder::new(source_id, EVENT_NAME),
            ukm_recorded: false,
        }
    }

    /// `RecordDeduplicationOccurred`. Only `true` is recorded.
    pub fn record_deduplication_occurred(&mut self, deduplication_occurred: bool) {
        if deduplication_occurred {
            self.builder.set_metric("DeduplicationOccurred", 1);
            self.histograms
                .record("Actor.Login.DeduplicationOccurred", 1);
        }
    }

    /// `RecordAccountTypesShown`: the types of accounts (password, federated,
    /// both) shown to the user.
    pub fn record_account_types_shown(&mut self, types: ActorLoginAccountTypes) {
        self.builder.set_metric("AccountTypesShown", types as i64);
        self.histograms
            .record("Actor.Login.AccountTypesShown", types as i64);
    }

    /// `RecordNumAccountsShown`: the number of accounts shown to the user. The
    /// histogram is exact and linear up to 4, exclusive.
    pub fn record_num_accounts_shown(&mut self, count: i32) {
        self.builder
            .set_metric("NumAccountsShown", i64::from(count));
        self.histograms
            .record("Actor.Login.NumAccountsShown", i64::from(count));
    }

    /// `RecordAccountAutoSelected`: whether an account was selected because it
    /// was chosen as 'always allow' before. Only `true` is recorded.
    pub fn record_account_auto_selected(&mut self, auto_selected: bool) {
        if auto_selected {
            self.builder.set_metric("AccountAutoSelected", 1);
            self.histograms.record("Actor.Login.AccountAutoSelected", 1);
        }
    }

    /// `RecordSelectedAccountType`: the type of account the user selected.
    pub fn record_selected_account_type(&mut self, account_type: ActorLoginSelectedAccountType) {
        self.builder
            .set_metric("SelectedAccountType", account_type as i64);
        self.histograms
            .record("Actor.Login.SelectedAccountType", account_type as i64);
    }

    /// `OnGetCredentialsStarted`: the start time of a get-credentials request.
    pub fn on_get_credentials_started(&mut self) {
        self.get_credentials_start_time = Some(self.clock.now_ticks());
    }

    /// `OnGetCredentialsCompleted`: records the duration of the request.
    ///
    /// # Panics
    ///
    /// Panics if `on_get_credentials_started` was not called first, as the
    /// C++ `CHECK` does.
    pub fn on_get_credentials_completed(&mut self) {
        let completed = self.clock.now_ticks();
        self.get_credentials_completed_time = Some(completed);
        let Some(started) = self.get_credentials_start_time else {
            panic!("OnGetCredentialsCompleted() called before OnGetCredentialsStarted()");
        };
        let duration = completed - started;
        self.histograms
            .record("Actor.Login.GetCredentialsLatency", duration.in_millis());
        self.builder
            .set_metric("GetCredentialsLatency", duration.in_millis());
    }

    /// `OnAccountChosen`: records the time from the end of the request to the
    /// choice of the account. Nothing is recorded if the request did not end.
    pub fn on_account_chosen(&mut self) {
        let chosen = self.clock.now_ticks();
        // The completed time is null if `on_get_credentials_completed` was
        // never called, for example when the helper was created late in the
        // flow, or when no credentials were fetched.
        if let Some(completed) = self.get_credentials_completed_time {
            let duration = chosen - completed;
            self.histograms.record(
                "Actor.Login.GetCredentialsCompletedToAccountChosen",
                duration.in_millis(),
            );
            self.builder.set_metric(
                "GetCredentialsCompletedToAccountChosen",
                duration.in_millis(),
            );
        }
    }

    /// `RecordFederatedContinuationShown`: a FedCM continuation dialog was
    /// shown.
    pub fn record_federated_continuation_shown(&mut self) {
        self.builder.set_metric("FederatedContinuationShown", 1);
        self.histograms
            .record("Actor.Login.Federated.ContinuationShown", 1);
    }

    /// `RecordFederatedLoginResult`: the result of a federated actor login.
    pub fn record_federated_login_result(&mut self, result: ActorLoginFederatedLoginResult) {
        self.builder
            .set_metric("FederatedLoginResult", result as i64);
        self.histograms
            .record("Actor.Login.Federated.LoginResult", result as i64);
    }

    /// `RecordFederatedHangingFedCmRequestExists`: whether a hanging FedCM
    /// request exists during an actor login. Only `true` is recorded.
    pub fn record_federated_hanging_fed_cm_request_exists(&mut self, exists: bool) {
        if exists {
            self.builder
                .set_metric("FederatedHangingFedCmRequestExists", 1);
            self.histograms
                .record("Actor.Login.Federated.HangingFedCmRequestExists", 1);
        }
    }

    /// `RecordUkm`: records the entry, once, if the source is valid. It is
    /// called only when the helper is dropped.
    fn record_ukm(&mut self) {
        if self.ukm_recorded || self.source_id == INVALID_SOURCE_ID {
            return;
        }
        self.ukm_recorded = true;
        let recorder = ukm_recorder::get();
        self.builder.record(recorder.as_deref());
    }
}

impl ActorLoginMetricsHelperInterface for ActorLoginMetricsHelper {
    fn record_deduplication_occurred(&mut self, deduplication_occurred: bool) {
        ActorLoginMetricsHelper::record_deduplication_occurred(self, deduplication_occurred);
    }
}

impl Drop for ActorLoginMetricsHelper {
    /// The C++ destructor records the UKM entry.
    fn drop(&mut self) {
        self.record_ukm();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};

    /// A helper on a clock that the test moves, with its histograms.
    fn helper() -> (ActorLoginMetricsHelper, TestClock, Histograms) {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let helper = ActorLoginMetricsHelper::new(
            INVALID_SOURCE_ID,
            Rc::new(clock.clone()),
            histograms.clone(),
        );
        (helper, clock, histograms)
    }

    #[test]
    fn deduplication_is_recorded_only_when_it_occurred() {
        let (mut helper, _clock, histograms) = helper();
        helper.record_deduplication_occurred(false);
        assert!(histograms
            .samples("Actor.Login.DeduplicationOccurred")
            .is_empty());
        helper.record_deduplication_occurred(true);
        assert_eq!(
            histograms.samples("Actor.Login.DeduplicationOccurred"),
            vec![1]
        );
    }

    #[test]
    fn get_credentials_latency_is_in_milliseconds() {
        let (mut helper, clock, histograms) = helper();
        helper.on_get_credentials_started();
        clock.advance(TimeDelta::from_millis(250));
        helper.on_get_credentials_completed();
        assert_eq!(
            histograms.samples("Actor.Login.GetCredentialsLatency"),
            vec![250]
        );

        clock.advance(TimeDelta::from_millis(40));
        helper.on_account_chosen();
        assert_eq!(
            histograms.samples("Actor.Login.GetCredentialsCompletedToAccountChosen"),
            vec![40]
        );
    }

    #[test]
    fn account_chosen_without_completed_request_records_nothing() {
        let (mut helper, clock, histograms) = helper();
        clock.advance(TimeDelta::from_millis(5));
        helper.on_account_chosen();
        assert!(histograms
            .samples("Actor.Login.GetCredentialsCompletedToAccountChosen")
            .is_empty());
    }

    #[test]
    #[should_panic(expected = "before OnGetCredentialsStarted")]
    fn completed_without_started_panics_like_the_check() {
        let (mut helper, _clock, _histograms) = helper();
        helper.on_get_credentials_completed();
    }
}
