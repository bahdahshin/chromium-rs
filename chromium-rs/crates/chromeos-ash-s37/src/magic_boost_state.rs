// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/magic_boost/public/cpp/magic_boost_state.h` and `.cc`.
//!
//! The C++ class `MagicBoostState` is a base class with pure virtual methods,
//! and one instance exists per thread. Here the base class is the struct
//! [`MagicBoostStateBase`], which holds the state and the observers. The
//! subclass implements the trait [`MagicBoostState`] and gives the base through
//! [`MagicBoostState::base`]. The methods of the C++ base class are provided
//! methods of the trait.
//!
//! The C++ constructor sets the global instance. A Rust value is made with `Rc`
//! first, so the subclass calls [`install`] after it is created. [`get`] gives the
//! installed instance, if it is still alive. The instance is per thread, as the
//! C++ global is per process and the tests run on several threads.
//!
//! The state is read and written through `Cell`s, and observers get `&self`.
//! So an observer can read the state while it is being notified.

#![allow(non_camel_case_types)]

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;

/// HMR consent is two phases. These are flows and state transitions.
///
/// Flow A (Mini Card):
/// 1. Mini card is shown (kUnset -> kPendingDisclaimer | kDeclined)
/// 2. Disclaimer dialog is shown (kPendingDisclaimer -> kApproved | kDeclined)
///
/// *: If a user has pressed [No Thanks] in the mini card, kDeclined is set.
///
/// Flow B (Settings):
/// 1. A user toggles HMR settings in Settings UI
///    (kUnset | kDeclined -> kPendingDisclaimer)
/// 2. Disclaimer dialog is shown (kPendingDisclaimer -> kApproved | kDeclined)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum HMRConsentStatus {
    /// User has agreed to consent by pressing the accept button on the disclaimer
    /// UI.
    kApproved = 0,
    /// User has disagreed to consent by pressing the decline button on the
    /// disclaimer UI or the opt-in card.
    kDeclined = 1,
    /// This state is being used when the feature is turned on through the Settings
    /// app or a mini card and consent status is unset. In this case, we will show
    /// the disclaimer UI when users try to access the Mahi feature through the
    /// Mahi menu card.
    kPendingDisclaimer = 2,
    /// Users hasn't accept nor decline the consent.
    kUnset = 3,
}

/// `operator<<(std::ostream&, HMRConsentStatus)`: the name of the value.
impl fmt::Display for HMRConsentStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            HMRConsentStatus::kApproved => "kApproved",
            HMRConsentStatus::kDeclined => "kDeclined",
            HMRConsentStatus::kPendingDisclaimer => "kPendingDisclaimer",
            HMRConsentStatus::kUnset => "kUnset",
        };
        f.write_str(name)
    }
}

/// `MagicBoostState::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Error {
    /// A value is not loaded yet.
    Uninitialized,
}

/// `base::expected<T, MagicBoostState::Error>`. The C++ `expected` is written as
/// `Result`, so `has_value()` is `is_ok()`.
pub type Expected<T> = Result<T, Error>;

/// `MagicBoostState::Observer`, a checked observer. Observers are held weakly by
/// the observer list.
pub trait MagicBoostObserver {
    fn on_user_eligible_for_genai_features_updated(&self, _eligible: bool) {}
    fn on_magic_boost_enabled_updated(&self, _enabled: bool) {}
    fn on_hmr_enabled_updated(&self, _enabled: bool) {}
    fn on_hmr_consent_status_updated(&self, _status: HMRConsentStatus) {}

    /// `MagicBoostState` is being deleted. All `ScopedObservation`s MUST get
    /// reset. `ScopedObservation::Reset` accesses source (i.e., magic boost
    /// state pointer). This is intentionally defined as a pure virtual function
    /// as all observers care this.
    fn on_is_deleting(&self);
}

/// The data of the C++ base class `MagicBoostState`.
///
/// Use `base::expected` instead of `std::optional` to avoid implicit bool
/// conversion: https://abseil.io/tips/141. Here it is `Result`.
pub struct MagicBoostStateBase {
    is_user_eligible_for_genai_features: Cell<Expected<bool>>,
    magic_boost_enabled: Cell<Expected<bool>>,
    hmr_enabled: Cell<Expected<bool>>,
    hmr_consent_status: Cell<Expected<HMRConsentStatus>>,
    hmr_consent_window_dismiss_count: Cell<i32>,
    observers: ObserverList<dyn MagicBoostObserver>,
}

