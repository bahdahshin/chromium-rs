// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/output_volume_monitor.{h,cc}`.
//!
//! The platform monitors are not in this crate. The Linux path is the one of
//! `output_volume_monitor_null.cc`, which returns no monitor, so `create`
//! returns `None` unless a test factory is installed.

use std::cell::RefCell;
use std::rc::Rc;

/// `ttc::OutputVolumeState`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OutputVolumeState {
    pub muted: bool,
    /// From 0 (silent) to 1 (loudest). `None` if the device has no volume
    /// control.
    pub level: Option<f32>,
}

/// `OutputVolumeMonitor::StateChangedCallback`.
pub type StateChangedCallback = Rc<dyn Fn(&OutputVolumeState)>;

/// `OutputVolumeMonitor::Factory`.
pub type Factory = Rc<dyn Fn(StateChangedCallback) -> Box<dyn OutputVolumeMonitor>>;

thread_local! {
    /// `GetFactoryForTesting()`. The factory is an `Rc`, so it is per thread.
    static FACTORY_FOR_TESTING: RefCell<Option<Factory>> = const { RefCell::new(None) };
}

/// `OutputVolumeMonitor::ScopedFactoryForTesting`. Makes `create` use
/// `factory` while this object lives. The previous factory comes back when
/// it is dropped, as `base::AutoReset` does.
pub struct ScopedFactoryForTesting {
    previous: Option<Factory>,
}

impl ScopedFactoryForTesting {
    pub fn new(factory: Factory) -> Self {
        let previous = FACTORY_FOR_TESTING.with(|slot| slot.replace(Some(factory)));
        Self { previous }
    }
}

impl Drop for ScopedFactoryForTesting {
    fn drop(&mut self) {
        let previous = self.previous.take();
        FACTORY_FOR_TESTING.with(|slot| {
            // Replace without holding the borrow while the old value drops.
            let old = slot.replace(previous);
            drop(old);
        });
    }
}

/// `ttc::OutputVolumeMonitor`.
pub trait OutputVolumeMonitor {
    /// `GetState()`: the current state, or `None` if it isn't known yet.
    fn get_state(&self) -> Option<OutputVolumeState>;
}

/// `OutputVolumeMonitor::Create()`. Returns `None` where TTC can't read the
/// output volume.
pub fn create(callback: StateChangedCallback) -> Option<Box<dyn OutputVolumeMonitor>> {
    let factory = FACTORY_FOR_TESTING.with(|slot| slot.borrow().clone());
    match factory {
        Some(factory) => Some(factory(callback)),
        None => create_for_platform(callback),
    }
}

/// `OutputVolumeMonitor::CreateForPlatform()` on Linux: there is no platform
/// monitor, as in `output_volume_monitor_null.cc`.
fn create_for_platform(_callback: StateChangedCallback) -> Option<Box<dyn OutputVolumeMonitor>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct FakeOutputVolumeMonitor;

    impl OutputVolumeMonitor for FakeOutputVolumeMonitor {
        fn get_state(&self) -> Option<OutputVolumeState> {
            Some(OutputVolumeState {
                muted: true,
                level: Some(0.5),
            })
        }
    }

    #[test]
    fn factory_for_testing_replaces_platform_monitor() {
        let fake_calls = Rc::new(Cell::new(0));
        {
            let calls = Rc::clone(&fake_calls);
            let _factory = ScopedFactoryForTesting::new(Rc::new(move |_callback| {
                calls.set(calls.get() + 1);
                Box::new(FakeOutputVolumeMonitor) as Box<dyn OutputVolumeMonitor>
            }));
            let monitor = create(Rc::new(|_state| {}));
            let Some(monitor) = monitor else {
                panic!("the test factory must return a monitor");
            };
            assert_eq!(fake_calls.get(), 1);
            assert_eq!(
                monitor.get_state(),
                Some(OutputVolumeState {
                    muted: true,
                    level: Some(0.5),
                })
            );
        }
        // Without the factory, `create` falls back to the platform, which has
        // no monitor here, and it does not call the expired test factory.
        assert!(create(Rc::new(|_state| {})).is_none());
        assert_eq!(fake_calls.get(), 1);
    }

    #[test]
    fn platform_monitor_reports_valid_levels_when_present() {
        let reported: Rc<RefCell<Option<OutputVolumeState>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&reported);
        let monitor = create(Rc::new(move |state: &OutputVolumeState| {
            *sink.borrow_mut() = Some(*state);
        }));
        let Some(monitor) = monitor else {
            // No platform monitor on this platform.
            return;
        };
        let state = (*reported.borrow()).or_else(|| monitor.get_state());
        if let Some(level) = state.and_then(|state| state.level) {
            assert!((0.0..=1.0).contains(&level));
        }
    }

    #[test]
    fn scoped_factories_restore_the_previous_one() {
        let outer = ScopedFactoryForTesting::new(Rc::new(|_callback| {
            Box::new(FakeOutputVolumeMonitor) as Box<dyn OutputVolumeMonitor>
        }));
        {
            let _inner = ScopedFactoryForTesting::new(Rc::new(|_callback| {
                Box::new(FakeOutputVolumeMonitor) as Box<dyn OutputVolumeMonitor>
            }));
        }
        assert!(create(Rc::new(|_state| {})).is_some());
        drop(outer);
        assert!(create(Rc::new(|_state| {})).is_none());
    }
}
