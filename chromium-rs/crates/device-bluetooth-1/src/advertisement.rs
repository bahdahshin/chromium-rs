// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Mojo `bluetooth::Advertisement`, ported from `device/bluetooth/advertisement.{h,cc}`.
//!
//! The wrapper holds a platform advertisement and unregisters it when it is
//! dropped or when the client asks for it. The platform advertisement is the
//! [`BluetoothAdvertisement`] trait, which the platform implements.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::device::bluetooth::public::mojom::adapter::Advertisement as MojomAdvertisement;

/// The platform advertisement, `device::BluetoothAdvertisement`.
///
/// `unregister` runs exactly one of the two callbacks, later or during the call.
pub trait BluetoothAdvertisement {
    /// `device::BluetoothAdvertisement::ErrorCode`.
    type ErrorCode;

    /// Unregisters the advertisement. Runs `on_success` or `on_error`, once.
    fn unregister(&self, on_success: Box<dyn FnOnce()>, on_error: Box<dyn FnOnce(Self::ErrorCode)>);
}

/// The state that the callbacks of `unregister` reach through a weak pointer.
struct State<A> {
    /// `bluetooth_advertisement_`. It is `None` once the advertisement is unregistered.
    bluetooth_advertisement: RefCell<Option<Rc<A>>>,
}

/// `bluetooth::Advertisement`.
pub struct Advertisement<A: BluetoothAdvertisement + 'static> {
    state: Rc<State<A>>,
}

impl<A: BluetoothAdvertisement + 'static> Advertisement<A> {
    /// `Advertisement::Advertisement`.
    pub fn new(bluetooth_advertisement: Rc<A>) -> Self {
        Self {
            state: Rc::new(State {
                bluetooth_advertisement: RefCell::new(Some(bluetooth_advertisement)),
            }),
        }
    }

    /// `Advertisement::Unregister`. The callback runs when the platform has
    /// unregistered the advertisement, whether or not that succeeded. If the
    /// advertisement is already unregistered, the callback is dropped without running.
    pub fn unregister(&self, callback: Box<dyn FnOnce()>) {
        // Take a clone and end the borrow before the platform runs, since it may
        // call back into this object.
        let advertisement = self.state.bluetooth_advertisement.borrow().clone();
        let Some(advertisement) = advertisement else {
            return;
        };
        // SplitOnceCallback: exactly one of the two closures runs.
        let shared = Rc::new(RefCell::new(Some(callback)));
        let weak_success: Weak<State<A>> = Rc::downgrade(&self.state);
        let weak_error: Weak<State<A>> = Rc::downgrade(&self.state);
        let shared_success = Rc::clone(&shared);
        let shared_error = shared;
        advertisement.unregister(
            Box::new(move || {
                if let Some(state) = weak_success.upgrade() {
                    on_unregister(&state, shared_success.borrow_mut().take());
                }
            }),
            Box::new(move |_error_code: A::ErrorCode| {
                if let Some(state) = weak_error.upgrade() {
                    // The C++ logs the error code here. Logging is not ported.
                    on_unregister(&state, shared_error.borrow_mut().take());
                }
            }),
        );
    }

    /// `Advertisement::~Advertisement`. Unregisters with a callback that does nothing.
    fn unregister_on_drop(&self) {
        self.unregister(Box::new(|| {}));
    }
}

/// `Advertisement::OnUnregister` and `Advertisement::OnUnregisterError`. The
/// advertisement is released before the callback runs, and the release runs
/// outside the borrow.
fn on_unregister<A>(state: &State<A>, callback: Option<Box<dyn FnOnce()>>) {
    let released = state.bluetooth_advertisement.borrow_mut().take();
    drop(released);
    if let Some(callback) = callback {
        callback();
    }
}

impl<A: BluetoothAdvertisement + 'static> Drop for Advertisement<A> {
    /// `Advertisement::~Advertisement`.
    fn drop(&mut self) {
        self.unregister_on_drop();
    }
}

