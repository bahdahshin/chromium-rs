// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/ipc/update_service_dialer_posix.{h,cc}`.
//!
//! `ConnectMojo` connects to the update service of the browser or the
//! updater. It tries again, with a growing delay, until the deadline.
//!
//! Differences from the C++:
//! - Starting the service (`DialUpdateService`, `DialUpdateInternalService`),
//!   the server names and the named mojo connection are defined in other files,
//!   so they are the [`UpdateServiceDialer`] trait.
//! - `base::ThreadPool::PostDelayedTask` is the trait method
//!   [`UpdateServiceDialer::post_delayed`]. The task runs on the thread that
//!   the trait implementation chooses. It is not `Send`, because the callback
//!   is a `base::OnceCallback` that the C++ also keeps on one thread.
//! - The dialer is an `Rc`, which the posted retry keeps alive, as the C++
//!   task keeps the callback.

use std::rc::Rc;

use chrome_updater_s1::updater_scope::UpdaterScope;
use chromium_base::time::{Time, TimeDelta};

/// `mojo::PlatformChannelEndpoint`: only its validity is used here.
pub trait PlatformChannelEndpoint {
    /// `is_valid()`.
    fn is_valid(&self) -> bool;
}

/// The calls that the dialer makes.
pub trait UpdateServiceDialer {
    /// The endpoint that the connection gives.
    type Endpoint: PlatformChannelEndpoint;

    /// `DialUpdateService(scope)`: starts the service. Returns false if the
    /// service cannot be reached.
    fn dial_update_service(&self, scope: UpdaterScope) -> bool;

    /// `DialUpdateInternalService(scope)`.
    fn dial_update_internal_service(&self, scope: UpdaterScope) -> bool;

    /// `GetUpdateServiceServerName(scope)` or `GetUpdateServiceInternalServerName`.
    fn server_name(&self, scope: UpdaterScope, is_internal_service: bool) -> String;

    /// `named_mojo_ipc_server::ConnectToServer(options)`. `None` if no server exists.
    fn connect_to_server(&self, server_name: &str) -> Option<Self::Endpoint>;

    /// `base::Time::Now()`.
    fn now(&self) -> Time;

    /// `base::ThreadPool::PostDelayedTask(FROM_HERE, {MayBlock()}, task, delay)`.
    fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);
}

/// The callback of [`connect_mojo`]: the endpoint, or `None`.
pub type ConnectedCallback<E> = Box<dyn FnOnce(Option<E>)>;

/// `ConnectMojoImpl`: one attempt, and the retry that follows a connection that
/// is not valid yet.
fn connect_mojo_impl<D>(
    dialer: Rc<D>,
    scope: UpdaterScope,
    is_internal_service: bool,
    tries: i64,
    deadline: Time,
    connected_callback: ConnectedCallback<D::Endpoint>,
) where
    D: UpdateServiceDialer + 'static,
{
    if dialer.now() > deadline {
        // Failed to connect to the remote mojo service: the connection timed out.
        connected_callback(None);
        return;
    }
    let endpoint = {
        // Start the service on the first retry. The first attempt only connects.
        let dialed = match (tries == 1, is_internal_service) {
            (false, _) => true,
            (true, true) => dialer.dial_update_internal_service(scope),
            (true, false) => dialer.dial_update_service(scope),
        };
        if dialed {
            let server_name = dialer.server_name(scope, is_internal_service);
            dialer.connect_to_server(&server_name)
        } else {
            None
        }
    };
    let Some(endpoint) = endpoint else {
        // Failed to connect to the remote mojo service: no updater exists.
        connected_callback(None);
        return;
    };
    if endpoint.is_valid() {
        connected_callback(Some(endpoint));
        return;
    }
    // Try again after 30 ms times the number of tries.
    let delay = TimeDelta::from_micros(30_000 * tries);
    let next_dialer = Rc::clone(&dialer);
    dialer.post_delayed(
        delay,
        Box::new(move || {
            connect_mojo_impl(
                next_dialer,
                scope,
                is_internal_service,
                tries + 1,
                deadline,
                connected_callback,
            );
        }),
    );
}

