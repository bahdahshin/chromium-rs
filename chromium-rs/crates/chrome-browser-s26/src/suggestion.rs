// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/selection/suggestion.{h,cc}`.
//!
//! The mojom types `selection.mojom.Action` and `Handoff` are written here,
//! since their generated module is not in `chromium-mojom`. Mojo associated
//! endpoints are not in `chromium-mojom` either: an associated endpoint is a
//! typed pipe receiver with its interface name, which is checked when it is
//! claimed, as `As<Interface>()` checks it.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_proto::components::optimization_guide::proto::features::smart_selection_suggestions::SmartSelectionToolId;

/// `selection::mojom::InlineFulfillment`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InlineFulfillment {
    /// The WebUI resource to load, after the user interacts with the suggestion.
    pub resource_name: String,
}

/// `selection::mojom::Handoff`: an empty struct.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handoff;

/// `selection::mojom::Action`: a union.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    InlineFulfillment(InlineFulfillment),
    Handoff(Handoff),
}

/// `selection::mojom::ActionPtr`: a nullable union.
pub type ActionPtr = Option<Action>;

/// A mojom interface with its name, `Interface::Name_`.
pub trait MojomInterface: 'static {
    /// The fully qualified name of the interface.
    const NAME: &'static str;
}

/// `mojo::PendingAssociatedReceiver<Interface>`: the receiving end of an
/// associated endpoint, typed by its interface.
pub struct PendingAssociatedReceiver<T: ?Sized + 'static> {
    receiver: PendingReceiver<T>,
}

impl<T: ?Sized + 'static> PendingAssociatedReceiver<T> {
    /// Wraps the receiving end of a pipe.
    pub fn new(receiver: PendingReceiver<T>) -> Self {
        PendingAssociatedReceiver { receiver }
    }

    /// Binds the receiver to `target`.
    pub fn bind(self, target: Rc<T>) -> Receiver<T> {
        self.receiver.bind(target)
    }
}

/// `mojo::GenericPendingAssociatedReceiver`: an associated endpoint of any
/// interface. It keeps the interface name and the typed receiver.
#[derive(Default)]
pub struct GenericPendingAssociatedReceiver {
    endpoint: Option<(&'static str, Box<dyn Any>)>,
}

impl GenericPendingAssociatedReceiver {
    /// Makes an endpoint of `Interface` from a typed receiver.
    pub fn new<Interface: ?Sized + MojomInterface>(
        receiver: PendingAssociatedReceiver<Interface>,
    ) -> GenericPendingAssociatedReceiver {
        GenericPendingAssociatedReceiver {
            endpoint: Some((Interface::NAME, Box::new(receiver))),
        }
    }

    /// `is_valid()`: true if the endpoint holds a receiver.
    pub fn is_valid(&self) -> bool {
        self.endpoint.is_some()
    }

    /// `As<Interface>()`: the typed receiver, or `None` if the endpoint is empty
    /// or is for another interface.
    pub fn as_typed<Interface: ?Sized + MojomInterface>(
        self,
    ) -> Option<PendingAssociatedReceiver<Interface>> {
        let (name, receiver) = self.endpoint?;
        if name != Interface::NAME {
            return None;
        }
        receiver
            .downcast::<PendingAssociatedReceiver<Interface>>()
            .ok()
            .map(|receiver| *receiver)
    }
}

/// The binder of a suggestion: takes the endpoint of the interface that
/// `SetInterface` registered.
type Binder = Box<dyn Fn(GenericPendingAssociatedReceiver)>;

/// The state that every suggestion holds: the registered binder and the name of
/// its interface.
#[derive(Default)]
pub struct SuggestionBase {
    /// `binder_`: `None` if nothing is registered.
    binder: Option<Binder>,
    /// `interface_name_`: empty if nothing is registered.
    interface_name: &'static str,
}

impl SuggestionBase {
    /// `interface_name()`.
    pub fn interface_name(&self) -> &'static str {
        self.interface_name
    }

    /// `SetInterface<Interface>(binder)`: registers the binder that receives the
    /// endpoint supplied when this suggestion is executed.
    ///
    /// # Panics
    ///
    /// Panics if a binder is already registered, as the CHECK does.
    pub fn set_interface<Interface: ?Sized + MojomInterface>(
        &mut self,
        binder: impl Fn(PendingAssociatedReceiver<Interface>) + 'static,
    ) {
        assert!(self.binder.is_none(), "CHECK failed: !binder_");
        self.interface_name = Interface::NAME;
        self.binder = Some(Box::new(
            move |endpoint: GenericPendingAssociatedReceiver| {
                // `As()` returns an empty handle if the name does not match the binder.
                if let Some(receiver) = endpoint.as_typed::<Interface>() {
                    binder(receiver);
                }
            },
        ));
    }
}

