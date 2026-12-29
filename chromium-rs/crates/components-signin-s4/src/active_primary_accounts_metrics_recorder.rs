// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/active_primary_accounts_metrics_recorder.h`
//! and `.cc`.
//!
//! The recorder keeps, in the local state, the accounts (by Gaia ID hash) that
//! were the primary account in any profile in the last 28 days, and emits the
//! counts to histograms once a day. The emission runs on a
//! [`PersistentRepeatingTimer`].
//!
//! The C++ constructor takes only the local state. The port also takes the
//! [`TaskQueue`] and [`Clock`] of the timer, the [`Primitives`] that hash a Gaia
//! ID (`GaiaIdHash` is a SHA-256 digest, and the SHA-256 is not in this crate),
//! and the [`Histograms`] that stand in for the UMA functions.
//!
//! The iOS-only parts are not ported: `AccountWasSwitched`, the switch
//! timestamps pref, and the switch histograms.

use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::Value;
use components_metrics_s2::persistent_repeating_timer::PersistentRepeatingTimer;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use components_signin_s1::tribool::{tribool_to_bool_or_die, Tribool};
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// A dictionary mapping base64-encoded Gaia ID hash to last-active timestamp.
const ACTIVE_ACCOUNTS_PREF_NAME: &str = "signin.active_accounts";

/// A dictionary mapping base64-encoded Gaia ID hash to "is managed account"
/// boolean.
const ACTIVE_ACCOUNTS_MANAGED_PREF_NAME: &str = "signin.active_accounts_managed";

const TIMER_PREF_NAME: &str = "signin.active_accounts_last_emitted";

/// How often the metrics get emitted.
const METRICS_EMISSION_INTERVAL: TimeDelta = TimeDelta::from_hours(24);

/// The minimum interval between successive updates to an account's
/// last-active-time, to prevent excessive pref writes.
const MIN_PREF_UPDATE_INTERVAL: TimeDelta = TimeDelta::from_hours(1);

/// `signin::ActivePrimaryAccountsMetricsRecorder`: tracks the set of accounts
/// that have been active in the last 7 and 28 days, and emits the counts to
/// histograms once per day.
pub struct ActivePrimaryAccountsMetricsRecorder {
    local_state: Rc<PrefService>,
    clock: Rc<dyn Clock>,
    primitives: Rc<dyn Primitives>,
    histograms: Histograms,
    timer: Rc<PersistentRepeatingTimer>,
}

impl ActivePrimaryAccountsMetricsRecorder {
    /// Creates the recorder and starts its timer. If the metrics were never
    /// emitted, or were last emitted more than a day ago, they are emitted when
    /// the timer runs, which can be during this call.
    pub fn new(
        local_state: Rc<PrefService>,
        queue: TaskQueue,
        clock: Rc<dyn Clock>,
        primitives: Rc<dyn Primitives>,
        histograms: Histograms,
    ) -> Rc<Self> {
        let recorder = Rc::new_cyclic(|weak: &Weak<Self>| {
            let weak = weak.clone();
            let task: Rc<dyn Fn()> = Rc::new(move || {
                if let Some(recorder) = weak.upgrade() {
                    recorder.on_timer_fired();
                }
            });
            let timer = PersistentRepeatingTimer::new(
                local_state.clone(),
                TIMER_PREF_NAME,
                METRICS_EMISSION_INTERVAL,
                task,
                queue,
                Some(clock.clone()),
            );
            ActivePrimaryAccountsMetricsRecorder {
                local_state,
                clock,
                primitives,
                histograms,
                timer,
            }
        });
        recorder.timer.start();
        recorder
    }

