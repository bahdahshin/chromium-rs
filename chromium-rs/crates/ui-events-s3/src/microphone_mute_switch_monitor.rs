// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/devices/microphone_mute_switch_monitor.h` and `.cc`: tracks the
//! state of the microphone mute switch.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `MicrophoneMuteSwitchMonitor::Observer`.
pub trait Observer {
    /// Called when the microphone mute switch value changes.
    fn on_microphone_mute_switch_value_changed(&self, muted: bool);
}

thread_local! {
    // The singleton lives as long as the thread, like a `base::NoDestructor`.
    static INSTANCE: &'static MicrophoneMuteSwitchMonitor =
        Box::leak(Box::new(MicrophoneMuteSwitchMonitor::new()));
}

/// Monitors the state of the microphone mute switch device. The state is set
/// from the SW_MUTE_DEVICE event of the input device of the switch.
pub struct MicrophoneMuteSwitchMonitor {
    /// Whether the microphone mute switch was toggled to on, in which case the
    /// internal microphone is muted.
    microphone_mute_switch_on: Cell<bool>,
    observers: ObserverList<dyn Observer>,
}

impl MicrophoneMuteSwitchMonitor {
    /// `MicrophoneMuteSwitchMonitor()`. The switch is off at first.
    pub fn new() -> Self {
        Self {
            microphone_mute_switch_on: Cell::new(false),
            observers: ObserverList::default(),
        }
    }

    /// `MicrophoneMuteSwitchMonitor::Get()`: the singleton of this thread.
    pub fn get() -> &'static MicrophoneMuteSwitchMonitor {
        INSTANCE.with(|monitor| *monitor)
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `microphone_mute_switch_on()`.
    pub fn microphone_mute_switch_on(&self) -> bool {
        self.microphone_mute_switch_on.get()
    }

    /// Updates the value of the switch. Observers are told only of a change.
    pub fn set_microphone_mute_switch_value(&self, switch_on: bool) {
        if self.microphone_mute_switch_on.get() == switch_on {
            return;
        }
        self.microphone_mute_switch_on.set(switch_on);
        self.observers.notify(|observer| {
            observer.on_microphone_mute_switch_value_changed(switch_on);
        });
    }
}

impl Default for MicrophoneMuteSwitchMonitor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Recorder(RefCell<Vec<bool>>);

    impl Observer for Recorder {
        fn on_microphone_mute_switch_value_changed(&self, muted: bool) {
            self.0.borrow_mut().push(muted);
        }
    }

    #[test]
    fn notifies_only_on_change() {
        let monitor = MicrophoneMuteSwitchMonitor::new();
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn Observer> = recorder.clone();
        monitor.add_observer(&observer);
        assert!(!monitor.microphone_mute_switch_on());

        monitor.set_microphone_mute_switch_value(true);
        monitor.set_microphone_mute_switch_value(true);
        monitor.set_microphone_mute_switch_value(false);

        assert_eq!(*recorder.0.borrow(), vec![true, false]);
        assert!(!monitor.microphone_mute_switch_on());
        monitor.remove_observer(&observer);
    }

    #[test]
    fn singleton_is_shared_on_a_thread() {
        let first = MicrophoneMuteSwitchMonitor::get();
        let second = MicrophoneMuteSwitchMonitor::get();
        assert!(std::ptr::eq(first, second));
    }
}