/// `selection::Suggestion`: a suggestion of a surface. The methods that the
/// C++ class leaves pure virtual are the methods of this trait.
pub trait Suggestion {
    /// The base state of the suggestion.
    fn base(&self) -> &SuggestionBase;

    /// The base state of the suggestion, for `set_interface`.
    fn base_mut(&mut self) -> &mut SuggestionBase;

    /// Returns the label of the suggestion.
    fn get_label(&self) -> &str;

    /// Returns the tool id that produced this suggestion.
    fn get_tool_id(&self) -> SmartSelectionToolId;

    /// Called when the suggestion is presented.
    fn on_suggestion_presented(&mut self);

    /// Called when the user accepts a suggestion of this tool.
    fn on_suggestion_executed(&mut self);

    /// Returns what executing this suggestion should do to the surface that
    /// offered it.
    fn get_action(&self) -> ActionPtr;

    /// `Execute(endpoint)`: hands `endpoint` to the registered binder, if it is
    /// valid, then runs `on_suggestion_executed`. An endpoint that the binder
    /// does not claim is dropped.
    fn execute(&mut self, endpoint: GenericPendingAssociatedReceiver) {
        if let Some(binder) = &self.base().binder {
            if endpoint.is_valid() {
                binder(endpoint);
            }
        }
        self.on_suggestion_executed();
    }

    /// `interface_name()`.
    fn interface_name(&self) -> &'static str {
        self.base().interface_name()
    }
}