    /// `RegisterLocalStatePrefs`: registers the prefs of the recorder in the
    /// local state.
    pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
        registry.register_dictionary_pref(ACTIVE_ACCOUNTS_PREF_NAME, NO_REGISTRATION_FLAGS);
        registry.register_dictionary_pref(ACTIVE_ACCOUNTS_MANAGED_PREF_NAME, NO_REGISTRATION_FLAGS);
        registry.register_time_pref(TIMER_PREF_NAME, Time::default(), NO_REGISTRATION_FLAGS);
    }

    /// The key of `gaia_id` in the prefs: its hash, in base64.
    fn account_key(&self, gaia_id: &GaiaId) -> String {
        GaiaIdHash::from_gaia_id(self.primitives.as_ref(), gaia_id).to_base64()
    }

    /// `MarkAccountAsActiveNow`: called when an account becomes the primary
    /// account in a profile, and then with some frequency while it is used.
    /// `is_managed_account` is stored only if it is known.
    pub fn mark_account_as_active_now(&self, gaia_id: &GaiaId, is_managed_account: Tribool) {
        let now = self.clock.now();

        // The metrics about active accounts aren't that fine-grained; don't
        // bother updating the pref too often.
        let last_active = self
            .get_last_active_time_for_account(gaia_id)
            .unwrap_or_default();
        if now - last_active < MIN_PREF_UPDATE_INTERVAL {
            return;
        }

        let key = self.account_key(gaia_id);
        ScopedDictPrefUpdate::new(&self.local_state, ACTIVE_ACCOUNTS_PREF_NAME).get(|dict| {
            dict.insert(key.clone(), time_to_value(now));
        });
        if is_managed_account != Tribool::Unknown {
            let managed = tribool_to_bool_or_die(is_managed_account);
            ScopedDictPrefUpdate::new(&self.local_state, ACTIVE_ACCOUNTS_MANAGED_PREF_NAME).get(
                |dict| {
                    dict.insert(key, Value::Bool(managed));
                },
            );
        }
    }

    /// `MarkAccountAsManaged`: called when the managed-ness of an account is
    /// determined, if it was not known when it was marked active. Calls for an
    /// account that is not recently active do nothing.
    pub fn mark_account_as_managed(&self, gaia_id: &GaiaId, is_managed_account: bool) {
        let key = self.account_key(gaia_id);
        if !self
            .local_state
            .get_dict(ACTIVE_ACCOUNTS_PREF_NAME)
            .contains_key(&key)
        {
            return;
        }

        ScopedDictPrefUpdate::new(&self.local_state, ACTIVE_ACCOUNTS_MANAGED_PREF_NAME).get(
            |dict| {
                dict.insert(key, Value::Bool(is_managed_account));
            },
        );
    }

    /// `GetLastActiveTimeForAccount`: the last known active time of the account,
    /// or `None` if it was never marked active, or the entry has expired.
    pub fn get_last_active_time_for_account(&self, gaia_id: &GaiaId) -> Option<Time> {
        let dict = self.local_state.get_dict(ACTIVE_ACCOUNTS_PREF_NAME);
        dict.get(&self.account_key(gaia_id)).and_then(value_to_time)
    }

    /// `OnTimerFired`: cleans up the old entries, then emits the metrics.
    fn on_timer_fired(&self) {
        self.clean_up_expired_entries();
        self.emit_metrics();
    }

    /// `EmitMetrics`: records the number of active accounts, and of managed
    /// accounts, in the last 7 and 28 days.
    fn emit_metrics(&self) {
        let now = self.clock.now();

        let mut accounts_in_7_days: i64 = 0;
        let mut accounts_in_28_days: i64 = 0;
        let mut managed_accounts_in_7_days: i64 = 0;
        let mut managed_accounts_in_28_days: i64 = 0;
        let accounts_timestamps = self.local_state.get_dict(ACTIVE_ACCOUNTS_PREF_NAME);
        let accounts_managed = self.local_state.get_dict(ACTIVE_ACCOUNTS_MANAGED_PREF_NAME);
        for (gaia_id_hash, last_active) in &accounts_timestamps {
            let last_active_time = value_to_time(last_active).unwrap_or_default();
            let is_managed = matches!(accounts_managed.get(gaia_id_hash), Some(Value::Bool(true)));
            if now - last_active_time <= TimeDelta::from_days(7) {
                accounts_in_7_days += 1;
                if is_managed {
                    managed_accounts_in_7_days += 1;
                }
            }
            if now - last_active_time <= TimeDelta::from_days(28) {
                accounts_in_28_days += 1;
                if is_managed {
                    managed_accounts_in_28_days += 1;
                }
            }
        }

        self.histograms.record(
            "Signin.NumberOfActiveAccounts.Last7Days",
            accounts_in_7_days,
        );
        self.histograms.record(
            "Signin.NumberOfActiveAccounts.Last28Days",
            accounts_in_28_days,
        );

        self.histograms.record(
            "Signin.NumberOfActiveManagedAccounts.Last7Days",
            managed_accounts_in_7_days,
        );
        self.histograms.record(
            "Signin.NumberOfActiveManagedAccounts.Last28Days",
            managed_accounts_in_28_days,
        );

        if managed_accounts_in_7_days > 0 {
            self.histograms.record(
                "Signin.NumberOfActiveAccounts.AnyManaged.Last7Days",
                accounts_in_7_days,
            );
        }
        if managed_accounts_in_28_days > 0 {
            self.histograms.record(
                "Signin.NumberOfActiveAccounts.AnyManaged.Last28Days",
                accounts_in_28_days,
            );
        }
    }

    /// `CleanUpExpiredEntries`: removes the accounts that were not active for 28
    /// days, and the managed-ness of accounts that have no active time.
    fn clean_up_expired_entries(&self) {
        let now = self.clock.now();

        // Clean up all entries older than 28 days.
        let active_accounts = self.local_state.get_dict(ACTIVE_ACCOUNTS_PREF_NAME);
        let mut gaia_id_hashes_to_remove: BTreeSet<String> = BTreeSet::new();
        for (gaia_id_hash, last_active) in &active_accounts {
            let last_active_time = value_to_time(last_active).unwrap_or_default();
            if now - last_active_time > TimeDelta::from_days(28) {
                gaia_id_hashes_to_remove.insert(gaia_id_hash.clone());
            }
        }

        // Also clean up any managed-account entries that don't have a
        // corresponding timestamp. That generally shouldn't happen; this is
        // just to ensure no data gets "leaked".
        let managed_accounts = self.local_state.get_dict(ACTIVE_ACCOUNTS_MANAGED_PREF_NAME);
        for gaia_id_hash in managed_accounts.keys() {
            if !active_accounts.contains_key(gaia_id_hash) {
                gaia_id_hashes_to_remove.insert(gaia_id_hash.clone());
            }
        }

        if gaia_id_hashes_to_remove.is_empty() {
            return;
        }
        ScopedDictPrefUpdate::new(&self.local_state, ACTIVE_ACCOUNTS_PREF_NAME).get(|dict| {
            for gaia_id_hash in &gaia_id_hashes_to_remove {
                dict.remove(gaia_id_hash);
            }
        });
        ScopedDictPrefUpdate::new(&self.local_state, ACTIVE_ACCOUNTS_MANAGED_PREF_NAME).get(
            |dict| {
                for gaia_id_hash in &gaia_id_hashes_to_remove {
                    dict.remove(gaia_id_hash);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::test_support::make_service;
    use components_prefs_s1::pref_registry::RegisteredPrefType;
    use crypto_s1::reference::ReferencePrimitives;

    use super::*;

    /// The histograms that the recorder emits at every emission or only with
    /// some accounts.
    const HISTOGRAMS: [&str; 6] = [
        "Signin.NumberOfActiveAccounts.Last7Days",
        "Signin.NumberOfActiveAccounts.Last28Days",
        "Signin.NumberOfActiveManagedAccounts.Last7Days",
        "Signin.NumberOfActiveManagedAccounts.Last28Days",
        "Signin.NumberOfActiveAccounts.AnyManaged.Last7Days",
        "Signin.NumberOfActiveAccounts.AnyManaged.Last28Days",
    ];

    /// The histograms that are emitted at every emission.
    const UNCONDITIONAL_HISTOGRAMS: [&str; 4] = [
        "Signin.NumberOfActiveAccounts.Last7Days",
        "Signin.NumberOfActiveAccounts.Last28Days",
        "Signin.NumberOfActiveManagedAccounts.Last7Days",
        "Signin.NumberOfActiveManagedAccounts.Last28Days",
    ];

    /// `base::HistogramTester`: looks only at the samples that were recorded
    /// after it was created.
    struct HistogramTester {
        histograms: Histograms,
        start: BTreeMap<&'static str, usize>,
    }

    impl HistogramTester {
        fn new(histograms: &Histograms) -> Self {
            let start = HISTOGRAMS
                .iter()
                .map(|name| (*name, histograms.total(name)))
                .collect();
            HistogramTester {
                histograms: histograms.clone(),
                start,
            }
        }

        fn samples(&self, name: &str) -> Vec<i64> {
            let start = self.start.get(name).copied().unwrap_or(0);
            self.histograms
                .samples(name)
                .into_iter()
                .skip(start)
                .collect()
        }

        fn expect_total_count(&self, name: &str, expected_count: usize) {
            assert_eq!(self.samples(name).len(), expected_count, "{name}");
        }

        fn expect_unique_sample(&self, name: &str, sample: i64, expected_bucket_count: usize) {
            assert_eq!(
                self.samples(name),
                vec![sample; expected_bucket_count],
                "{name}"
            );
        }

        fn expect_bucket_count(&self, name: &str, sample: i64, expected_count: usize) {
            let count = self.samples(name).iter().filter(|&&s| s == sample).count();
            assert_eq!(count, expected_count, "{name} sample {sample}");
        }
    }

    struct Fixture {
        queue: TaskQueue,
        local_state: Rc<PrefService>,
        histograms: Histograms,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            // The same prefs as `register_local_state_prefs`, on the registry of
            // a `PrefService`: `PrefRegistrySimple` cannot give the `Rc` that a
            // service needs.
            let (local_state, _store) = make_service(|registry| {
                for name in [ACTIVE_ACCOUNTS_PREF_NAME, ACTIVE_ACCOUNTS_MANAGED_PREF_NAME] {
                    registry.register_preference(
                        name,
                        Value::Dict(Default::default()),
                        NO_REGISTRATION_FLAGS,
                        RegisteredPrefType::Other,
                    );
                }
                registry.register_preference(
                    TIMER_PREF_NAME,
                    time_to_value(Time::default()),
                    NO_REGISTRATION_FLAGS,
                    RegisteredPrefType::Time,
                );
            });
            Fixture {
                queue,
                local_state,
                histograms: Histograms::default(),
            }
        }

        fn recorder(&self) -> Rc<ActivePrimaryAccountsMetricsRecorder> {
            ActivePrimaryAccountsMetricsRecorder::new(
                self.local_state.clone(),
                self.queue.clone(),
                Rc::new(self.queue.clone()),
                Rc::new(ReferencePrimitives),
                self.histograms.clone(),
            )
        }

        fn now(&self) -> Time {
            Clock::now(&self.queue)
        }

        /// `FastForwardBy`: moves the mock time, and runs the tasks that are due.
        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        fn active_count(&self) -> usize {
            self.local_state.get_dict(ACTIVE_ACCOUNTS_PREF_NAME).len()
        }

        fn managed_count(&self) -> usize {
            self.local_state
                .get_dict(ACTIVE_ACCOUNTS_MANAGED_PREF_NAME)
                .len()
        }
    }

    fn gaia(id: &str) -> GaiaId {
        GaiaId::new(id.to_owned())
    }

    #[test]
    fn records_on_first_startup() {
        let f = Fixture::new();
        let histograms = HistogramTester::new(&f.histograms);
        let _tracker = f.recorder();
        // Since the metrics have never been recorded before, they should
        // immediately get emitted. Let that run. `run_until_idle` does not move
        // the mock time.
        f.queue.run_until_idle();
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 1);
        }
    }

    #[test]
    fn doesnt_record_on_subsequent_startup_soon() {
        let f = Fixture::new();
        let histograms = HistogramTester::new(&f.histograms);
        // The metrics were previously recorded, not too long ago.
        f.local_state
            .set_time(TIMER_PREF_NAME, f.now() - TimeDelta::from_hours(1));
        let _tracker = f.recorder();
        f.queue.run_until_idle();
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 0);
        }
    }

    #[test]
    fn records_on_subsequent_startup_later() {
        let f = Fixture::new();
        let histograms = HistogramTester::new(&f.histograms);
        // The metrics were previously recorded, but more than a day ago.
        f.local_state.set_time(
            TIMER_PREF_NAME,
            f.now() - (TimeDelta::from_days(1) + TimeDelta::from_hours(1)),
        );
        let _tracker = f.recorder();
        f.queue.run_until_idle();
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 1);
        }
    }

    #[test]
    fn records_once_per_interval() {
        let f = Fixture::new();
        let histograms = HistogramTester::new(&f.histograms);
        // The metrics were previously recorded, not too long ago.
        f.local_state
            .set_time(TIMER_PREF_NAME, f.now() - TimeDelta::from_hours(1));
        let _tracker = f.recorder();
        f.queue.run_until_idle();
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 0);
        }

        // Let some time pass, but not enough to hit the emission time.
        f.fast_forward_by(TimeDelta::from_hours(22));
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 0);
        }

        // Now pass the emission time; the metrics should get recorded.
        f.fast_forward_by(TimeDelta::from_hours(2));
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 1);
        }

        // After another day, they should get recorded again.
        f.fast_forward_by(TimeDelta::from_hours(24));
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 2);
        }
    }

    #[test]
    fn records_number_of_distinct_accounts() {
        let f = Fixture::new();
        let histograms = HistogramTester::new(&f.histograms);
        // The metrics were previously recorded, not too long ago.
        f.local_state
            .set_time(TIMER_PREF_NAME, f.now() - TimeDelta::from_hours(1));
        let tracker = f.recorder();
        f.queue.run_until_idle();
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 0);
        }
        histograms.expect_total_count("Signin.NumberOfActiveAccounts.AnyManaged.Last7Days", 0);
        histograms.expect_total_count("Signin.NumberOfActiveAccounts.AnyManaged.Last28Days", 0);

        // After some time, the user signs in.
        f.fast_forward_by(TimeDelta::from_hours(1));
        tracker.mark_account_as_active_now(&gaia("first_gaia"), Tribool::False);
        // After some more time, the user switches accounts.
        f.fast_forward_by(TimeDelta::from_hours(1));
        tracker.mark_account_as_active_now(&gaia("second_gaia"), Tribool::False);
        // After some more time, the user switches back to the first account.
        f.fast_forward_by(TimeDelta::from_hours(1));
        tracker.mark_account_as_active_now(&gaia("first_gaia"), Tribool::False);

        // Finally, enough time passes to trigger a metrics emission. The two
        // distinct accounts should show up.
        f.fast_forward_by(TimeDelta::from_hours(24));
        histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last7Days", 2, 1);
        histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last28Days", 2, 1);

        // None of the accounts were managed.
        histograms.expect_total_count("Signin.NumberOfActiveAccounts.AnyManaged.Last7Days", 0);
        histograms.expect_total_count("Signin.NumberOfActiveAccounts.AnyManaged.Last28Days", 0);
        histograms.expect_unique_sample("Signin.NumberOfActiveManagedAccounts.Last7Days", 0, 1);
        histograms.expect_unique_sample("Signin.NumberOfActiveManagedAccounts.Last28Days", 0, 1);
    }

    #[test]
    fn records_managedness_of_accounts() {
        let f = Fixture::new();
        let histograms = HistogramTester::new(&f.histograms);
        // The metrics were previously recorded, not too long ago.
        f.local_state
            .set_time(TIMER_PREF_NAME, f.now() - TimeDelta::from_hours(1));
        let tracker = f.recorder();
        f.queue.run_until_idle();
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 0);
        }
        histograms.expect_total_count("Signin.NumberOfActiveAccounts.AnyManaged.Last7Days", 0);
        histograms.expect_total_count("Signin.NumberOfActiveAccounts.AnyManaged.Last28Days", 0);

        // A personal account signs in.
        f.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.mark_account_as_active_now(&gaia("first_gaia"), Tribool::False);
        // After some more time, the user switches to a managed account.
        f.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.mark_account_as_active_now(&gaia("first_managed_gaia"), Tribool::True);
        // After some more time, the user switches to another managed account.
        f.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.mark_account_as_active_now(&gaia("second_managed_gaia"), Tribool::True);

        // Enough time passes to trigger a metrics emission.
        f.fast_forward_by(TimeDelta::from_hours(24));

        // There should be 3 accounts total.
        histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last7Days", 3, 1);
        histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last28Days", 3, 1);
        // Some of the accounts were managed, so "AnyManaged" should be recorded.
        histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.AnyManaged.Last7Days", 3, 1);
        histograms.expect_unique_sample(
            "Signin.NumberOfActiveAccounts.AnyManaged.Last28Days",
            3,
            1,
        );
        // And finally, there should be 2 managed accounts.
        histograms.expect_unique_sample("Signin.NumberOfActiveManagedAccounts.Last7Days", 2, 1);
        histograms.expect_unique_sample("Signin.NumberOfActiveManagedAccounts.Last28Days", 2, 1);
    }

    #[test]
    fn records_managedness_of_accounts_when_determined_later() {
        let f = Fixture::new();
        let histograms = HistogramTester::new(&f.histograms);
        // The metrics were previously recorded, not too long ago.
        f.local_state
            .set_time(TIMER_PREF_NAME, f.now() - TimeDelta::from_hours(1));
        let tracker = f.recorder();
        f.queue.run_until_idle();
        for name in UNCONDITIONAL_HISTOGRAMS {
            histograms.expect_total_count(name, 0);
        }
        histograms.expect_total_count("Signin.NumberOfActiveAccounts.AnyManaged.Last7Days", 0);
        histograms.expect_total_count("Signin.NumberOfActiveAccounts.AnyManaged.Last28Days", 0);

        // A personal account signs in.
        f.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.mark_account_as_active_now(&gaia("first_gaia"), Tribool::False);
        // After some more time, the user switches to a managed account. The
        // managed-ness is initially unknown, but gets determined soon.
        f.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.mark_account_as_active_now(&gaia("first_managed_gaia"), Tribool::Unknown);
        f.fast_forward_by(TimeDelta::from_secs(5));
        tracker.mark_account_as_managed(&gaia("first_managed_gaia"), true);
        // After some more time, the user switches to another managed account, but
        // the managed-ness is not known yet.
        f.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.mark_account_as_active_now(&gaia("second_managed_gaia"), Tribool::Unknown);

        // There are 3 accounts now, but only 2 of them have a known managed-ness.
        assert_eq!(f.active_count(), 3);
        assert_eq!(f.managed_count(), 2);

        // Enough time passes to trigger a metrics emission.
        f.fast_forward_by(TimeDelta::from_hours(24));

        // There should be 3 accounts total.
        histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last7Days", 3, 1);
        histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last28Days", 3, 1);
        // One of the accounts was (known to be) managed, so "AnyManaged" should be
        // recorded.
        histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.AnyManaged.Last7Days", 3, 1);
        histograms.expect_unique_sample(
            "Signin.NumberOfActiveAccounts.AnyManaged.Last28Days",
            3,
            1,
        );
        // Only one account should be recorded as managed - "unknown" defaults to
        // "not managed" for these metrics.
        histograms.expect_unique_sample("Signin.NumberOfActiveManagedAccounts.Last7Days", 1, 1);
        histograms.expect_unique_sample("Signin.NumberOfActiveManagedAccounts.Last28Days", 1, 1);

        // Finally, the managed-ness of the second account gets determined.
        tracker.mark_account_as_managed(&gaia("second_managed_gaia"), true);
        assert_eq!(f.active_count(), 3);
        assert_eq!(f.managed_count(), 3);

        // The next metrics emission should recognize both managed accounts.
        f.fast_forward_by(TimeDelta::from_hours(24));
        histograms.expect_bucket_count("Signin.NumberOfActiveManagedAccounts.Last7Days", 2, 1);
        histograms.expect_bucket_count("Signin.NumberOfActiveManagedAccounts.Last28Days", 2, 1);
    }

    #[test]
    fn records_number_of_accounts_in_7_and_28_days() {
        // The metrics were previously recorded, and the next emission is
        // (24-13)==11 hours away.
        let f = Fixture::new();
        f.local_state
            .set_time(TIMER_PREF_NAME, f.now() - TimeDelta::from_hours(13));
        let tracker = f.recorder();
        tracker.mark_account_as_active_now(&gaia("first_gaia"), Tribool::False);
        f.fast_forward_by(TimeDelta::from_days(1));
        tracker.mark_account_as_active_now(&gaia("second_gaia"), Tribool::False);
        f.fast_forward_by(TimeDelta::from_days(1));
        tracker.mark_account_as_active_now(&gaia("third_gaia"), Tribool::False);
        f.fast_forward_by(TimeDelta::from_days(3));
        f.fast_forward_by(TimeDelta::from_hours(12));

        // "first_gaia" was now last used 5.5 days ago, "second_gaia" 4.5 days
        // ago, and "third_gaia" 3.5 days ago. The next metrics emission is 23
        // hours away.
        {
            let histograms = HistogramTester::new(&f.histograms);
            f.fast_forward_by(TimeDelta::from_days(1));
            // All 3 accounts were used within the last 7 days.
            histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last7Days", 3, 1);
            histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last28Days", 3, 1);
        }
        {
            let histograms = HistogramTester::new(&f.histograms);
            f.fast_forward_by(TimeDelta::from_days(1));
            // The last 2 accounts were used in the last 7 days. All 3 accounts
            // are still in the 28-day window.
            histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last7Days", 2, 1);
            histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last28Days", 3, 1);
        }

        f.fast_forward_by(TimeDelta::from_days(20));
        {
            let histograms = HistogramTester::new(&f.histograms);
            f.fast_forward_by(TimeDelta::from_days(1));
            // No accounts were active in the last 7 days. 2 accounts are still in
            // the 28-day window.
            histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last7Days", 0, 1);
            histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last28Days", 2, 1);
        }

        tracker.mark_account_as_active_now(&gaia("second_gaia"), Tribool::False);
        {
            let histograms = HistogramTester::new(&f.histograms);
            f.fast_forward_by(TimeDelta::from_days(1));
            // The second account was now active again in the last 7 days.
            histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last7Days", 1, 1);
            histograms.expect_unique_sample("Signin.NumberOfActiveAccounts.Last28Days", 2, 1);
        }
    }

    #[test]
    fn cleans_up_expired_entries() {
        let f = Fixture::new();
        f.local_state
            .set_time(TIMER_PREF_NAME, f.now() - TimeDelta::from_hours(13));
        let tracker = f.recorder();
        tracker.mark_account_as_active_now(&gaia("first_gaia"), Tribool::False);
        f.fast_forward_by(TimeDelta::from_days(1));
        tracker.mark_account_as_active_now(&gaia("second_gaia"), Tribool::False);
        f.fast_forward_by(TimeDelta::from_hours(12));

        // Sanity check: Now both accounts should be stored in the pref.
        assert_eq!(f.active_count(), 2);
        assert_eq!(f.managed_count(), 2);

        f.fast_forward_by(TimeDelta::from_days(27));
        // Now "first_gaia" was last used just over 28 days ago, so it should've
        // been removed from the pref. "second_gaia" was used just under 28 days
        // ago, so should still be there.
        assert_eq!(f.active_count(), 1);
        assert_eq!(f.managed_count(), 1);
    }

    #[test]
    fn last_active_time_of_unknown_account_is_none() {
        let f = Fixture::new();
        let tracker = f.recorder();
        assert_eq!(
            tracker.get_last_active_time_for_account(&gaia("nobody")),
            None
        );
    }
}
