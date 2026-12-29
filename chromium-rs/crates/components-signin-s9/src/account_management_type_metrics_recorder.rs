// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/account_management_type_metrics_recorder.{h,cc}`.
//!
//! `AccountManagementTypeMetricsRecorder` is an `IdentityManager::Observer`. In
//! Rust the embedder forwards the two notifications to
//! [`AccountManagementTypeMetricsRecorder::on_refresh_tokens_loaded`] and
//! [`AccountManagementTypeMetricsRecorder::on_identity_manager_shutdown`].
//!
//! `AccountManagedStatusFinder` is in a header that no crate has. It is taken
//! here as the trait [`AccountManagedStatusFinder`] and the factory trait
//! [`AccountManagedStatusFinderFactory`], which the caller supplies.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome as Outcome;
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;

use crate::metrics::record;

/// The histogram of the outcome of each account.
const ACCOUNT_MANAGEMENT_TYPE_HISTOGRAM: &str = "Signin.AccountManagementType";
/// The histogram of the summary of all accounts.
const ACCOUNT_MANAGEMENT_TYPES_SUMMARY_HISTOGRAM: &str = "Signin.AccountManagementTypesSummary";

/// `AccountManagementTypeMetricsRecorder::AccountManagementTypesSummary`.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AccountManagementTypesSummary {
    /// 0 consumer accounts, 0 enterprise accounts.
    K0Consumer0Enterprise = 0,
    /// 0 consumer accounts, 1 enterprise account.
    K0Consumer1Enterprise = 1,
    /// 0 consumer accounts, 2 or more enterprise accounts.
    K0Consumer2plusEnterprise = 2,
    /// 1 consumer account, 0 enterprise accounts.
    K1Consumer0Enterprise = 3,
    /// 1 consumer account, 1 enterprise account.
    K1Consumer1Enterprise = 4,
    /// 1 consumer account, 2 or more enterprise accounts.
    K1Consumer2plusEnterprise = 5,
    /// 2 or more consumer accounts, 0 enterprise accounts.
    K2plusConsumer0Enterprise = 6,
    /// 2 or more consumer accounts, 1 enterprise account.
    K2plusConsumer1Enterprise = 7,
    /// 2 or more consumer accounts, 2 or more enterprise accounts.
    K2plusConsumer2plusEnterprise = 8,
}

impl AccountManagementTypesSummary {
    /// `kMaxValue`.
    pub const MAX_VALUE: AccountManagementTypesSummary =
        AccountManagementTypesSummary::K2plusConsumer2plusEnterprise;
}

/// The part of `AccountManagedStatusFinder` that the recorder reads.
pub trait AccountManagedStatusFinder {
    /// `AccountManagedStatusFinder::GetOutcome`. `Pending` until the status is known.
    fn get_outcome(&self) -> Outcome;
}

/// The part of `IdentityManager` that the recorder reads.
pub trait IdentityManagerForMetrics {
    /// `IdentityManager::AreRefreshTokensLoaded`.
    fn are_refresh_tokens_loaded(&self) -> bool;
    /// `IdentityManager::GetAccountsWithRefreshTokens`.
    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo>;
}

/// Creates the status finder of one account. The finder holds the identity
/// manager that the caller gave it.
pub trait AccountManagedStatusFinderFactory {
    /// The finder type.
    type Finder: AccountManagedStatusFinder + 'static;

    /// `std::make_unique<AccountManagedStatusFinder>(&identity_manager, account,
    /// callback)`. The finder calls `on_done` once when its outcome is known,
    /// as the C++ callback does. It does not call it when the outcome is known
    /// at once.
    fn create(&self, account: &CoreAccountInfo, on_done: Box<dyn FnOnce()>) -> Self::Finder;
}

/// `AccountManagementTypeMetricsRecorder::GetAccountTypesSummary`.
pub fn get_account_types_summary(
    num_consumer_accounts: usize,
    num_enterprise_accounts: usize,
) -> AccountManagementTypesSummary {
    use AccountManagementTypesSummary as S;
    match num_consumer_accounts {
        0 => match num_enterprise_accounts {
            0 => S::K0Consumer0Enterprise,
            1 => S::K0Consumer1Enterprise,
            _ => S::K0Consumer2plusEnterprise,
        },
        1 => match num_enterprise_accounts {
            0 => S::K1Consumer0Enterprise,
            1 => S::K1Consumer1Enterprise,
            _ => S::K1Consumer2plusEnterprise,
        },
        _ => match num_enterprise_accounts {
            0 => S::K2plusConsumer0Enterprise,
            1 => S::K2plusConsumer1Enterprise,
            _ => S::K2plusConsumer2plusEnterprise,
        },
    }
}

