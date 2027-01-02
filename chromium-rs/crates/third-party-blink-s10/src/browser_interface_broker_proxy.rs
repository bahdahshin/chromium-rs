// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/browser_interface_broker_proxy.h`.
//!
//! The `BrowserInterfaceBroker` receiver types are generated in the C++ tree
//! and are not in `chromium-mojom`, so the broker is a trait. Its receiver is
//! an associated type, because the implementation chooses the type.
//! [`GenericPendingReceiver`] stands in for `mojo::GenericPendingReceiver`: an
//! interface name and the pipe that carries it.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use services_service_manager_public_cpp_1::stand_ins::ScopedMessagePipeHandle;

/// `mojo::GenericPendingReceiver`: the name of an interface and its pipe.
pub struct GenericPendingReceiver {
    pub name: String,
    pub pipe: ScopedMessagePipeHandle,
}

impl GenericPendingReceiver {
    /// `GenericPendingReceiver(const std::string& name, ScopedMessagePipeHandle)`.
    pub fn new(name: &str, pipe: ScopedMessagePipeHandle) -> Self {
        Self {
            name: name.to_string(),
            pipe,
        }
    }
}

/// `blink::BrowserInterfaceBrokerProxy`.
pub trait BrowserInterfaceBrokerProxy {
    /// The receiver that [`reset`](Self::reset) returns.
    type Receiver;

    /// `Reset(task_runner)`: makes a new broker pipe for `task_runner` and
    /// returns its receiver.
    fn reset(&mut self, task_runner: &TaskQueue) -> Self::Receiver;

    /// `GetInterface(mojo::GenericPendingReceiver)`: asks the browser to bind
    /// the receiver. If a binder was set by
    /// [`set_binder_for_testing`](Self::set_binder_for_testing), that binder
    /// gets the request instead.
    fn get_interface(&self, receiver: GenericPendingReceiver);

    /// `GetInterface(const std::string& name, ScopedMessagePipeHandle)`.
    fn get_interface_by_name(&self, name: &str, pipe: ScopedMessagePipeHandle) {
        self.get_interface(GenericPendingReceiver::new(name, pipe));
    }

    /// `SetBinderForTesting(name, binder)`. A `None` binder cancels an
    /// existing override for `name`. Returns `true` if the new binder was set,
    /// or `false` if `binder` was not `None` and another binder is already
    /// registered for `name`.
    fn set_binder_for_testing(
        &self,
        name: &str,
        binder: Option<Rc<dyn Fn(ScopedMessagePipeHandle)>>,
    ) -> bool;
}

/// A binder of one interface name, as `base::RepeatingCallback` is in the C++.
type EmptyBinder = Rc<dyn Fn(ScopedMessagePipeHandle)>;

/// `EmptyBrowserInterfaceBrokerProxy` of
/// `third_party/blink/renderer/platform/mojo/browser_interface_broker_proxy_impl.cc`:
/// a broker with no browser behind it. A request goes to the binder that a test
/// set for its name, and any other request is dropped, which leaves its pipe
/// closed.
#[derive(Default)]
pub struct EmptyBrowserInterfaceBrokerProxy {
    binders: std::cell::RefCell<std::collections::HashMap<String, EmptyBinder>>,
}

impl BrowserInterfaceBrokerProxy for EmptyBrowserInterfaceBrokerProxy {
    type Receiver = std::convert::Infallible;

    /// `Reset` is only called on a real broker, so this never returns.
    fn reset(&mut self, _task_runner: &TaskQueue) -> Self::Receiver {
        unreachable!("Reset is never called on the empty broker")
    }

    fn get_interface(&self, receiver: GenericPendingReceiver) {
        // The binder is cloned out first, so that no borrow is held while it runs.
        let binder = self.binders.borrow().get(&receiver.name).cloned();
        if let Some(binder) = binder {
            binder(receiver.pipe);
        }
    }

    fn set_binder_for_testing(&self, name: &str, binder: Option<EmptyBinder>) -> bool {
        let mut binders = self.binders.borrow_mut();
        match binder {
            None => {
                binders.remove(name);
                true
            }
            Some(_) if binders.contains_key(name) => false,
            Some(binder) => {
                binders.insert(name.to_string(), binder);
                true
            }
        }
    }
}

thread_local! {
    static EMPTY_BROKER: EmptyBrowserInterfaceBrokerProxy =
        EmptyBrowserInterfaceBrokerProxy::default();
}

