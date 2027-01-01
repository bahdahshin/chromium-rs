// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/app_restore/app_restore_info.{h,cc}`.
//!
//! `AppRestoreInfo` is the singleton of this thread, reached through
//! [`with_instance`] in place of `GetInstance()`.
//!
//! The windows and widgets of the C++ API (`aura::Window`, `views::Widget`) are
//! not in any crate. They are passed as `&dyn Any`, and the observers downcast
//! them if they need the concrete type.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use components_user_manager_s1::account_id::AccountId;

/// `AppRestoreInfo::Observer`. The default methods do nothing.
pub trait AppRestoreInfoObserver {
    /// Notifies when the restore pref is changed. If the restore pref is 'Do not
    /// restore', `could_restore` is false. Otherwise, `could_restore` is true,
    /// for the pref 'Always' and 'Ask every time'.
    fn on_restore_pref_changed(&self, _account_id: &AccountId, _could_restore: bool) {}

    /// Notifies when `window` is ready to save the window info.
    ///
    /// When `window` is created, there might not be the app launch info yet. For
    /// example, if the ARC task is not created, there is no launch info. When the
    /// task is created, `on_app_launched` is called to notify observers to save
    /// the window info.
    fn on_app_launched(&self, _window: &dyn Any) {}

    /// If `window` is restored, notifies observers to restore `window`, when
    /// `window` has been initialized.
    ///
    /// For ARC app windows, when `window` is initialized, the task might not be
    /// created yet, so there is no window info, and `window` might be parent to a
    /// hidden container.
    fn on_window_initialized(&self, _window: &dyn Any) {}

    /// Called once the widget associated with an app restored window is
    /// initialized. This is called sometime after `on_window_initialized`, and
    /// the ARC task also may not be created yet at this point.
    fn on_widget_initialized(&self, _widget: &dyn Any) {}

    /// Called when `window` is ready to be parented to a valid desk container.
    ///
    /// For ARC app windows, called once a window which was created without an
    /// associated task is now associated with an ARC task.
    fn on_parent_window_to_valid_container(&self, _window: &dyn Any) {}
}

/// `AppRestoreInfo`: provides the information for [`AppRestoreInfoObserver`].
///
/// It tells whether the apps and browser windows should be restored for an
/// account, notifies when the restore pref of an account changes, and notifies
/// when a window is ready to be restored.
#[derive(Default)]
pub struct AppRestoreInfo {
    observers: ObserverList<dyn AppRestoreInfoObserver>,
    /// The accounts whose restore pref is 'Always' or 'Ask every time'. An
    /// account that is not here has the pref 'Do not restore'. `AccountId` has
    /// no `Eq`, so this is a list without duplicates.
    restore_prefs: RefCell<Vec<AccountId>>,
}

thread_local! {
    static INSTANCE: AppRestoreInfo = AppRestoreInfo::new();
}

/// `AppRestoreInfo::GetInstance()`: runs `f` with the singleton of this thread.
pub fn with_instance<R>(f: impl FnOnce(&AppRestoreInfo) -> R) -> R {
    INSTANCE.with(f)
}