/// The state that the recorder shares with the status finder callbacks.
struct Inner<Finder> {
    /// `status_finders_`: the finder of each account that is still pending.
    status_finders: BTreeMap<CoreAccountId, Finder>,
    /// `num_pending_checks_`.
    num_pending_checks: usize,
    /// `num_consumer_accounts_`.
    num_consumer_accounts: usize,
    /// `num_enterprise_accounts_`.
    num_enterprise_accounts: usize,
}

/// `signin::AccountManagementTypeMetricsRecorder`.
pub struct AccountManagementTypeMetricsRecorder<F: AccountManagedStatusFinderFactory> {
    factory: F,
    inner: Rc<RefCell<Inner<F::Finder>>>,
    /// True while the recorder waits for the refresh tokens (`observation_`).
    observing: bool,
}

impl<F: AccountManagedStatusFinderFactory> AccountManagementTypeMetricsRecorder<F> {
    /// The constructor. If the refresh tokens are loaded, the accounts are
    /// queried at once. Otherwise the recorder waits for
    /// [`Self::on_refresh_tokens_loaded`].
    pub fn new<I: IdentityManagerForMetrics>(identity_manager: &I, factory: F) -> Self {
        let mut recorder = AccountManagementTypeMetricsRecorder {
            factory,
            inner: Rc::new(RefCell::new(Inner {
                status_finders: BTreeMap::new(),
                num_pending_checks: 0,
                num_consumer_accounts: 0,
                num_enterprise_accounts: 0,
            })),
            observing: false,
        };
        if identity_manager.are_refresh_tokens_loaded() {
            recorder.query_account_types(identity_manager);
        } else {
            recorder.observing = true;
        }
        recorder
    }

    /// `OnRefreshTokensLoaded`: queries the accounts and stops observing.
    pub fn on_refresh_tokens_loaded<I: IdentityManagerForMetrics>(&mut self, identity_manager: &I) {
        self.query_account_types(identity_manager);
        self.observing = false;
    }

    /// `OnIdentityManagerShutdown`: stops observing.
    pub fn on_identity_manager_shutdown(&mut self) {
        self.observing = false;
    }

    /// True while the recorder waits for the refresh tokens.
    pub fn is_observing(&self) -> bool {
        self.observing
    }

    /// `QueryAccountTypes`.
    ///
    /// # Panics
    ///
    /// Panics when the refresh tokens are not loaded, as the C++ `CHECK` does.
    fn query_account_types<I: IdentityManagerForMetrics>(&mut self, identity_manager: &I) {
        assert!(identity_manager.are_refresh_tokens_loaded());
        let accounts = identity_manager.get_accounts_with_refresh_tokens();
        self.inner.borrow_mut().num_pending_checks = accounts.len();
        for account in accounts {
            // The finder holds only a weak handle to the state, so it cannot
            // keep the recorder's state alive.
            let weak: Weak<RefCell<Inner<F::Finder>>> = Rc::downgrade(&self.inner);
            let account_id = account.account_id.clone();
            let on_done: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    account_type_determined(&inner, &account_id);
                }
            });
            let finder = self.factory.create(&account, on_done);
            let outcome = finder.get_outcome();
            let previous = self
                .inner
                .borrow_mut()
                .status_finders
                .insert(account.account_id.clone(), finder);
            // Drop the old finder, if any, outside the borrow.
            drop(previous);
            // If the type of account is known synchronously, the finder won't
            // call us back, so do it manually.
            if outcome != Outcome::Pending {
                account_type_determined(&self.inner, &account.account_id);
            }
        }
    }
}