impl<A: BluetoothAdvertisement + 'static> MojomAdvertisement for Advertisement<A> {
    /// `Advertisement::Unregister`, the Mojo method.
    fn unregister(&self, callback: Box<dyn FnOnce()>) {
        Advertisement::unregister(self, callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A platform advertisement that records each unregister and answers with
    /// the outcome that the test chooses.
    struct FakeAdvertisement {
        unregister_calls: Cell<u32>,
        fail_with: Option<u32>,
    }

    impl BluetoothAdvertisement for FakeAdvertisement {
        type ErrorCode = u32;

        fn unregister(&self, on_success: Box<dyn FnOnce()>, on_error: Box<dyn FnOnce(u32)>) {
            self.unregister_calls.set(self.unregister_calls.get() + 1);
            match self.fail_with {
                Some(code) => on_error(code),
                None => on_success(),
            }
        }
    }

    fn fake(fail_with: Option<u32>) -> Rc<FakeAdvertisement> {
        Rc::new(FakeAdvertisement {
            unregister_calls: Cell::new(0),
            fail_with,
        })
    }

    /// `advertisement_unittest.cc`, `TestUnregister`.
    #[test]
    fn test_unregister() {
        let platform = fake(None);
        let advertisement = Advertisement::new(Rc::clone(&platform));
        assert_eq!(platform.unregister_calls.get(), 0);
        let ran = Rc::new(Cell::new(false));
        let ran_clone = Rc::clone(&ran);
        advertisement.unregister(Box::new(move || ran_clone.set(true)));
        assert!(ran.get());
        assert_eq!(platform.unregister_calls.get(), 1);
        assert!(advertisement
            .state
            .bluetooth_advertisement
            .borrow()
            .is_none());
    }

    #[test]
    fn unregister_error_still_runs_the_callback() {
        // Advertisement::OnUnregisterError resets the advertisement and runs the callback.
        let platform = fake(Some(7));
        let advertisement = Advertisement::new(Rc::clone(&platform));
        let ran = Rc::new(Cell::new(false));
        let ran_clone = Rc::clone(&ran);
        advertisement.unregister(Box::new(move || ran_clone.set(true)));
        assert!(ran.get());
        assert!(advertisement
            .state
            .bluetooth_advertisement
            .borrow()
            .is_none());
    }

    #[test]
    fn second_unregister_does_nothing() {
        // Advertisement::Unregister returns early when the advertisement is gone.
        let platform = fake(None);
        let advertisement = Advertisement::new(Rc::clone(&platform));
        advertisement.unregister(Box::new(|| {}));
        let ran = Rc::new(Cell::new(false));
        let ran_clone = Rc::clone(&ran);
        advertisement.unregister(Box::new(move || ran_clone.set(true)));
        assert!(!ran.get());
        assert_eq!(platform.unregister_calls.get(), 1);
    }

    /// `advertisement_unittest.cc`, `TestOnDestroyCallsUnregister`.
    #[test]
    fn test_on_destroy_calls_unregister() {
        let platform = fake(None);
        let advertisement = Advertisement::new(Rc::clone(&platform));
        assert_eq!(platform.unregister_calls.get(), 0);
        drop(advertisement);
        assert_eq!(platform.unregister_calls.get(), 1);
    }

    #[test]
    fn dropping_after_an_error_unregisters_nothing_more() {
        let platform = fake(Some(3));
        {
            let advertisement = Advertisement::new(Rc::clone(&platform));
            advertisement.unregister(Box::new(|| {}));
        }
        assert_eq!(platform.unregister_calls.get(), 1);
    }

    #[test]
    fn mojo_unregister_forwards() {
        let platform = fake(None);
        let advertisement = Advertisement::new(Rc::clone(&platform));
        let ran = Rc::new(Cell::new(false));
        let ran_clone = Rc::clone(&ran);
        MojomAdvertisement::unregister(&advertisement, Box::new(move || ran_clone.set(true)));
        assert!(ran.get());
    }
}
