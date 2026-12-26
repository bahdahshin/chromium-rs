// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/optimization_guide/core/filters/optimization_hints_component_update_listener.h`
//! and `optimization_hints_component_update_listener.cc`.
//!
//! The C++ `NoDestructor` singleton is a thread-local here. Its functions are
//! free functions that use this thread's state. Observers are held as
//! `Rc<RefCell<dyn OptimizationHintsComponentObserver>>`.
//!
//! The C++ `ObserverList` is not reentrant: observers may be added or removed
//! while they are notified. Here the notification runs over a snapshot of the
//! observers. An observer that is removed before its turn is skipped, and one
//! added during a notification is not notified in that notification, as with
//! the C++ list.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use components_optimization_guide_s1::hints_component_info::HintsComponentInfo;

use crate::optimization_hints_component_observer::OptimizationHintsComponentObserver;

/// The shared handle of an observer.
pub type ObserverHandle = Rc<RefCell<dyn OptimizationHintsComponentObserver>>;

/// The histogram that records the major version of each hints component.
pub const MAJOR_VERSION_HISTOGRAM: &str =
    "OptimizationGuide.OptimizationHintsComponent.MajorVersion2";

#[derive(Default)]
struct ListenerState {
    /// Observers that receive notifications, in the order they were added.
    observers: Vec<ObserverHandle>,
    /// The current HintsComponentInfo. This is unset until the first call of
    /// `maybe_update_hints_component`.
    hints_component_info: Option<HintsComponentInfo>,
}

thread_local! {
    static STATE: RefCell<ListenerState> = RefCell::new(ListenerState::default());
}

fn is_registered(observer: &ObserverHandle) -> bool {
    STATE.with(|state| {
        state
            .borrow()
            .observers
            .iter()
            .any(|registered| Rc::ptr_eq(registered, observer))
    })
}

/// `AddObserver`: adds `observer`, and synchronously dispatches the current
/// HintsComponentInfo to it if one is already available.
pub fn add_observer(observer: ObserverHandle) {
    let current = STATE.with(|state| {
        let mut state = state.borrow_mut();
        if !state
            .observers
            .iter()
            .any(|registered| Rc::ptr_eq(registered, &observer))
        {
            state.observers.push(Rc::clone(&observer));
        }
        state.hints_component_info.clone()
    });
    if let Some(info) = current {
        observer.borrow_mut().on_hints_component_available(&info);
    }
}

/// `RemoveObserver`: removes `observer`. Removing an observer that is not
/// registered does nothing.
pub fn remove_observer(observer: &ObserverHandle) {
    STATE.with(|state| {
        state
            .borrow_mut()
            .observers
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    });
}

/// `MaybeUpdateHintsComponent`: if the version in `info` is greater than the
/// version of the current component, makes `info` the current component and
/// dispatches it to all observers. Otherwise does nothing.
///
/// The major version of `info` is recorded in `histograms` each time, even when
/// the component is not newer.
pub fn maybe_update_hints_component(info: &HintsComponentInfo, histograms: &Histograms) {
    debug_assert!(info.version.is_valid());
    debug_assert!(!info.path.as_os_str().is_empty());

    let major_version = info.version.components().first().copied().unwrap_or(0);
    histograms.record(MAJOR_VERSION_HISTOGRAM, i64::from(major_version));

    // Do not update the component if the version is not newer. This differs
    // from the check in ComponentInstaller::InstallHelper(), because it rejects
    // equal versions, where InstallHelper() accepts them.
    let (new_info, observers) = STATE.with(|state| {
        let mut state = state.borrow_mut();
        if let Some(current) = &state.hints_component_info {
            if current.version.compare(&info.version) != Ordering::Less {
                return (None, Vec::new());
            }
        }
        let new_info = HintsComponentInfo::new(info.version.clone(), info.path.clone());
        state.hints_component_info = Some(new_info.clone());
        (Some(new_info), state.observers.clone())
    });

    let Some(new_info) = new_info else {
        return;
    };
    for observer in &observers {
        if is_registered(observer) {
            observer
                .borrow_mut()
                .on_hints_component_available(&new_info);
        }
    }
}

/// `hints_component_info()`: the current HintsComponentInfo, if one is
/// available.
pub fn hints_component_info() -> Option<HintsComponentInfo> {
    STATE.with(|state| state.borrow().hints_component_info.clone())
}

