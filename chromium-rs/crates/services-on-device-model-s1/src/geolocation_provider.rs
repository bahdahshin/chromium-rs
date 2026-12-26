// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/geolocation/geolocation_provider.h`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_mojom::services::device::public::mojom::geoposition::GeopositionResult;

/// `GeolocationProvider::LocationUpdateCallback`.
pub type LocationUpdateCallback = Rc<dyn Fn(&GeopositionResult)>;

/// `device::GeolocationProvider`: the process-wide source of positions. Its
/// singleton accessors are `get_instance` and `set_instance_for_testing`.
pub trait GeolocationProvider {
    /// Adds a callback that runs with each position update. `enable_high_accuracy`
    /// is a hint for this observer only. The observer may receive the best
    /// position from any active provider.
    fn add_location_update_callback(
        &self,
        callback: LocationUpdateCallback,
        enable_high_accuracy: bool,
    ) -> Subscription;

    /// The current cached position, if there is one.
    fn get_cached_position(&self) -> Option<GeopositionResult>;

    /// Overrides the current location for testing. `None` clears the override.
    /// While it is set, no updates come from the providers and the overridden
    /// position is sent to every client.
    fn override_location_for_testing(&self, result: Option<GeopositionResult>);
}

thread_local! {
    // `GeolocationProvider::instance_for_testing_`. It is per thread, and the
    // caller keeps the instance alive, so only a weak reference is kept.
    static INSTANCE_FOR_TESTING: RefCell<Option<Weak<dyn GeolocationProvider>>> =
        RefCell::new(None);
}

/// `GeolocationProvider::GetInstance()`. It returns the instance set by
/// `set_instance_for_testing` when there is one, and otherwise `fallback()`,
/// which gives the production provider (`GeolocationProviderImpl::GetInstance`,
/// in another slice).
pub fn get_instance(
    fallback: impl FnOnce() -> Rc<dyn GeolocationProvider>,
) -> Rc<dyn GeolocationProvider> {
    let instance = INSTANCE_FOR_TESTING.with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade));
    match instance {
        Some(instance) => instance,
        None => fallback(),
    }
}

/// `GeolocationProvider::SetInstanceForTesting()`. `None` clears the instance.
pub fn set_instance_for_testing(instance: Option<&Rc<dyn GeolocationProvider>>) {
    INSTANCE_FOR_TESTING.with(|slot| {
        *slot.borrow_mut() = instance.map(Rc::downgrade);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::CallbackList;
    use chromium_mojom::services::device::public::mojom::geoposition::GeopositionResult;

    struct Fake;

    impl GeolocationProvider for Fake {
        fn add_location_update_callback(
            &self,
            _callback: LocationUpdateCallback,
            _enable_high_accuracy: bool,
        ) -> Subscription {
            CallbackList::<GeopositionResult>::default().add(|_| {})
        }
        fn get_cached_position(&self) -> Option<GeopositionResult> {
            None
        }
        fn override_location_for_testing(&self, _result: Option<GeopositionResult>) {}
    }

    #[test]
    fn instance_for_testing_replaces_the_fallback_until_cleared() {
        let fake: Rc<dyn GeolocationProvider> = Rc::new(Fake);
        let fallback_calls = std::cell::Cell::new(0);
        let fallback = || {
            fallback_calls.set(fallback_calls.get() + 1);
            Rc::new(Fake) as Rc<dyn GeolocationProvider>
        };
        set_instance_for_testing(Some(&fake));
        let got = get_instance(fallback);
        assert!(Rc::ptr_eq(&got, &fake));
        assert_eq!(fallback_calls.get(), 0);
        set_instance_for_testing(None);
        let _other = get_instance(fallback);
        assert_eq!(fallback_calls.get(), 1);
    }
}
