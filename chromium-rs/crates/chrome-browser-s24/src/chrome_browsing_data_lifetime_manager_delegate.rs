// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The platform hooks of the browsing data lifetime manager: whether an
//! on-exit deletion is deferred, and the handle that keeps the browser alive
//! while it runs.
//!
//! Port of `chrome/browser/browsing_data/chrome_browsing_data_lifetime_manager_delegate.h`,
//! and of `chrome_browsing_data_lifetime_manager_delegate_default.cc`, which
//! defines the static `Create()` of the platforms that are not ChromeOS.
//!
//! The ChromeOS delegate, the body of `Create()` on ChromeOS, is in
//! `chrome_browsing_data_lifetime_manager_delegate_chromeos.cc`, which is not
//! part of this slice, so it is not ported here.
//!
//! The C++ `ScopedKeepAlive` of the default handle is the [`KeepAliveSource`]
//! trait, since the keep-alive registry is not a Rust type yet.

use std::any::Any;
use std::rc::Rc;

use chromium_base::feature::Feature;
use components_compose_s1::keep_alive_types::{KeepAliveOrigin, KeepAliveRestartOption};

/// `browsing_data::kDeferClearBrowsingDataOnExitDuringChromeOSShutdown`. The
/// C++ declares it for ChromeOS only. It is disabled by default.
pub const DEFER_CLEAR_BROWSING_DATA_ON_EXIT_DURING_CHROMEOS_SHUTDOWN: Feature = Feature {
    name: "DeferClearBrowsingDataOnExitDuringChromeOSShutdown",
    enabled_by_default: false,
};

/// Takes a keep-alive of the browser, as `ScopedKeepAlive` does in C++. The
/// returned guard holds the keep-alive until it is dropped.
pub trait KeepAliveSource {
    /// `ScopedKeepAlive(origin, restart_option)`.
    fn acquire(
        &self,
        origin: KeepAliveOrigin,
        restart_option: KeepAliveRestartOption,
    ) -> Box<dyn Any>;
}

/// `DefaultOnExitDeletionHandle`: holds a keep-alive until it is dropped.
struct DefaultOnExitDeletionHandle {
    _keep_alive: Box<dyn Any>,
}

impl OnExitDeletionHandle for DefaultOnExitDeletionHandle {
    fn is_holding_keep_alive(&self) -> bool {
        true
    }

    fn on_completed(&mut self) {}
}

/// `DefaultBrowsingDataLifetimeManagerDelegate`: defers nothing, and keeps the
/// browser alive while an on-exit deletion runs.
struct DefaultBrowsingDataLifetimeManagerDelegate {
    keep_alive: Rc<dyn KeepAliveSource>,
}

impl ChromeBrowsingDataLifetimeManagerDelegate for DefaultBrowsingDataLifetimeManagerDelegate {
    fn on_clear_browsing_data_on_exit_policy_configured(&mut self) {}

    fn should_defer_on_exit_deletion(&self, _keep_browser_alive: bool) -> bool {
        false
    }

    fn create_on_exit_deletion_handle(
        &mut self,
        keep_browser_alive: bool,
        _on_keep_alive_released: Box<dyn FnOnce()>,
    ) -> Option<Box<dyn OnExitDeletionHandle>> {
        if !keep_browser_alive {
            return None;
        }
        let keep_alive = self.keep_alive.acquire(
            KeepAliveOrigin::BrowsingDataLifetimeManager,
            KeepAliveRestartOption::Disabled,
        );
        Some(Box::new(DefaultOnExitDeletionHandle {
            _keep_alive: keep_alive,
        }))
    }
}

/// `ChromeBrowsingDataLifetimeManagerDelegate::Create()` for the platforms that
/// are not ChromeOS. `keep_alive` takes the keep-alive of each on-exit deletion.
pub fn create_default_delegate(
    keep_alive: Rc<dyn KeepAliveSource>,
) -> Box<dyn ChromeBrowsingDataLifetimeManagerDelegate> {
    Box::new(DefaultBrowsingDataLifetimeManagerDelegate { keep_alive })
}

/// `ChromeBrowsingDataLifetimeManagerDelegate::OnExitDeletionHandle`: an
/// opaque handle for one on-exit deletion, held until the deletion completes.
pub trait OnExitDeletionHandle {
    /// `IsHoldingKeepAlive`: true while a browser keep-alive is held for this
    /// deletion.
    fn is_holding_keep_alive(&self) -> bool;

    /// `OnCompleted`: called when the browsing data remover reports that the
    /// deletion is done.
    fn on_completed(&mut self);
}

/// `ChromeBrowsingDataLifetimeManagerDelegate`.
pub trait ChromeBrowsingDataLifetimeManagerDelegate {
    /// `OnClearBrowsingDataOnExitPolicyConfigured`: called when the on-exit
    /// policy list is non-empty, at profile load or when the policy changes.
    fn on_clear_browsing_data_on_exit_policy_configured(&mut self);