/// `ConnectMojo(scope, is_internal_service, deadline, connected_callback)`.
pub fn connect_mojo<D>(
    dialer: Rc<D>,
    scope: UpdaterScope,
    is_internal_service: bool,
    deadline: Time,
    connected_callback: ConnectedCallback<D::Endpoint>,
) where
    D: UpdateServiceDialer + 'static,
{
    connect_mojo_impl(
        dialer,
        scope,
        is_internal_service,
        0,
        deadline,
        connected_callback,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Endpoint {
        valid: bool,
    }

    impl PlatformChannelEndpoint for Endpoint {
        fn is_valid(&self) -> bool {
            self.valid
        }
    }

    /// A posted retry: the delay and the task.
    type PostedTask = (TimeDelta, Box<dyn FnOnce()>);

    /// A dialer whose connection answers from a script, one answer per attempt.
    struct FakeDialer {
        now: Cell<i64>,
        /// The endpoints that `connect_to_server` gives, in order. `None` means
        /// no server.
        script: RefCell<Vec<Option<bool>>>,
        dial_calls: RefCell<Vec<&'static str>>,
        connect_calls: Cell<u32>,
        /// The posted retries, which the test runs.
        posted: RefCell<Vec<PostedTask>>,
        dial_result: bool,
    }

    impl FakeDialer {
        fn new(script: Vec<Option<bool>>) -> Self {
            Self {
                now: Cell::new(0),
                script: RefCell::new(script),
                dial_calls: RefCell::new(Vec::new()),
                connect_calls: Cell::new(0),
                posted: RefCell::new(Vec::new()),
                dial_result: true,
            }
        }

        /// Runs the posted retries, the way the thread pool does.
        fn run_posted(&self) {
            loop {
                let next = self.posted.borrow_mut().pop();
                match next {
                    Some((_, task)) => task(),
                    None => break,
                }
            }
        }
    }

    impl UpdateServiceDialer for FakeDialer {
        type Endpoint = Endpoint;

        fn dial_update_service(&self, _scope: UpdaterScope) -> bool {
            self.dial_calls.borrow_mut().push("service");
            self.dial_result
        }

        fn dial_update_internal_service(&self, _scope: UpdaterScope) -> bool {
            self.dial_calls.borrow_mut().push("internal");
            self.dial_result
        }

        fn server_name(&self, _scope: UpdaterScope, is_internal_service: bool) -> String {
            if is_internal_service {
                "internal".to_owned()
            } else {
                "service".to_owned()
            }
        }

        fn connect_to_server(&self, _server_name: &str) -> Option<Endpoint> {
            self.connect_calls.set(self.connect_calls.get() + 1);
            let answer = if self.script.borrow().is_empty() {
                None
            } else {
                self.script.borrow_mut().remove(0)
            };
            answer.map(|valid| Endpoint { valid })
        }

        fn now(&self) -> Time {
            Time::from_time_t(self.now.get())
        }

        fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
            self.posted.borrow_mut().push((delay, task));
        }
    }

    fn far_deadline() -> Time {
        Time::from_time_t(1_000_000)
    }

    #[test]
    fn connects_on_the_first_try() {
        let dialer = Rc::new(FakeDialer::new(vec![Some(true)]));
        let result: Rc<RefCell<Option<Option<Endpoint>>>> = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&result);
        connect_mojo(
            Rc::clone(&dialer),
            UpdaterScope::User,
            false,
            far_deadline(),
            Box::new(move |endpoint| *slot.borrow_mut() = Some(endpoint)),
        );
        assert_eq!(
            result.borrow().clone(),
            Some(Some(Endpoint { valid: true }))
        );
        assert!(dialer.dial_calls.borrow().is_empty());
        assert!(dialer.posted.borrow().is_empty());
    }

    #[test]
    fn no_server_on_the_first_try_gives_none_without_a_retry() {
        let dialer = Rc::new(FakeDialer::new(vec![None]));
        let result: Rc<RefCell<Option<Option<Endpoint>>>> = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&result);
        connect_mojo(
            Rc::clone(&dialer),
            UpdaterScope::User,
            true,
            far_deadline(),
            Box::new(move |endpoint| *slot.borrow_mut() = Some(endpoint)),
        );
        assert_eq!(result.borrow().clone(), Some(None));
        assert!(dialer.posted.borrow().is_empty());
    }

    #[test]
    fn invalid_endpoint_retries_with_dial_and_a_growing_delay() {
        let dialer = Rc::new(FakeDialer::new(vec![Some(false), Some(true)]));
        let result: Rc<RefCell<Option<Option<Endpoint>>>> = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&result);
        connect_mojo(
            Rc::clone(&dialer),
            UpdaterScope::User,
            false,
            far_deadline(),
            Box::new(move |endpoint| *slot.borrow_mut() = Some(endpoint)),
        );
        // The first try gave an invalid endpoint, so one retry is posted. The
        // delay is 30 ms times the tries so far, which is 0 for the first retry.
        let delay = dialer.posted.borrow().first().map(|(delay, _)| *delay);
        assert_eq!(delay, Some(TimeDelta::from_micros(0)));
        dialer.run_posted();
        // The retry dialed the service and connected.
        assert_eq!(dialer.dial_calls.borrow().as_slice(), &["service"]);
        assert_eq!(
            result.borrow().clone(),
            Some(Some(Endpoint { valid: true }))
        );
    }

    #[test]
    fn deadline_in_the_past_gives_none() {
        let dialer = Rc::new(FakeDialer::new(vec![Some(true)]));
        dialer.now.set(2_000_000);
        let result: Rc<RefCell<Option<Option<Endpoint>>>> = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&result);
        connect_mojo(
            Rc::clone(&dialer),
            UpdaterScope::System,
            false,
            far_deadline(),
            Box::new(move |endpoint| *slot.borrow_mut() = Some(endpoint)),
        );
        assert_eq!(result.borrow().clone(), Some(None));
        assert_eq!(dialer.connect_calls.get(), 0);
    }
}