impl Default for MagicBoostStateBase {
    fn default() -> Self {
        Self {
            is_user_eligible_for_genai_features: Cell::new(Err(Error::Uninitialized)),
            magic_boost_enabled: Cell::new(Err(Error::Uninitialized)),
            hmr_enabled: Cell::new(Err(Error::Uninitialized)),
            hmr_consent_status: Cell::new(Err(Error::Uninitialized)),
            hmr_consent_window_dismiss_count: Cell::new(0),
            observers: ObserverList::default(),
        }
    }
}

impl MagicBoostStateBase {
    /// `NotifyOnIsDeleting`: tells every observer that the state is being deleted.
    fn notify_on_is_deleting(&self) {
        self.observers.notify(|observer| observer.on_is_deleting());
    }
}

impl Drop for MagicBoostStateBase {
    /// `~MagicBoostState()` notifies the observers first.
    fn drop(&mut self) {
        self.notify_on_is_deleting();
    }
}

/// `MagicBoostState`: the methods of the base class, and the pure virtual methods
/// that a subclass implements.
pub trait MagicBoostState {
    /// The data of the base class.
    fn base(&self) -> &MagicBoostStateBase;

    /// Check if HMR requires the notice banner to appear in the settings page.
    /// It will be false in lacros and if the HMR consent status is anything other
    /// than Declined.
    fn can_show_notice_banner_for_hmr(&self) -> bool;

    /// Increments HMRWindowDismissCount count and returns an incremented value.
    /// Note that this method is not thread safe, i.e., this increment does NOT
    /// operate as an atomic operation. Reading HMRWindowDismissCount immediately
    /// after the write can read a stale value.
    fn async_increment_hmr_consent_window_dismiss_count(&self) -> i32;

    /// Writes consent status and a respective enabled state to the pref. Note that
    /// this method returns BEFORE a write is completed. Reading consent status
    /// and/or enabled state immediately after the write can read a stale value.
    fn async_write_consent_status(&self, consent_status: HMRConsentStatus);

    /// Writes HMR enabled value to the pref. Note that this method returns BEFORE
    /// a write is completed. Reading consent status and/or enabled state
    /// immediately after the write can read a stale value.
    fn async_write_hmr_enabled(&self, enabled: bool);

    /// Indicates if the Orca feature should be included in the opt-in flow. The
    /// default does nothing, and the callback is dropped without being run.
    fn should_include_orca_in_opt_in(&self, _callback: Box<dyn FnOnce(bool)>) {}

    fn should_include_orca_in_opt_in_sync(&self) -> bool;

    /// Marks Orca consent status as rejected and disable the feature.
    fn disable_orca_feature(&self);

    /// Marks Lobster settings toggle off.
    fn disable_lobster_settings(&self);