/// `AccountTypeDetermined`: records the outcome of one account, and the summary
/// once every account is determined.
///
/// # Panics
///
/// Panics when the account has no finder, as the C++ `CHECK` does.
fn account_type_determined<Finder: AccountManagedStatusFinder>(
    inner: &Rc<RefCell<Inner<Finder>>>,
    account_id: &CoreAccountId,
) {
    // Take the finder out first, so that it is dropped outside the borrow.
    let finder = inner.borrow_mut().status_finders.remove(account_id);
    let Some(finder) = finder else {
        panic!("AccountTypeDetermined for an unknown account");
    };
    let outcome = finder.get_outcome();
    drop(finder);

    // Record per-account metrics.
    record_account_type_metrics(outcome);

    let summary = {
        let mut state = inner.borrow_mut();
        state.num_pending_checks = state.num_pending_checks.saturating_sub(1);

        // Update account-type counters.
        match outcome {
            // Error cases are ignored for the summary metrics.
            Outcome::Pending | Outcome::Error | Outcome::Timeout => {}
            Outcome::ConsumerGmail | Outcome::ConsumerWellKnown | Outcome::ConsumerNotWellKnown => {
                state.num_consumer_accounts += 1;
            }
            Outcome::EnterpriseGoogleDotCom | Outcome::Enterprise => {
                state.num_enterprise_accounts += 1;
            }
        }

        // If all account type queries have been completed, the summary is
        // recorded.
        if state.num_pending_checks == 0 {
            Some(get_account_types_summary(
                state.num_consumer_accounts,
                state.num_enterprise_accounts,
            ))
        } else {
            None
        }
    };

    if let Some(summary) = summary {
        record_account_type_summary_metrics(summary);
    }
}

/// `RecordAccountTypeMetrics`: records the outcome of one account.
fn record_account_type_metrics(outcome: Outcome) {
    record(ACCOUNT_MANAGEMENT_TYPE_HISTOGRAM, outcome as i64);
}

