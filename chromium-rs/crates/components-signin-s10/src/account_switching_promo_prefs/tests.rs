// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `account_switching_promo_prefs_unittest.cc`.

use std::any::Any;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TestClock, TimeDelta};
use components_prefs_s1::pref_observer::PrefObserver;
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s2::pref_service::PrefService;
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::*;
use crate::test_support::make_pref_service;

const SWITCHED_AWAY_HISTOGRAM: &str = "Signin.AccountSwitchingPromo.SwitchedAwayWithin24Hours";

/// The test fixture of the C++ `AccountSwitchingPromoPrefsTest`.
struct Fixture {
    prefs: Rc<PrefService>,
    clock: TestClock,
    histograms: Histograms,
    account_a: GaiaId,
    account_b: GaiaId,
    account_c: GaiaId,
    account_d: GaiaId,
}

impl Fixture {
    fn new() -> Self {
        let registry = Rc::new(PrefRegistry::new());
        register_on(&registry);
        let prefs = make_pref_service(registry);
        Self {
            prefs,
            clock: TestClock::default(),
            histograms: Histograms::default(),
            account_a: GaiaId::new("gaia_a".to_owned()),
            account_b: GaiaId::new("gaia_b".to_owned()),
            account_c: GaiaId::new("gaia_c".to_owned()),
            account_d: GaiaId::new("gaia_d".to_owned()),
        }
    }

    fn can_show(&self, primary: &GaiaId, target: &GaiaId) -> bool {
        can_show_account_switching_promo(&self.prefs, primary, target)
    }

    fn dismiss(&self, primary: &GaiaId, target: &GaiaId) {
        record_account_switching_promo_explicitly_dismissed(&self.prefs, primary, target);
    }

    fn accept(&self, target: &GaiaId) {
        record_account_switching_promo_accepted(&self.prefs, target, &self.clock);
    }

    fn retention(&self, current_primary: &GaiaId) {
        maybe_record_account_switching_retention(
            &self.prefs,
            current_primary,
            &self.clock,
            &self.histograms,
        );
    }

    fn delete_removed(&self, active: &[&GaiaId]) {
        let active: BTreeSet<GaiaId> = active.iter().map(|id| (*id).clone()).collect();
        delete_account_switching_promo_state_for_removed_accounts(&self.prefs, &active);
    }

    fn advance(&self, delta: TimeDelta) {
        self.clock.advance(delta);
    }

    fn empty_id() -> GaiaId {
        GaiaId::new(String::new())
    }
}

/// Counts the changes of the promo pref, as the C++ `PrefChangeRegistrar` does.
struct ChangeCounter {
    count: Cell<usize>,
}

impl PrefObserver for ChangeCounter {
    fn on_service_destroyed(&self, _service: &dyn Any) {}

    fn on_preference_changed(&self, _service: &dyn Any, pref_name: &str) {
        if pref_name == ACCOUNT_SWITCHING_PROMO_STATE_PREF {
            self.count.set(self.count.get() + 1);
        }
    }
}

#[test]
fn initially_allowed() {
    let f = Fixture::new();
    assert!(f.can_show(&f.account_a, &f.account_b));
}

#[test]
fn explicit_dismissal_suppresses_pair_at_two_dismissals() {
    let f = Fixture::new();
    f.dismiss(&f.account_a, &f.account_b);
    assert!(f.can_show(&f.account_a, &f.account_b));
    f.dismiss(&f.account_a, &f.account_b);
    assert!(!f.can_show(&f.account_a, &f.account_b));
    // Another pair (A -> C) remains eligible.
    assert!(f.can_show(&f.account_a, &f.account_c));
    // The reverse direction (B -> A) remains eligible as well.
    assert!(f.can_show(&f.account_b, &f.account_a));
}

#[test]
fn removing_target_account_deletes_pair_dismissal_state_from_prefs() {
    let f = Fixture::new();
    f.dismiss(&f.account_a, &f.account_b);
    f.dismiss(&f.account_a, &f.account_b);
    f.dismiss(&f.account_a, &f.account_c);
    f.dismiss(&f.account_a, &f.account_c);
    f.dismiss(&f.account_c, &f.account_d);
    f.dismiss(&f.account_c, &f.account_d);
    assert!(!f.can_show(&f.account_a, &f.account_b));
    assert!(!f.can_show(&f.account_a, &f.account_c));
    assert!(!f.can_show(&f.account_c, &f.account_d));

    // Remove Account B from the device; A, C, and D remain active.
    f.delete_removed(&[&f.account_a, &f.account_c, &f.account_d]);

    // Since Account B was removed, the (A -> B) dismissal history is deleted.
    assert!(f.can_show(&f.account_a, &f.account_b));
    // Since both A and C remain active, (A -> C) remains suppressed.
    assert!(!f.can_show(&f.account_a, &f.account_c));
    // Unrelated pair (C -> D) also remains suppressed.
    assert!(!f.can_show(&f.account_c, &f.account_d));
}

#[test]
fn removing_primary_account_deletes_pair_dismissal_state_from_prefs() {
    let f = Fixture::new();
    f.dismiss(&f.account_a, &f.account_b);
    f.dismiss(&f.account_a, &f.account_b);
    assert!(!f.can_show(&f.account_a, &f.account_b));

    // Remove primary Account A from the device; B remains active.
    f.delete_removed(&[&f.account_b]);

    assert!(f.can_show(&f.account_a, &f.account_b));
}

#[test]
fn delete_on_empty_prefs_is_no_op() {
    let f = Fixture::new();
    f.delete_removed(&[]);
    assert!(f.can_show(&f.account_a, &f.account_b));
}