impl AppRestoreInfo {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn AppRestoreInfoObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn AppRestoreInfoObserver>) {
        self.observers.remove(observer);
    }

    /// `CanPerformRestore`: whether the restore pref of `account_id` is 'Always'
    /// or 'Ask every time'.
    pub fn can_perform_restore(&self, account_id: &AccountId) -> bool {
        self.restore_prefs
            .borrow()
            .iter()
            .any(|id| id == account_id)
    }

    /// `SetRestorePref`: sets whether apps and pages can be restored for
    /// `account_id`. Observers are told only when the value changes.
    pub fn set_restore_pref(&self, account_id: &AccountId, could_restore: bool) {
        if could_restore == self.can_perform_restore(account_id) {
            return;
        }
        {
            // The borrow ends before the observers run, as they may read the pref.
            let mut restore_prefs = self.restore_prefs.borrow_mut();
            if could_restore {
                restore_prefs.push(account_id.clone());
            } else {
                restore_prefs.retain(|id| id != account_id);
            }
        }
        self.observers
            .notify(|observer| observer.on_restore_pref_changed(account_id, could_restore));
    }

    /// `OnAppLaunched`.
    pub fn on_app_launched(&self, window: &dyn Any) {
        self.observers
            .notify(|observer| observer.on_app_launched(window));
    }

    /// `OnWindowInitialized`.
    pub fn on_window_initialized(&self, window: &dyn Any) {
        self.observers
            .notify(|observer| observer.on_window_initialized(window));
    }

    /// `OnWidgetInitialized`.
    pub fn on_widget_initialized(&self, widget: &dyn Any) {
        self.observers
            .notify(|observer| observer.on_widget_initialized(widget));
    }

    /// `OnParentWindowToValidContainer`.
    pub fn on_parent_window_to_valid_container(&self, window: &dyn Any) {
        self.observers
            .notify(|observer| observer.on_parent_window_to_valid_container(window));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the restore pref changes of the accounts.
    #[derive(Default)]
    struct FakeAppRestoreInfoObserver {
        restore_prefs: RefCell<Vec<AccountId>>,
        /// The count of changes of each account, as (account, count) pairs.
        restore_pref_changed_count: RefCell<Vec<(AccountId, i32)>>,
    }

    impl FakeAppRestoreInfoObserver {
        fn can_perform_restore(&self, account_id: &AccountId) -> bool {
            self.restore_prefs
                .borrow()
                .iter()
                .any(|id| id == account_id)
        }

        fn restore_pref_changed_count(&self, account_id: &AccountId) -> i32 {
            self.restore_pref_changed_count
                .borrow()
                .iter()
                .find(|(id, _)| id == account_id)
                .map_or(0, |(_, count)| *count)
        }
    }

    impl AppRestoreInfoObserver for FakeAppRestoreInfoObserver {
        fn on_restore_pref_changed(&self, account_id: &AccountId, could_restore: bool) {
            if could_restore {
                self.restore_prefs.borrow_mut().push(account_id.clone());
            } else {
                self.restore_prefs
                    .borrow_mut()
                    .retain(|id| id != account_id);
            }
            let mut counts = self.restore_pref_changed_count.borrow_mut();
            match counts.iter_mut().find(|(id, _)| id == account_id) {
                Some((_, count)) => *count += 1,
                None => counts.push((account_id.clone(), 1)),
            }
        }
    }

    // Tests the OnRestorePrefChanged callback when the restore pref is reset.
    #[test]
    fn restore_pref() {
        let account_id1 = AccountId::from_user_email("aaa@gmail.com");
        let account_id2 = AccountId::from_user_email("bbb@gmail.com");
        with_instance(|info| {
            info.set_restore_pref(&account_id1, true);
            let observer = Rc::new(FakeAppRestoreInfoObserver::default());
            let observer_dyn: Rc<dyn AppRestoreInfoObserver> = observer.clone();
            info.add_observer(&observer_dyn);

            // Do not change the restore flag.
            info.set_restore_pref(&account_id1, true);
            info.set_restore_pref(&account_id2, false);
            assert_eq!(observer.restore_pref_changed_count(&account_id1), 0);
            assert_eq!(observer.restore_pref_changed_count(&account_id2), 0);
            assert!(info.can_perform_restore(&account_id1));
            assert!(!info.can_perform_restore(&account_id2));

            // Change the restore flag.
            info.set_restore_pref(&account_id1, false);
            info.set_restore_pref(&account_id2, true);
            assert_eq!(observer.restore_pref_changed_count(&account_id1), 1);
            assert_eq!(observer.restore_pref_changed_count(&account_id2), 1);
            assert!(!observer.can_perform_restore(&account_id1));
            assert!(observer.can_perform_restore(&account_id2));
            assert!(!info.can_perform_restore(&account_id1));
            assert!(info.can_perform_restore(&account_id2));

            info.remove_observer(&observer_dyn);
        });
    }
}