    /// `ShouldDeferOnExitDeletion`: true if the on-exit deletion waits for the
    /// next profile load. `keep_browser_alive` tells an on-exit deletion from
    /// a startup retry.
    fn should_defer_on_exit_deletion(&self, keep_browser_alive: bool) -> bool;

    /// `CreateOnExitDeletionHandle`: a handle for an on-exit deletion, or
    /// `None` when the platform needs neither a keep-alive nor completion
    /// tracking. When `keep_browser_alive` is true, the handle holds a
    /// keep-alive until it is dropped or released early for shutdown, and
    /// `on_keep_alive_released` runs before the keep-alive is destroyed.
    fn create_on_exit_deletion_handle(
        &mut self,
        keep_browser_alive: bool,
        on_keep_alive_released: Box<dyn FnOnce()>,
    ) -> Option<Box<dyn OnExitDeletionHandle>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct FakeHandle {
        completed: Rc<Cell<bool>>,
    }

    impl OnExitDeletionHandle for FakeHandle {
        fn is_holding_keep_alive(&self) -> bool {
            true
        }

        fn on_completed(&mut self) {
            self.completed.set(true);
        }
    }

    #[derive(Default)]
    struct FakeDelegate {
        configured: usize,
        completed: Rc<Cell<bool>>,
    }

    impl ChromeBrowsingDataLifetimeManagerDelegate for FakeDelegate {
        fn on_clear_browsing_data_on_exit_policy_configured(&mut self) {
            self.configured += 1;
        }

        fn should_defer_on_exit_deletion(&self, keep_browser_alive: bool) -> bool {
            !keep_browser_alive
        }

        fn create_on_exit_deletion_handle(
            &mut self,
            keep_browser_alive: bool,
            _on_keep_alive_released: Box<dyn FnOnce()>,
        ) -> Option<Box<dyn OnExitDeletionHandle>> {
            keep_browser_alive.then(|| {
                Box::new(FakeHandle {
                    completed: Rc::clone(&self.completed),
                }) as Box<dyn OnExitDeletionHandle>
            })
        }
    }

    #[test]
    fn handle_is_created_only_when_a_keep_alive_is_needed() {
        let mut delegate = FakeDelegate::default();
        delegate.on_clear_browsing_data_on_exit_policy_configured();
        assert_eq!(delegate.configured, 1);
        assert!(delegate.should_defer_on_exit_deletion(false));
        assert!(!delegate.should_defer_on_exit_deletion(true));

        assert!(delegate
            .create_on_exit_deletion_handle(false, Box::new(|| {}))
            .is_none());
        let mut handle = delegate
            .create_on_exit_deletion_handle(true, Box::new(|| {}))
            .expect("a keep-alive handle");
        assert!(handle.is_holding_keep_alive());
        handle.on_completed();
        assert!(delegate.completed.get());
    }

    /// Counts the keep-alives that are held, and checks their origin and restart
    /// option.
    struct CountingKeepAlive {
        held: Rc<Cell<u32>>,
    }

    struct CountedGuard {
        held: Rc<Cell<u32>>,
    }

    impl Drop for CountedGuard {
        fn drop(&mut self) {
            self.held.set(self.held.get() - 1);
        }
    }

    impl KeepAliveSource for CountingKeepAlive {
        fn acquire(
            &self,
            origin: KeepAliveOrigin,
            restart_option: KeepAliveRestartOption,
        ) -> Box<dyn Any> {
            assert_eq!(origin, KeepAliveOrigin::BrowsingDataLifetimeManager);
            assert_eq!(restart_option, KeepAliveRestartOption::Disabled);
            self.held.set(self.held.get() + 1);
            Box::new(CountedGuard {
                held: Rc::clone(&self.held),
            })
        }
    }

    #[test]
    fn default_delegate_keeps_the_browser_alive_only_for_a_keep_alive_deletion() {
        let held = Rc::new(Cell::new(0));
        let mut delegate = create_default_delegate(Rc::new(CountingKeepAlive {
            held: Rc::clone(&held),
        }));
        delegate.on_clear_browsing_data_on_exit_policy_configured();
        assert!(!delegate.should_defer_on_exit_deletion(true));
        assert!(!delegate.should_defer_on_exit_deletion(false));

        assert!(delegate
            .create_on_exit_deletion_handle(false, Box::new(|| {}))
            .is_none());
        assert_eq!(held.get(), 0);

        let handle = delegate
            .create_on_exit_deletion_handle(true, Box::new(|| {}))
            .expect("a keep-alive handle");
        assert!(handle.is_holding_keep_alive());
        assert_eq!(held.get(), 1);
        drop(handle);
        assert_eq!(held.get(), 0);
    }

    #[test]
    fn the_feature_is_disabled_by_default() {
        assert_eq!(
            DEFER_CLEAR_BROWSING_DATA_ON_EXIT_DURING_CHROMEOS_SHUTDOWN.name,
            "DeferClearBrowsingDataOnExitDuringChromeOSShutdown"
        );
        let features = chromium_base::feature::FeatureList::default();
        assert!(!features.is_enabled(&DEFER_CLEAR_BROWSING_DATA_ON_EXIT_DURING_CHROMEOS_SHUTDOWN));
    }
}