#[test]
fn empty_active_accounts_deletes_all_state() {
    let f = Fixture::new();
    f.dismiss(&f.account_a, &f.account_b);
    f.dismiss(&f.account_a, &f.account_b);
    assert!(!f.can_show(&f.account_a, &f.account_b));
    f.delete_removed(&[]);
    assert!(f.can_show(&f.account_a, &f.account_b));
}

#[test]
fn delete_notifies_observers_only_when_state_is_deleted() {
    let f = Fixture::new();
    f.dismiss(&f.account_a, &f.account_b);
    f.dismiss(&f.account_a, &f.account_b);
    f.accept(&f.account_c);
    assert!(!f.can_show(&f.account_a, &f.account_b));

    let counter = Rc::new(ChangeCounter {
        count: Cell::new(0),
    });
    let observer: Rc<dyn PrefObserver> = counter.clone();
    f.prefs.add_pref_observer_all_prefs(observer.clone());

    // No account referenced by the stored state was removed.
    f.delete_removed(&[&f.account_a, &f.account_b, &f.account_c, &f.account_d]);
    assert_eq!(0, counter.count.get());
    assert!(!f.can_show(&f.account_a, &f.account_b));

    // Account B was removed.
    f.delete_removed(&[&f.account_a, &f.account_c, &f.account_d]);
    assert_eq!(1, counter.count.get());
    assert!(f.can_show(&f.account_a, &f.account_b));

    f.prefs.remove_pref_observer_all_prefs(&observer);
}

#[test]
fn switching_back_within_24_hours_logs_true() {
    let f = Fixture::new();
    f.accept(&f.account_b);
    // Calls while the target account is still primary do not record anything.
    f.retention(&f.account_b);
    assert_eq!(
        f.histograms.samples(SWITCHED_AWAY_HISTOGRAM),
        Vec::<i64>::new()
    );

    f.advance(TimeDelta::from_hours(12));
    f.retention(&f.account_a);
    assert_eq!(f.histograms.samples(SWITCHED_AWAY_HISTOGRAM), vec![1]);

    // The state is cleared once recorded.
    f.retention(&f.account_b);
    assert_eq!(f.histograms.samples(SWITCHED_AWAY_HISTOGRAM), vec![1]);
}

#[test]
fn switching_to_other_account_within_24_hours_logs_true() {
    let f = Fixture::new();
    f.accept(&f.account_b);
    f.advance(TimeDelta::from_hours(1));
    f.retention(&f.account_c);
    assert_eq!(f.histograms.samples(SWITCHED_AWAY_HISTOGRAM), vec![1]);
}

#[test]
fn signing_out_within_24_hours_logs_true() {
    let f = Fixture::new();
    f.accept(&f.account_b);
    f.advance(TimeDelta::from_hours(1));
    f.retention(&Fixture::empty_id());
    assert_eq!(f.histograms.samples(SWITCHED_AWAY_HISTOGRAM), vec![1]);
}

#[test]
fn retaining_for_24_hours_logs_false() {
    let f = Fixture::new();
    f.accept(&f.account_b);
    // Before 24 hours have elapsed, checking retention records nothing.
    f.advance(TimeDelta::from_hours(5));
    f.retention(&f.account_b);
    assert_eq!(
        f.histograms.samples(SWITCHED_AWAY_HISTOGRAM),
        Vec::<i64>::new()
    );

    f.advance(TimeDelta::from_hours(20));
    f.retention(&f.account_b);
    assert_eq!(f.histograms.samples(SWITCHED_AWAY_HISTOGRAM), vec![0]);
}

#[test]
fn exact_24_hours_boundary_logs_false() {
    let f = Fixture::new();
    f.accept(&f.account_b);
    f.advance(TimeDelta::from_hours(24) - TimeDelta::from_secs(1));
    f.retention(&f.account_b);
    assert_eq!(
        f.histograms.samples(SWITCHED_AWAY_HISTOGRAM),
        Vec::<i64>::new()
    );

    f.advance(TimeDelta::from_secs(1));
    f.retention(&f.account_b);
    assert_eq!(f.histograms.samples(SWITCHED_AWAY_HISTOGRAM), vec![0]);
}

#[test]
fn switching_back_after_24_hours_logs_false() {
    let f = Fixture::new();
    f.accept(&f.account_b);
    f.advance(TimeDelta::from_hours(30));
    f.retention(&f.account_a);
    assert_eq!(f.histograms.samples(SWITCHED_AWAY_HISTOGRAM), vec![0]);

    f.retention(&f.account_a);
    assert_eq!(f.histograms.count(SWITCHED_AWAY_HISTOGRAM, 0), 1);
    assert_eq!(f.histograms.samples(SWITCHED_AWAY_HISTOGRAM).len(), 1);
}

#[test]
fn removing_target_account_deletes_retention_state() {
    let f = Fixture::new();
    f.accept(&f.account_b);
    f.delete_removed(&[&f.account_a]);
    f.advance(TimeDelta::from_hours(1));
    f.retention(&f.account_a);
    assert_eq!(
        f.histograms.samples(SWITCHED_AWAY_HISTOGRAM),
        Vec::<i64>::new()
    );
}

#[test]
fn no_metric_logged_when_no_switch_accepted() {
    let f = Fixture::new();
    f.retention(&f.account_a);
    f.retention(&Fixture::empty_id());
    assert_eq!(
        f.histograms.samples(SWITCHED_AWAY_HISTOGRAM),
        Vec::<i64>::new()
    );
}