/// `ResetStateForTesting`: forgets the current HintsComponentInfo.
pub fn reset_state_for_testing() {
    STATE.with(|state| state.borrow_mut().hints_component_info = None);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use components_update_client_s1::version::Version;

    use super::*;

    #[derive(Default)]
    struct TestObserver {
        notification_count: i32,
        version: Option<Version>,
        path: Option<PathBuf>,
    }

    impl OptimizationHintsComponentObserver for TestObserver {
        fn on_hints_component_available(&mut self, info: &HintsComponentInfo) {
            self.notification_count += 1;
            self.version = Some(info.version.clone());
            self.path = Some(info.path.clone());
        }
    }

    fn observer() -> (Rc<RefCell<TestObserver>>, ObserverHandle) {
        let observer = Rc::new(RefCell::new(TestObserver::default()));
        let handle: ObserverHandle = observer.clone();
        (observer, handle)
    }

    fn info(version: &str, file: &str) -> HintsComponentInfo {
        HintsComponentInfo::new(
            Version::parse(version),
            PathBuf::from("/tmp/hints").join(file),
        )
    }

    fn major_samples(histograms: &Histograms) -> Vec<i64> {
        histograms.samples(MAJOR_VERSION_HISTOGRAM)
    }

    fn setup() -> Histograms {
        reset_state_for_testing();
        Histograms::default()
    }

    #[test]
    fn process_hints_issues_notification() {
        let histograms = setup();
        let (observer, handle) = observer();
        add_observer(handle);
        let component_info = info("1.0.0.0", "somefile1.pb");
        maybe_update_hints_component(&component_info, &histograms);
        assert_eq!(1, observer.borrow().notification_count);
        assert_eq!(
            Some(component_info.version.clone()),
            observer.borrow().version
        );
        assert_eq!(Some(component_info.path.clone()), observer.borrow().path);
        assert_eq!(vec![1], major_samples(&histograms));
    }

    #[test]
    fn process_hints_new_version_processed() {
        let histograms = setup();
        let (observer, handle) = observer();
        add_observer(handle);
        let info_1 = info("1.0.0.0", "somefile1.pb");
        let info_2 = info("2.0.0.0", "somefile2.pb");
        maybe_update_hints_component(&info_1, &histograms);
        maybe_update_hints_component(&info_2, &histograms);
        assert_eq!(2, observer.borrow().notification_count);
        assert_eq!(Some(info_2.version.clone()), observer.borrow().version);
        assert_eq!(Some(info_2.path.clone()), observer.borrow().path);
        // The histogram is recorded each time the component is loaded.
        assert_eq!(vec![1, 2], major_samples(&histograms));
    }

    #[test]
    fn process_hints_past_version_ignored() {
        let histograms = setup();
        let (observer, handle) = observer();
        add_observer(handle);
        let info_1 = info("2.0.0.0", "somefile1.pb");
        let info_2 = info("1.0.0.0", "somefile2.pb");
        maybe_update_hints_component(&info_1, &histograms);
        maybe_update_hints_component(&info_2, &histograms);
        assert_eq!(1, observer.borrow().notification_count);
        assert_eq!(Some(info_1.version.clone()), observer.borrow().version);
        assert_eq!(Some(info_1.path.clone()), observer.borrow().path);
        assert_eq!(vec![2, 1], major_samples(&histograms));
    }

    #[test]
    fn process_hints_same_version_ignored() {
        let histograms = setup();
        let (observer, handle) = observer();
        add_observer(handle);
        let info_1 = info("2.0.0.0", "somefile1.pb");
        let info_2 = info("2.0.0.0", "somefile2.pb");
        maybe_update_hints_component(&info_1, &histograms);
        maybe_update_hints_component(&info_2, &histograms);
        assert_eq!(1, observer.borrow().notification_count);
        assert_eq!(Some(info_1.version.clone()), observer.borrow().version);
        assert_eq!(Some(info_1.path.clone()), observer.borrow().path);
        assert_eq!(vec![2, 2], major_samples(&histograms));
    }

    #[test]
    fn unregistered_observer_does_not_receive_notification() {
        let histograms = setup();
        let (observer, handle) = observer();
        // Add and remove the observer to ensure it is properly unregistered.
        add_observer(Rc::clone(&handle));
        remove_observer(&handle);
        maybe_update_hints_component(&info("1.0.0.0", "somefile1.pb"), &histograms);
        assert_eq!(0, observer.borrow().notification_count);
        // The histogram is still recorded, as the component updater storage has
        // it.
        assert_eq!(vec![1], major_samples(&histograms));
    }

    #[test]
    fn registered_observer_receives_notification_for_current_component() {
        let histograms = setup();
        let component_info = info("172", "somefile1.pb");
        maybe_update_hints_component(&component_info, &histograms);
        let (observer, handle) = observer();
        add_observer(handle);
        assert_eq!(1, observer.borrow().notification_count);
        assert_eq!(
            Some(component_info.version.clone()),
            observer.borrow().version
        );
        assert_eq!(Some(component_info.path.clone()), observer.borrow().path);
        assert_eq!(vec![172], major_samples(&histograms));
    }
}