    /// Returns eligibility of gen-AI features. Returns `Error::Uninitialized` if
    /// a dependent service is not initialized yet.
    fn is_user_eligible_for_genai_features_expected(&self) -> Expected<bool>;

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn MagicBoostObserver>) {
        self.base().observers.add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn MagicBoostObserver>) {
        self.base().observers.remove(observer);
    }

    /// `ShouldShowHmrCard`: true if Quick Answers or Mahi card should be shown
    /// (either consent is approved or pending).
    ///
    /// # Panics
    ///
    /// Panics if a consent status is set that is not approved, pending or unset,
    /// after the declined check. The C++ has a `CHECK` there.
    fn should_show_hmr_card(&self) -> bool {
        let status = self.base().hmr_consent_status.get();
        // Should not show if consent_status is `kDeclined` (users explicitly decline
        // in the opt-in flow).
        if status == Ok(HMRConsentStatus::kDeclined) {
            return false;
        }

        if let Ok(status) = status {
            assert!(
                status == HMRConsentStatus::kApproved
                    || status == HMRConsentStatus::kPendingDisclaimer
                    || status == HMRConsentStatus::kUnset,
                "unexpected HMR consent status {status}"
            );
        }

        true
    }

    /// `IsUserEligibleForGenAIFeatures`. Tries reading eligibility value again if
    /// it's not set yet. See crbug.com/429501088 for details.
    ///
    /// Returns false if the value is not available, as a fail-safe.
    fn is_user_eligible_for_genai_features(&self) -> bool {
        if self
            .base()
            .is_user_eligible_for_genai_features
            .get()
            .is_err()
        {
            // If the value is not loaded yet, try loading it now as it might be
            // available now. To determine eligibility, extended account info is
            // required, which is loaded as an async operation. We read the value after
            // refresh tokens are loaded in `IdentityManager`. But it turned out that
            // it's not enough for after-OOBE case. The correct fix will monitor updates
            // of extended account info, update and propagate availability properly.
            //
            // As a quick fix, we try re-loading availability as it gets requested by a
            // client. The value should be loaded soon after refresh tokens are loaded.
            // So there is a high-chance that the value is available at the time this
            // method is called from a client side code.
            //
            // See crbug.com/429501088 for details.
            let expected = self.is_user_eligible_for_genai_features_expected();
            self.base()
                .is_user_eligible_for_genai_features
                .set(expected);
            if let Ok(eligible) = expected {
                self.update_user_eligible_for_genai_features(eligible);
            }
        }

        // Returns false if value is not available for fail-safe.
        self.base()
            .is_user_eligible_for_genai_features
            .get()
            .unwrap_or(false)
    }

    /// `is_user_eligible_for_genai_features()`: the stored value, with its error
    /// when it is not loaded.
    fn user_eligible_for_genai_features_state(&self) -> Expected<bool> {
        self.base().is_user_eligible_for_genai_features.get()
    }

    /// `magic_boost_enabled()`: the stored value, with its error when it is not
    /// loaded.
    fn magic_boost_enabled(&self) -> Expected<bool> {
        self.base().magic_boost_enabled.get()
    }

    /// `hmr_enabled()`: the stored value, with its error when it is not loaded.
    fn hmr_enabled(&self) -> Expected<bool> {
        self.base().hmr_enabled.get()
    }

    /// `hmr_consent_status()`: the stored value, with its error when it is not
    /// loaded.
    fn hmr_consent_status(&self) -> Expected<HMRConsentStatus> {
        self.base().hmr_consent_status.get()
    }

    /// `hmr_consent_window_dismiss_count()`.
    fn hmr_consent_window_dismiss_count(&self) -> i32 {
        self.base().hmr_consent_window_dismiss_count.get()
    }

    /// `UpdateUserEligibleForGenAIFeatures` (protected in C++). Nothing happens
    /// when the value is unchanged. Otherwise observers are notified.
    fn update_user_eligible_for_genai_features(&self, eligible: bool) {
        if self.base().is_user_eligible_for_genai_features.get() == Ok(eligible) {
            return;
        }

        self.base()
            .is_user_eligible_for_genai_features
            .set(Ok(eligible));

        self.base()
            .observers
            .notify(|observer| observer.on_user_eligible_for_genai_features_updated(eligible));
    }

    /// `UpdateMagicBoostEnabled` (protected in C++).
    fn update_magic_boost_enabled(&self, enabled: bool) {
        self.base().magic_boost_enabled.set(Ok(enabled));
        self.base()
            .observers
            .notify(|observer| observer.on_magic_boost_enabled_updated(enabled));
    }

    /// `UpdateHMREnabled` (protected in C++).
    fn update_hmr_enabled(&self, enabled: bool) {
        self.base().hmr_enabled.set(Ok(enabled));
        self.base()
            .observers
            .notify(|observer| observer.on_hmr_enabled_updated(enabled));
    }

    /// `UpdateHMRConsentStatus` (protected in C++).
    fn update_hmr_consent_status(&self, consent_status: HMRConsentStatus) {
        self.base().hmr_consent_status.set(Ok(consent_status));
        self.base()
            .observers
            .notify(|observer| observer.on_hmr_consent_status_updated(consent_status));
    }

    /// `UpdateHMRConsentWindowDismissCount` (protected in C++). Observers are not
    /// notified.
    fn update_hmr_consent_window_dismiss_count(&self, dismiss_count: i32) {
        self.base()
            .hmr_consent_window_dismiss_count
            .set(dismiss_count);
    }
}

thread_local! {
    /// `g_magic_boost_state`: the installed instance of this thread.
    static INSTANCE: RefCell<Option<Weak<dyn MagicBoostState>>> = RefCell::new(None);
}

/// `MagicBoostState::Get()`: the installed instance, if it is still alive.
pub fn get() -> Option<Rc<dyn MagicBoostState>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// Makes `state` the instance that [`get`] returns. This is the part of the C++
/// constructor that sets the global.
///
/// # Panics
///
/// Panics if another instance is still alive (the C++ `CHECK(!g_magic_boost_state)`).
pub fn install(state: &Rc<dyn MagicBoostState>) {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        let alive = instance.as_ref().and_then(Weak::upgrade).is_some();
        assert!(!alive, "a MagicBoostState is already installed");
        *instance = Some(Rc::downgrade(state));
    });
}

