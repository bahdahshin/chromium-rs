// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/quick_answers/public/cpp/controller/
//! quick_answers_controller.h` and `.cc`.
//!
//! The client and delegate interfaces (`quick_answers::QuickAnswersClient`,
//! `QuickAnswersDelegate`) and the exit point enum
//! (`quick_answers::QuickAnswersExitPoint`) are declared in
//! `quick_answers_client.h` and `quick_answers_model.h`, which no crate ports.
//! This module takes what it calls as traits and an associated type. Only the
//! interface of the controller is ported here.
//!
//! The C++ constructor stores `this` in a process-wide pointer and the
//! destructor clears it. Here the implementer creates the controller as an
//! `Rc`, and a [`QuickAnswersControllerRegistration`] makes it the instance
//! that [`get`] returns. The registration holds a `Weak`, so it does not keep
//! the controller alive.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The client of the Quick Answers feature. The controller only stores it and
/// hands it out.
pub trait QuickAnswersClient {}

/// The delegate of the Quick Answers feature. The controller only hands it out.
pub trait QuickAnswersDelegate {}

/// `QuickAnswersVisibility`: the state of the Quick Answers UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum QuickAnswersVisibility {
    /// Quick Answers UI is hidden and the previous session has finished.
    Closed = 0,
    /// Quick Answers session is initializing and the UI will be shown when the
    /// context is ready.
    Pending = 1,
    /// Quick Answers UI is visible.
    QuickAnswersVisible = 2,
    /// User Consent UI is visible.
    UserConsentVisible = 3,
}

/// `QuickAnswersController`: manages the Quick Answers UI, the Quick Answers
/// requests and the high-level UI handling such as creation and dismissal.
///
/// The methods take `&self`: an implementation keeps its state in cells.
pub trait QuickAnswersController: Any {
    /// `quick_answers::QuickAnswersExitPoint`: the exit point of a view.
    type ExitPoint: Copy;

    /// Passes in a client instance for the controller to use.
    fn set_client(&self, client: Rc<dyn QuickAnswersClient>);

    fn get_client(&self) -> Option<Rc<dyn QuickAnswersClient>>;

    /// Dismisses the specific Quick Answers, user-consent, or rich-answers view
    /// currently shown. `exit_point` is the exit point of the view.
    fn dismiss_quick_answers(&self, exit_point: Self::ExitPoint);

    fn get_quick_answers_delegate(&self) -> Option<Rc<dyn QuickAnswersDelegate>>;

    fn get_quick_answers_visibility(&self) -> QuickAnswersVisibility;

    fn set_visibility(&self, visibility: QuickAnswersVisibility);
}

thread_local! {
    /// `g_instance` of the C++ file. Holds the controller as `Any` so that
    /// [`get`] can return the concrete type.
    static INSTANCE: RefCell<Option<Weak<dyn Any>>> = const { RefCell::new(None) };
}

/// `QuickAnswersController::Get()`: the current controller of type `C`, if one
/// is registered and alive.
pub fn get<C: QuickAnswersController>() -> Option<Rc<C>> {
    let current = INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))?;
    current.downcast::<C>().ok()
}

/// Makes a controller the instance that [`get`] returns, as the C++
/// constructor does. Dropping the guard ends it, as the C++ destructor does.
pub struct QuickAnswersControllerRegistration {
    controller: Weak<dyn Any>,
}

impl QuickAnswersControllerRegistration {
    /// Registers `controller`. A controller is registered at most once.
    pub fn new<C: QuickAnswersController>(controller: &Rc<C>) -> Self {
        let weak: Weak<dyn Any> = Rc::downgrade(controller) as Weak<dyn Any>;
        INSTANCE.with(|instance| {
            debug_assert!(
                instance.borrow().is_none(),
                "a controller is already registered"
            );
            *instance.borrow_mut() = Some(weak.clone());
        });
        Self { controller: weak }
    }
}

impl Drop for QuickAnswersControllerRegistration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let is_this = instance
                .borrow()
                .as_ref()
                .is_some_and(|current| Weak::ptr_eq(current, &self.controller));
            debug_assert!(is_this, "the registered controller is not this one");
            *instance.borrow_mut() = None;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeClient;
    impl QuickAnswersClient for FakeClient {}

    struct FakeDelegate;
    impl QuickAnswersDelegate for FakeDelegate {}

    /// Records the exit points and the visibility it gets.
    struct FakeController {
        client: RefCell<Option<Rc<dyn QuickAnswersClient>>>,
        visibility: std::cell::Cell<QuickAnswersVisibility>,
        dismissed: RefCell<Vec<u8>>,
    }

    impl FakeController {
        fn new() -> Self {
            Self {
                client: RefCell::new(None),
                visibility: std::cell::Cell::new(QuickAnswersVisibility::Closed),
                dismissed: RefCell::new(Vec::new()),
            }
        }
    }

    impl QuickAnswersController for FakeController {
        type ExitPoint = u8;

        fn set_client(&self, client: Rc<dyn QuickAnswersClient>) {
            *self.client.borrow_mut() = Some(client);
        }
        fn get_client(&self) -> Option<Rc<dyn QuickAnswersClient>> {
            self.client.borrow().clone()
        }
        fn dismiss_quick_answers(&self, exit_point: u8) {
            self.dismissed.borrow_mut().push(exit_point);
        }
        fn get_quick_answers_delegate(&self) -> Option<Rc<dyn QuickAnswersDelegate>> {
            Some(Rc::new(FakeDelegate))
        }
        fn get_quick_answers_visibility(&self) -> QuickAnswersVisibility {
            self.visibility.get()
        }
        fn set_visibility(&self, visibility: QuickAnswersVisibility) {
            self.visibility.set(visibility);
        }
    }

    #[test]
    fn visibility_values_are_stable() {
        assert_eq!(QuickAnswersVisibility::Closed as i32, 0);
        assert_eq!(QuickAnswersVisibility::Pending as i32, 1);
        assert_eq!(QuickAnswersVisibility::QuickAnswersVisible as i32, 2);
        assert_eq!(QuickAnswersVisibility::UserConsentVisible as i32, 3);
    }

    #[test]
    fn get_returns_the_registered_controller_until_it_is_dropped() {
        assert!(get::<FakeController>().is_none());
        let controller = Rc::new(FakeController::new());
        {
            let _registration = QuickAnswersControllerRegistration::new(&controller);
            let found = get::<FakeController>().expect("registered");
            assert!(Rc::ptr_eq(&found, &controller));
        }
        assert!(get::<FakeController>().is_none());
    }

    #[test]
    fn get_does_not_keep_the_controller_alive() {
        let controller = Rc::new(FakeController::new());
        let _registration = QuickAnswersControllerRegistration::new(&controller);
        drop(controller);
        assert!(get::<FakeController>().is_none());
    }

    #[test]
    fn controller_passes_client_visibility_and_dismissals_through() {
        let controller = FakeController::new();
        assert!(controller.get_client().is_none());
        controller.set_client(Rc::new(FakeClient));
        assert!(controller.get_client().is_some());
        controller.set_visibility(QuickAnswersVisibility::Pending);
        assert_eq!(
            controller.get_quick_answers_visibility(),
            QuickAnswersVisibility::Pending
        );
        controller.dismiss_quick_answers(7);
        assert_eq!(*controller.dismissed.borrow(), vec![7]);
        assert!(controller.get_quick_answers_delegate().is_some());
    }
}