/// `RecordAccountTypeSummaryMetrics`: records the summary of the account types.
fn record_account_type_summary_metrics(summary: AccountManagementTypesSummary) {
    record(ACCOUNT_MANAGEMENT_TYPES_SUMMARY_HISTOGRAM, summary as i64);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::histograms;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use std::cell::Cell;

    /// A finder whose outcome is set by the test. It completes when the test
    /// calls [`FakeFactory::finish`].
    struct FakeFinder {
        outcome: Rc<Cell<Outcome>>,
    }

    impl AccountManagedStatusFinder for FakeFinder {
        fn get_outcome(&self) -> Outcome {
            self.outcome.get()
        }
    }

    /// Creates [`FakeFinder`]s. An account whose outcome is known at once is set
    /// with [`FakeFactory::known`] before the recorder starts.
    #[derive(Default)]
    struct FakeFactory {
        outcomes: RefCell<BTreeMap<String, Rc<Cell<Outcome>>>>,
        callbacks: RefCell<BTreeMap<String, Box<dyn FnOnce()>>>,
    }

    impl FakeFactory {
        /// The outcome of `gaia` is known at once.
        fn known(&self, gaia: &str, outcome: Outcome) {
            self.outcomes
                .borrow_mut()
                .insert(gaia.to_string(), Rc::new(Cell::new(outcome)));
        }

        /// The outcome of `gaia` becomes `outcome`, and its finder completes.
        fn finish(&self, gaia: &str, outcome: Outcome) {
            let cell = self.outcomes.borrow().get(gaia).cloned();
            let Some(cell) = cell else {
                panic!("no finder for {gaia}");
            };
            cell.set(outcome);
            let callback = self.callbacks.borrow_mut().remove(gaia);
            if let Some(callback) = callback {
                callback();
            }
        }
    }

    impl AccountManagedStatusFinderFactory for Rc<FakeFactory> {
        type Finder = FakeFinder;
        fn create(&self, account: &CoreAccountInfo, on_done: Box<dyn FnOnce()>) -> FakeFinder {
            let key = account.gaia.to_string();
            self.callbacks.borrow_mut().insert(key.clone(), on_done);
            let outcome = self
                .outcomes
                .borrow_mut()
                .entry(key)
                .or_insert_with(|| Rc::new(Cell::new(Outcome::Pending)))
                .clone();
            FakeFinder { outcome }
        }
    }

    struct FakeIdentityManager {
        loaded: bool,
        accounts: Vec<CoreAccountInfo>,
    }

    impl IdentityManagerForMetrics for FakeIdentityManager {
        fn are_refresh_tokens_loaded(&self) -> bool {
            self.loaded
        }
        fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
            self.accounts.clone()
        }
    }

    fn account(gaia: &str) -> CoreAccountInfo {
        let gaia_id = GaiaId::new(gaia.to_string());
        CoreAccountInfo {
            account_id: CoreAccountId::from_gaia_id(&gaia_id),
            gaia: gaia_id,
            email: format!("{gaia}@gmail.com"),
            is_under_advanced_protection: false,
        }
    }

    fn samples(name: &str) -> Vec<i64> {
        let mut values = histograms().samples(name);
        values.sort_unstable();
        values
    }

    fn outcome_samples() -> Vec<i64> {
        samples(ACCOUNT_MANAGEMENT_TYPE_HISTOGRAM)
    }

    fn summary_samples() -> Vec<i64> {
        samples(ACCOUNT_MANAGEMENT_TYPES_SUMMARY_HISTOGRAM)
    }

    #[test]
    fn get_account_types_summary_values() {
        use AccountManagementTypesSummary as S;
        assert_eq!(get_account_types_summary(0, 0), S::K0Consumer0Enterprise);
        assert_eq!(get_account_types_summary(0, 1), S::K0Consumer1Enterprise);
        assert_eq!(
            get_account_types_summary(0, 5),
            S::K0Consumer2plusEnterprise
        );
        assert_eq!(get_account_types_summary(1, 0), S::K1Consumer0Enterprise);
        assert_eq!(get_account_types_summary(1, 1), S::K1Consumer1Enterprise);
        assert_eq!(
            get_account_types_summary(1, 2),
            S::K1Consumer2plusEnterprise
        );
        assert_eq!(
            get_account_types_summary(2, 0),
            S::K2plusConsumer0Enterprise
        );
        assert_eq!(
            get_account_types_summary(3, 1),
            S::K2plusConsumer1Enterprise
        );
        assert_eq!(
            get_account_types_summary(4, 4),
            S::K2plusConsumer2plusEnterprise
        );
        assert_eq!(S::MAX_VALUE as i32, 8);
    }

    #[test]
    fn no_accounts() {
        let _ = histograms();
        let identity_manager = FakeIdentityManager {
            loaded: true,
            accounts: Vec::new(),
        };
        let _recorder = AccountManagementTypeMetricsRecorder::new(
            &identity_manager,
            Rc::new(FakeFactory::default()),
        );
        // No accounts, so nothing to check or wait for. The summary is not
        // recorded either, since no account was determined.
        assert!(outcome_samples().is_empty());
        assert!(summary_samples().is_empty());
    }

    #[test]
    fn some_accounts_known_synchronously() {
        let _ = histograms();
        // 2 consumer accounts and 1 enterprise account.
        let factory = Rc::new(FakeFactory::default());
        factory.known("consumer1", Outcome::ConsumerGmail);
        factory.known("consumer2", Outcome::ConsumerGmail);
        factory.known("enterprise", Outcome::Enterprise);
        let identity_manager = FakeIdentityManager {
            loaded: true,
            accounts: vec![
                account("consumer1"),
                account("consumer2"),
                account("enterprise"),
            ],
        };
        let _recorder = AccountManagementTypeMetricsRecorder::new(&identity_manager, factory);
        // The status of all accounts is known synchronously, so the histograms
        // are recorded at once.
        let mut expected = vec![Outcome::ConsumerGmail as i64; 2];
        expected.push(Outcome::Enterprise as i64);
        expected.sort_unstable();
        assert_eq!(outcome_samples(), expected);
        assert_eq!(
            summary_samples(),
            vec![AccountManagementTypesSummary::K2plusConsumer1Enterprise as i64]
        );
    }

    #[test]
    fn some_accounts_known_asynchronously() {
        let _ = histograms();
        // 1 consumer account and 2 enterprise accounts.
        let factory = Rc::new(FakeFactory::default());
        let identity_manager = FakeIdentityManager {
            loaded: true,
            accounts: vec![
                account("consumer"),
                account("enterprise1"),
                account("enterprise2"),
            ],
        };
        let factory_ref = factory.clone();
        let recorder = AccountManagementTypeMetricsRecorder::new(&identity_manager, factory_ref);
        // The status of the accounts isn't known yet.
        assert!(outcome_samples().is_empty());
        assert!(summary_samples().is_empty());

        // The status of all accounts becomes known.
        factory.finish("consumer", Outcome::ConsumerNotWellKnown);
        factory.finish("enterprise1", Outcome::Enterprise);
        factory.finish("enterprise2", Outcome::Enterprise);
        drop(recorder);

        assert_eq!(
            outcome_samples(),
            vec![
                Outcome::ConsumerNotWellKnown as i64,
                Outcome::Enterprise as i64,
                Outcome::Enterprise as i64,
            ]
        );
        assert_eq!(
            summary_samples(),
            vec![AccountManagementTypesSummary::K1Consumer2plusEnterprise as i64]
        );
    }

    #[test]
    fn some_accounts_known_sync_and_async() {
        let _ = histograms();
        // The first account's status is known synchronously, the second one's is not.
        let factory = Rc::new(FakeFactory::default());
        factory.known("enterprise1", Outcome::Enterprise);
        let identity_manager = FakeIdentityManager {
            loaded: true,
            accounts: vec![account("enterprise1"), account("enterprise2")],
        };
        let factory_ref = factory.clone();
        let _recorder = AccountManagementTypeMetricsRecorder::new(&identity_manager, factory_ref);
        // One account's status is recorded, but not the summary.
        assert_eq!(outcome_samples(), vec![Outcome::Enterprise as i64]);
        assert!(summary_samples().is_empty());

        // Once the other account's status becomes known, the summary is recorded.
        factory.finish("enterprise2", Outcome::Enterprise);
        assert_eq!(
            outcome_samples(),
            vec![Outcome::Enterprise as i64, Outcome::Enterprise as i64]
        );
        assert_eq!(
            summary_samples(),
            vec![AccountManagementTypesSummary::K0Consumer2plusEnterprise as i64]
        );
    }

    #[test]
    fn some_accounts_known_async_and_sync() {
        let _ = histograms();
        // The second account's status is known synchronously, the first one's is not.
        let factory = Rc::new(FakeFactory::default());
        factory.known("enterprise2", Outcome::Enterprise);
        let identity_manager = FakeIdentityManager {
            loaded: true,
            accounts: vec![account("enterprise1"), account("enterprise2")],
        };
        let factory_ref = factory.clone();
        let _recorder = AccountManagementTypeMetricsRecorder::new(&identity_manager, factory_ref);
        assert_eq!(outcome_samples(), vec![Outcome::Enterprise as i64]);
        assert!(summary_samples().is_empty());

        factory.finish("enterprise1", Outcome::Enterprise);
        assert_eq!(
            outcome_samples(),
            vec![Outcome::Enterprise as i64, Outcome::Enterprise as i64]
        );
        assert_eq!(
            summary_samples(),
            vec![AccountManagementTypesSummary::K0Consumer2plusEnterprise as i64]
        );
    }

    #[test]
    fn waits_for_refresh_tokens_then_queries() {
        let mut identity_manager = FakeIdentityManager {
            loaded: false,
            accounts: vec![account("gaia1")],
        };
        let factory = Rc::new(FakeFactory::default());
        let mut recorder =
            AccountManagementTypeMetricsRecorder::new(&identity_manager, factory.clone());
        assert!(recorder.is_observing());
        // Nothing is queried before the refresh tokens are loaded.
        assert!(factory.callbacks.borrow().is_empty());

        identity_manager.loaded = true;
        recorder.on_refresh_tokens_loaded(&identity_manager);
        assert!(!recorder.is_observing());
        // The account is queried now. Its status is not known yet.
        assert!(factory.callbacks.borrow().contains_key("gaia1"));
        assert!(outcome_samples().is_empty());
    }

    #[test]
    fn shutdown_stops_observing() {
        let identity_manager = FakeIdentityManager {
            loaded: false,
            accounts: Vec::new(),
        };
        let mut recorder = AccountManagementTypeMetricsRecorder::new(
            &identity_manager,
            Rc::new(FakeFactory::default()),
        );
        assert!(recorder.is_observing());
        recorder.on_identity_manager_shutdown();
        assert!(!recorder.is_observing());
    }
}