/// Makes a shared binder slot, used by suggestions whose receiver is kept in
/// the suggestion.
pub type ReceiverSlot<T> = Rc<RefCell<Option<Receiver<T>>>>;

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Remote};

    use super::*;

    /// The test interface `Echo`. Its name stands in for the one of
    /// `chrome/test/mojom/echo.test-mojom`, which is not in the source tree.
    trait Echo: 'static {
        fn echo_string(&self, input: String, callback: Box<dyn FnOnce(String)>);
    }

    impl MojomInterface for dyn Echo {
        const NAME: &'static str = "test.mojom.Echo";
    }

    /// The receiving side of `Echo`: answers with its input.
    struct EchoTarget;

    impl Echo for EchoTarget {
        fn echo_string(&self, input: String, callback: Box<dyn FnOnce(String)>) {
            callback(input);
        }
    }

    /// A suggestion without a binder.
    #[derive(Default)]
    struct PlainSuggestion {
        base: SuggestionBase,
        label: String,
        executed: bool,
    }

    impl PlainSuggestion {
        fn new() -> Self {
            PlainSuggestion {
                label: "Plain".to_string(),
                ..PlainSuggestion::default()
            }
        }
    }

    impl Suggestion for PlainSuggestion {
        fn base(&self) -> &SuggestionBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut SuggestionBase {
            &mut self.base
        }

        fn get_label(&self) -> &str {
            &self.label
        }

        fn get_tool_id(&self) -> SmartSelectionToolId {
            SmartSelectionToolId::SMART_SELECTION_TOOL_GEMINI_IN_CHROME
        }

        fn on_suggestion_presented(&mut self) {}

        fn on_suggestion_executed(&mut self) {
            self.executed = true;
        }

        fn get_action(&self) -> ActionPtr {
            Some(Action::Handoff(Handoff))
        }
    }

    /// A suggestion that serves `Echo` on the endpoint it is executed with.
    struct EchoSuggestion {
        inner: PlainSuggestion,
        receiver: ReceiverSlot<dyn Echo>,
    }

    impl EchoSuggestion {
        fn new() -> Self {
            let receiver: ReceiverSlot<dyn Echo> = Rc::new(RefCell::new(None));
            let mut inner = PlainSuggestion::new();
            let slot = Rc::clone(&receiver);
            let bind_target: Rc<dyn Echo> = Rc::new(EchoTarget);
            inner.base.set_interface::<dyn Echo>(move |pending| {
                // The suggestion keeps the receiver, which holds only the target.
                *slot.borrow_mut() = Some(pending.bind(Rc::clone(&bind_target)));
            });
            EchoSuggestion { inner, receiver }
        }
    }

    impl Suggestion for EchoSuggestion {
        fn base(&self) -> &SuggestionBase {
            self.inner.base()
        }

        fn base_mut(&mut self) -> &mut SuggestionBase {
            self.inner.base_mut()
        }

        fn get_label(&self) -> &str {
            self.inner.get_label()
        }

        fn get_tool_id(&self) -> SmartSelectionToolId {
            self.inner.get_tool_id()
        }

        fn on_suggestion_presented(&mut self) {
            self.inner.on_suggestion_presented();
        }

        fn on_suggestion_executed(&mut self) {
            self.inner.on_suggestion_executed();
        }

        fn get_action(&self) -> ActionPtr {
            self.inner.get_action()
        }
    }

    /// Makes the pipe of `Echo` and returns the remote and the endpoint.
    fn new_endpoint(queue: &TaskQueue) -> (Remote<dyn Echo>, GenericPendingAssociatedReceiver) {
        let (pending_remote, pending_receiver) = pipe::<dyn Echo>(queue);
        let remote = pending_remote.bind();
        let endpoint = GenericPendingAssociatedReceiver::new::<dyn Echo>(
            PendingAssociatedReceiver::new(pending_receiver),
        );
        (remote, endpoint)
    }

    #[test]
    fn registered_binder_claims_endpoint() {
        let queue = TaskQueue::default();
        let mut suggestion = EchoSuggestion::new();
        let (remote, endpoint) = new_endpoint(&queue);
        suggestion.execute(endpoint);
        assert!(suggestion.inner.executed);

        let echoed = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&echoed);
        remote.call(move |echo| {
            echo.echo_string(
                "hello".to_string(),
                Box::new(move |text| *sink.borrow_mut() = Some(text)),
            );
        });
        queue.run_until_idle();
        assert_eq!(echoed.borrow().as_deref(), Some("hello"));
        assert!(suggestion.receiver.borrow().is_some());
    }

    #[test]
    fn unclaimed_endpoint_disconnects_peer() {
        let queue = TaskQueue::default();
        let mut suggestion = PlainSuggestion::new();
        let (remote, endpoint) = new_endpoint(&queue);
        suggestion.execute(endpoint);
        assert!(suggestion.executed);

        let disconnected = Rc::new(Cell::new(false));
        let flag = Rc::clone(&disconnected);
        remote.set_disconnect_handler(move || flag.set(true));
        queue.run_until_idle();
        assert!(disconnected.get());
        assert!(!remote.is_connected());
    }

    #[test]
    fn execute_without_endpoint_leaves_binder_available() {
        let queue = TaskQueue::default();
        let mut suggestion = EchoSuggestion::new();
        suggestion.execute(GenericPendingAssociatedReceiver::default());
        // The binder never ran, so a later call can still hand an endpoint over.
        let (remote, endpoint) = new_endpoint(&queue);
        suggestion.execute(endpoint);
        assert!(suggestion.inner.executed);

        let echoed = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&echoed);
        remote.call(move |echo| {
            echo.echo_string(
                "hello".to_string(),
                Box::new(move |text| *sink.borrow_mut() = Some(text)),
            );
        });
        queue.run_until_idle();
        assert_eq!(echoed.borrow().as_deref(), Some("hello"));
    }

    #[test]
    fn interface_name_matches_registered_interface() {
        assert_eq!(
            EchoSuggestion::new().interface_name(),
            <dyn Echo as MojomInterface>::NAME
        );
        assert!(PlainSuggestion::new().interface_name().is_empty());
    }

    #[test]
    fn endpoint_of_another_interface_is_not_claimed() {
        let queue = TaskQueue::default();
        let (_remote, endpoint) = new_endpoint(&queue);
        assert!(endpoint.is_valid());
        // The name check: a receiver for `Echo` is not one for another interface.
        struct Other;
        impl MojomInterface for Other {
            const NAME: &'static str = "test.mojom.Other";
        }
        assert!(endpoint.as_typed::<Other>().is_none());
    }

    #[test]
    fn action_and_label() {
        let suggestion = PlainSuggestion::new();
        assert_eq!(suggestion.get_label(), "Plain");
        assert_eq!(suggestion.get_action(), Some(Action::Handoff(Handoff)));
    }
}