/// `GetEmptyBrowserInterfaceBroker()`: calls `f` with the empty broker. The C++
/// keeps one broker for the process. This port keeps one per thread, because
/// the binders are `Rc` values that cannot be shared between threads.
pub fn with_empty_browser_interface_broker<R>(
    f: impl FnOnce(&EmptyBrowserInterfaceBrokerProxy) -> R,
) -> R {
    EMPTY_BROKER.with(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A fake broker that records the names of the receivers it is given.
    type Binder = Rc<dyn Fn(ScopedMessagePipeHandle)>;

    #[derive(Default)]
    struct FakeBroker {
        binders: RefCell<HashMap<String, Binder>>,
        received: RefCell<Vec<String>>,
    }

    impl BrowserInterfaceBrokerProxy for FakeBroker {
        type Receiver = usize;

        fn reset(&mut self, _task_runner: &TaskQueue) -> usize {
            self.received.borrow_mut().clear();
            0
        }

        fn get_interface(&self, receiver: GenericPendingReceiver) {
            let binder = self.binders.borrow().get(&receiver.name).cloned();
            match binder {
                Some(binder) => binder(receiver.pipe),
                None => self.received.borrow_mut().push(receiver.name),
            }
        }

        fn set_binder_for_testing(
            &self,
            name: &str,
            binder: Option<Rc<dyn Fn(ScopedMessagePipeHandle)>>,
        ) -> bool {
            let mut binders = self.binders.borrow_mut();
            match binder {
                None => {
                    binders.remove(name);
                    true
                }
                Some(_) if binders.contains_key(name) => false,
                Some(binder) => {
                    binders.insert(name.to_string(), binder);
                    true
                }
            }
        }
    }

    #[test]
    fn get_interface_by_name_passes_the_name_on() {
        let broker = FakeBroker::default();
        broker.get_interface_by_name("blink.mojom.Foo", ScopedMessagePipeHandle::empty());
        assert_eq!(
            vec!["blink.mojom.Foo".to_string()],
            *broker.received.borrow()
        );
    }

    #[test]
    fn a_binder_intercepts_the_request() {
        let broker = FakeBroker::default();
        let seen = Rc::new(RefCell::new(0usize));
        let seen_in_binder = Rc::clone(&seen);
        assert!(broker.set_binder_for_testing(
            "blink.mojom.Foo",
            Some(Rc::new(move |_pipe| *seen_in_binder.borrow_mut() += 1)),
        ));
        broker.get_interface_by_name("blink.mojom.Foo", ScopedMessagePipeHandle::empty());
        assert_eq!(1, *seen.borrow());
        assert!(broker.received.borrow().is_empty());
    }

    #[test]
    fn set_binder_refuses_a_second_binder_until_cancelled() {
        let broker = FakeBroker::default();
        let binder = || -> Option<Rc<dyn Fn(ScopedMessagePipeHandle)>> { Some(Rc::new(|_| {})) };
        assert!(broker.set_binder_for_testing("blink.mojom.Foo", binder()));
        assert!(!broker.set_binder_for_testing("blink.mojom.Foo", binder()));
        assert!(broker.set_binder_for_testing("blink.mojom.Foo", None));
        assert!(broker.set_binder_for_testing("blink.mojom.Foo", binder()));
    }

    #[test]
    fn empty_broker_passes_a_request_only_to_its_test_binder() {
        with_empty_browser_interface_broker(|broker| {
            let seen = Rc::new(RefCell::new(Vec::new()));
            let sink = Rc::clone(&seen);
            let binder: Binder = Rc::new(move |pipe| {
                sink.borrow_mut().push(pipe.is_valid());
            });
            assert!(broker.set_binder_for_testing("blink.mojom.Foo", Some(binder)));
            broker.get_interface_by_name("blink.mojom.Foo", ScopedMessagePipeHandle::empty());
            broker.get_interface_by_name("blink.mojom.Bar", ScopedMessagePipeHandle::empty());
            assert_eq!(vec![false], *seen.borrow());
            assert!(broker.set_binder_for_testing("blink.mojom.Foo", None));
            broker.get_interface_by_name("blink.mojom.Foo", ScopedMessagePipeHandle::empty());
            assert_eq!(vec![false], *seen.borrow());
        });
    }
}
