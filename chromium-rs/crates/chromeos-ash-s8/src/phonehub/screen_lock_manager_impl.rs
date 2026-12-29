// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/screen_lock_manager_impl.h` and
//! `.cc`.

use chromeos_ash_s5::phonehub::pref_names;
use chromium_base::observers::ObserverList;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

use super::screen_lock_manager::{LockStatus, Observer, ScreenLockManager};

/// A [`ScreenLockManager`] that keeps the last known value in the user's prefs.
///
/// The prefs service is borrowed, as the raw pointer in C++ is not owned.
pub struct ScreenLockManagerImpl<'a> {
    pref_service: &'a PrefService,
    observers: ObserverList<dyn Observer>,
}

impl<'a> ScreenLockManagerImpl<'a> {
    /// Registers the screen lock pref with its default, [`LockStatus::Unknown`].
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_integer_pref(
            pref_names::SCREEN_LOCK_STATUS,
            LockStatus::Unknown as i32,
            NO_REGISTRATION_FLAGS,
        );
    }

    /// The constructor.
    pub fn new(pref_service: &'a PrefService) -> Self {
        Self {
            pref_service,
            observers: ObserverList::default(),
        }
    }
}

impl ScreenLockManager for ScreenLockManagerImpl<'_> {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    /// A stored value that is not a [`LockStatus`] is read as
    /// [`LockStatus::Unknown`]. The C++ cast gives a value outside the enum,
    /// which has no name in Rust.
    fn get_lock_status(&self) -> LockStatus {
        match self
            .pref_service
            .get_integer(pref_names::SCREEN_LOCK_STATUS)
        {
            1 => LockStatus::LockedOff,
            2 => LockStatus::LockedOn,
            _ => LockStatus::Unknown,
        }
    }

    fn set_lock_status_internal(&self, lock_status: LockStatus) {
        self.pref_service
            .set_integer(pref_names::SCREEN_LOCK_STATUS, lock_status as i32);
        self.notify_screen_lock_changed();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::*;

    #[derive(Default)]
    struct FakeObserver {
        num_calls: Cell<usize>,
    }

    impl Observer for FakeObserver {
        fn on_screen_lock_changed(&self) {
            self.num_calls.set(self.num_calls.get() + 1);
        }
    }

    /// A prefs service that keeps its user prefs in a file that is never written
    /// to. The test does not read the file, and the prefs are set in memory.
    fn make_prefs_service(path: &std::path::Path) -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        // The same default as `ScreenLockManagerImpl::register_prefs`.
        registry.register_preference(
            pref_names::SCREEN_LOCK_STATUS,
            Value::Int(LockStatus::Unknown as i32),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs_file(path.to_path_buf(), TaskQueue::default());
        factory.create(registry)
    }

    /// Removes the prefs file when the test ends, even when it fails.
    struct RemoveFileOnDrop(std::path::PathBuf);

    impl Drop for RemoveFileOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn screen_lock_state_changed() {
        // The prefs service is backed by a file, since the C++ test uses an in-memory
        // service. The file is removed when the test ends.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "screen_lock_manager_impl_test_{}.json",
            std::process::id()
        ));
        // Declared before the service, so that it is dropped after the service has
        // written its file.
        let _cleanup = RemoveFileOnDrop(path.clone());
        let service = make_prefs_service(&path);
        let fake_observer = Rc::new(FakeObserver::default());
        let observer: Rc<dyn Observer> = fake_observer.clone();
        let manager = ScreenLockManagerImpl::new(&service);
        manager.add_observer(&observer);

        // Initialize: the pref holds Unknown.
        service.set_integer(pref_names::SCREEN_LOCK_STATUS, LockStatus::Unknown as i32);
        verify_screen_lock_state(&service, &manager, LockStatus::Unknown);

        // Simulate a response from the phone.
        manager.set_lock_status_internal(LockStatus::LockedOn);
        verify_screen_lock_state(&service, &manager, LockStatus::LockedOn);
        assert_eq!(1, fake_observer.num_calls.get());

        manager.set_lock_status_internal(LockStatus::LockedOff);
        verify_screen_lock_state(&service, &manager, LockStatus::LockedOff);
        assert_eq!(2, fake_observer.num_calls.get());

        manager.remove_observer(&observer);
    }

    fn verify_screen_lock_state(
        service: &PrefService,
        manager: &ScreenLockManagerImpl<'_>,
        expected_status: LockStatus,
    ) {
        assert_eq!(
            expected_status as i32,
            service.get_integer(pref_names::SCREEN_LOCK_STATUS)
        );
        assert_eq!(expected_status, manager.get_lock_status());
    }
}