/// `MagicBoostState::AssertPreconditionsOfHelpMeReadOrCrash`: checks the
/// preconditions of HMR. It uses `CHECK`s, so that the crash report shows which
/// condition failed.
///
/// # Panics
///
/// Panics if there is no instance, or if one of the conditions is not met.
pub fn assert_preconditions_of_help_me_read_or_crash() {
    let Some(state) = get() else {
        panic!("CHECK(magic_boost_state) failed");
    };
    assert!(
        state.is_user_eligible_for_genai_features(),
        "user is not eligible for GenAI features"
    );
    assert!(
        state.magic_boost_enabled() == Ok(true),
        "magic boost is not enabled"
    );
    assert!(state.hmr_enabled() == Ok(true), "HMR is not enabled");
    assert_eq!(
        state.hmr_consent_status(),
        Ok(HMRConsentStatus::kApproved),
        "HMR consent is not approved"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A subclass with fixed answers, which counts the calls of its virtual
    /// method.
    struct Fake {
        base: MagicBoostStateBase,
        eligible: Expected<bool>,
        eligibility_calls: Cell<u32>,
    }

    impl Fake {
        fn new(eligible: Expected<bool>) -> Rc<Self> {
            Rc::new(Self {
                base: MagicBoostStateBase::default(),
                eligible,
                eligibility_calls: Cell::new(0),
            })
        }
    }

    impl MagicBoostState for Fake {
        fn base(&self) -> &MagicBoostStateBase {
            &self.base
        }
        fn can_show_notice_banner_for_hmr(&self) -> bool {
            false
        }
        fn async_increment_hmr_consent_window_dismiss_count(&self) -> i32 {
            let count = self.hmr_consent_window_dismiss_count() + 1;
            self.update_hmr_consent_window_dismiss_count(count);
            count
        }
        fn async_write_consent_status(&self, consent_status: HMRConsentStatus) {
            self.update_hmr_consent_status(consent_status);
        }
        fn async_write_hmr_enabled(&self, enabled: bool) {
            self.update_hmr_enabled(enabled);
        }
        fn should_include_orca_in_opt_in_sync(&self) -> bool {
            false
        }
        fn disable_orca_feature(&self) {}
        fn disable_lobster_settings(&self) {}
        fn is_user_eligible_for_genai_features_expected(&self) -> Expected<bool> {
            self.eligibility_calls.set(self.eligibility_calls.get() + 1);
            self.eligible
        }
    }

    /// An observer that records the events it gets.
    #[derive(Default)]
    struct Recorder {
        events: RefCell<Vec<String>>,
    }

    impl MagicBoostObserver for Recorder {
        fn on_user_eligible_for_genai_features_updated(&self, eligible: bool) {
            self.events
                .borrow_mut()
                .push(format!("eligible {eligible}"));
        }
        fn on_magic_boost_enabled_updated(&self, enabled: bool) {
            self.events.borrow_mut().push(format!("enabled {enabled}"));
        }
        fn on_hmr_enabled_updated(&self, enabled: bool) {
            self.events.borrow_mut().push(format!("hmr {enabled}"));
        }
        fn on_hmr_consent_status_updated(&self, status: HMRConsentStatus) {
            self.events.borrow_mut().push(format!("consent {status}"));
        }
        fn on_is_deleting(&self) {
            self.events.borrow_mut().push("deleting".to_string());
        }
    }

    #[test]
    fn values_are_uninitialized_until_set() {
        let fake = Fake::new(Ok(true));
        assert_eq!(fake.magic_boost_enabled(), Err(Error::Uninitialized));
        assert_eq!(fake.hmr_enabled(), Err(Error::Uninitialized));
        assert_eq!(fake.hmr_consent_status(), Err(Error::Uninitialized));
        assert_eq!(
            fake.user_eligible_for_genai_features_state(),
            Err(Error::Uninitialized)
        );
        assert_eq!(fake.hmr_consent_window_dismiss_count(), 0);
    }

    #[test]
    fn eligibility_is_read_again_only_while_unset() {
        let fake = Fake::new(Ok(true));
        assert!(fake.is_user_eligible_for_genai_features());
        assert!(fake.is_user_eligible_for_genai_features());
        assert_eq!(fake.eligibility_calls.get(), 1);
        assert_eq!(fake.user_eligible_for_genai_features_state(), Ok(true));
    }

    #[test]
    fn eligibility_defaults_to_false_when_unavailable() {
        let fake = Fake::new(Err(Error::Uninitialized));
        assert!(!fake.is_user_eligible_for_genai_features());
        assert!(!fake.is_user_eligible_for_genai_features());
        assert_eq!(fake.eligibility_calls.get(), 2);
        assert_eq!(
            fake.user_eligible_for_genai_features_state(),
            Err(Error::Uninitialized)
        );
    }

    #[test]
    fn observer_sees_the_events_in_order() {
        let fake = Fake::new(Ok(false));
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn MagicBoostObserver> = recorder.clone();
        fake.add_observer(&observer);

        fake.update_user_eligible_for_genai_features(true);
        fake.update_user_eligible_for_genai_features(true);
        fake.update_magic_boost_enabled(false);
        fake.update_hmr_enabled(true);
        fake.async_write_consent_status(HMRConsentStatus::kPendingDisclaimer);
        fake.update_hmr_consent_window_dismiss_count(5);

        assert_eq!(
            *recorder.events.borrow(),
            vec![
                "eligible true".to_string(),
                "enabled false".to_string(),
                "hmr true".to_string(),
                "consent kPendingDisclaimer".to_string(),
            ]
        );
        fake.remove_observer(&observer);
    }

    #[test]
    fn increment_of_the_dismiss_count_is_stored() {
        let fake = Fake::new(Ok(false));
        assert_eq!(fake.async_increment_hmr_consent_window_dismiss_count(), 1);
        assert_eq!(fake.async_increment_hmr_consent_window_dismiss_count(), 2);
        assert_eq!(fake.hmr_consent_window_dismiss_count(), 2);
    }

    #[test]
    fn should_show_hmr_card_is_false_only_when_declined() {
        let fake = Fake::new(Ok(false));
        assert!(fake.should_show_hmr_card());
        fake.async_write_consent_status(HMRConsentStatus::kDeclined);
        assert!(!fake.should_show_hmr_card());
        fake.async_write_consent_status(HMRConsentStatus::kUnset);
        assert!(fake.should_show_hmr_card());
    }

    #[test]
    fn install_get_and_drop() {
        let fake = Fake::new(Ok(false));
        let state: Rc<dyn MagicBoostState> = fake.clone();
        assert!(get().is_none());
        install(&state);
        assert!(get().is_some());

        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn MagicBoostObserver> = recorder.clone();
        fake.add_observer(&observer);

        drop(state);
        drop(fake);
        assert!(get().is_none());
        assert_eq!(*recorder.events.borrow(), vec!["deleting".to_string()]);
    }

    #[test]
    #[should_panic(expected = "already installed")]
    fn installing_a_second_instance_panics() {
        let first: Rc<dyn MagicBoostState> = Fake::new(Ok(false));
        install(&first);
        let second: Rc<dyn MagicBoostState> = Fake::new(Ok(false));
        install(&second);
    }

    #[test]
    fn preconditions_pass_when_all_are_met() {
        let fake = Fake::new(Ok(true));
        let state: Rc<dyn MagicBoostState> = fake.clone();
        install(&state);
        fake.update_magic_boost_enabled(true);
        fake.update_hmr_enabled(true);
        fake.update_hmr_consent_status(HMRConsentStatus::kApproved);
        assert_preconditions_of_help_me_read_or_crash();
    }

    #[test]
    #[should_panic(expected = "HMR consent is not approved")]
    fn preconditions_panic_when_consent_is_not_approved() {
        let fake = Fake::new(Ok(true));
        let state: Rc<dyn MagicBoostState> = fake.clone();
        install(&state);
        fake.update_magic_boost_enabled(true);
        fake.update_hmr_enabled(true);
        fake.update_hmr_consent_status(HMRConsentStatus::kUnset);
        assert_preconditions_of_help_me_read_or_crash();
    }

    #[test]
    #[should_panic(expected = "CHECK(magic_boost_state) failed")]
    fn preconditions_panic_without_an_instance() {
        assert_preconditions_of_help_me_read_or_crash();
    }

    #[test]
    fn consent_status_names() {
        assert_eq!(HMRConsentStatus::kApproved.to_string(), "kApproved");
        assert_eq!(HMRConsentStatus::kDeclined.to_string(), "kDeclined");
        assert_eq!(
            HMRConsentStatus::kPendingDisclaimer.to_string(),
            "kPendingDisclaimer"
        );
        assert_eq!(HMRConsentStatus::kUnset.to_string(), "kUnset");
        assert_eq!(HMRConsentStatus::kUnset as i32, 3);
    }
}
