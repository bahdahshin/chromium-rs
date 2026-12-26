// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/service_client.h` and `.cc`.
//!
//! The C++ holds a mojo `Remote`, which is bound to a new pipe by a launch
//! callback, and reset when the service disconnects. Here the remote is a
//! `ServiceRemote` that the caller supplies. Disconnect notifications are queued
//! by the remote and run by `poll_disconnects`, which the event loop calls.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use chromium_base::observers::{CallbackList, Subscription};

/// `on_device_model::ServiceDisconnectReason`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceDisconnectReason {
    /// No reason provided, likely a service crash or similar error.
    Unspecified = 0,
    /// The device's GPU is unsupported.
    GpuBlocked = 1,
    /// The chrome_ml shared library could not be loaded.
    FailedToLoadLibrary = 2,
    /// The device's GPU adapter is a software/CPU adapter.
    GpuBlockedCpuAdapter = 3,
    /// Unable to configure or query the WebGPU adapter.
    GpuConfigError = 4,
}

impl ServiceDisconnectReason {
    /// The reason for a custom disconnect code. Unknown codes give
    /// `Unspecified`.
    pub fn from_custom_reason(custom_reason: u32) -> Self {
        match custom_reason {
            x if x == Self::GpuBlocked as u32 => Self::GpuBlocked,
            x if x == Self::FailedToLoadLibrary as u32 => Self::FailedToLoadLibrary,
            x if x == Self::GpuBlockedCpuAdapter as u32 => Self::GpuBlockedCpuAdapter,
            x if x == Self::GpuConfigError as u32 => Self::GpuConfigError,
            _ => Self::Unspecified,
        }
    }
}

/// `on_device_model::ModelDisconnectReason`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelDisconnectReason {
    /// No reason provided, likely a service crash or similar error.
    Unspecified = 0,
    /// The model was disconnected due to an idle timeout.
    IdleShutdown = 1,
}

/// The mojo remote of `OnDeviceModelService` as `ServiceClient` uses it.
pub trait ServiceRemote {
    /// Whether the remote is bound to a service.
    fn is_bound(&self) -> bool;

    /// Sets how long the service may stay idle before it is shut down.
    /// `Duration::ZERO` is the default.
    fn reset_on_idle_timeout(&mut self, timeout: Duration);

    /// Sets the handler for a disconnect, with the custom reason code and its
    /// description.
    fn set_disconnect_with_reason_handler(&mut self, handler: Box<dyn FnMut(u32, String)>);
}

/// `on_device_model::ServiceClient`: owns the service remote, starts the service
/// when it is needed, and tracks why it last disconnected.
pub struct ServiceClient<R: ServiceRemote> {
    launch_fn: Box<dyn FnMut() -> R>,
    on_disconnect_callbacks: CallbackList<ServiceDisconnectReason>,
    last_disconnect_reason: ServiceDisconnectReason,
    pending_uses: i32,
    remote: Option<R>,
    disconnects: Rc<RefCell<VecDeque<(u32, String)>>>,
}

impl<R: ServiceRemote> ServiceClient<R> {
    /// `launch_fn` binds a new remote to a newly started service.
    pub fn new(launch_fn: Box<dyn FnMut() -> R>) -> Self {
        Self {
            launch_fn,
            on_disconnect_callbacks: CallbackList::default(),
            last_disconnect_reason: ServiceDisconnectReason::Unspecified,
            pending_uses: 0,
            remote: None,
            disconnects: Rc::new(RefCell::new(VecDeque::new())),
        }
    }

    /// Adds a callback that runs with the reason each time the service
    /// disconnects. The callback runs until the subscription is dropped.
    pub fn add_on_disconnect_callback(
        &self,
        on_disconnect_fn: impl Fn(&ServiceDisconnectReason) + 'static,
    ) -> Subscription {
        self.on_disconnect_callbacks.add(on_disconnect_fn)
    }

    /// Gets the service remote, launching the service if it is not already
    /// bound.
    pub fn get(&mut self) -> &mut R {
        let launch_fn = &mut self.launch_fn;
        let last_disconnect_reason = &mut self.last_disconnect_reason;
        let disconnects = Rc::clone(&self.disconnects);
        self.remote.get_or_insert_with(|| {
            *last_disconnect_reason = ServiceDisconnectReason::Unspecified;
            let mut remote = launch_fn();
            remote.set_disconnect_with_reason_handler(Box::new(move |reason, description| {
                disconnects.borrow_mut().push_back((reason, description));
            }));
            remote.reset_on_idle_timeout(Duration::ZERO);
            remote
        })
    }

    /// Whether the service remote is bound.
    pub fn is_bound(&self) -> bool {
        self.remote.as_ref().is_some_and(|remote| remote.is_bound())
    }

    /// The reason the service last disconnected.
    pub fn last_disconnect_reason(&self) -> ServiceDisconnectReason {
        self.last_disconnect_reason
    }

    /// Runs the disconnect handling for each disconnect the remote has
    /// reported since the last call.
    pub fn poll_disconnects(&mut self) {
        loop {
            let next = self.disconnects.borrow_mut().pop_front();
            match next {
                Some((custom_reason, description)) => {
                    self.on_disconnect(custom_reason, &description);
                }
                None => break,
            }
        }
    }

    /// Notes a pending use, which warms up the service and extends its idle
    /// timeout while the use is pending.
    pub fn add_pending_usage(&mut self) {
        if self.pending_uses == 0 {
            // Start the service if necessary, and set a longer timeout to keep
            // it alive while waiting for the usage.
            self.get().reset_on_idle_timeout(Duration::from_secs(60));
        }
        self.pending_uses = self.pending_uses.wrapping_add(1);
    }

    /// Removes a pending use. The idle timeout is shortened when none are left.
    pub fn remove_pending_usage(&mut self) {
        self.pending_uses = self.pending_uses.wrapping_sub(1);
        if self.pending_uses == 0 {
            if let Some(remote) = self.remote.as_mut() {
                remote.reset_on_idle_timeout(Duration::ZERO);
            }
        }
    }

    fn on_disconnect(&mut self, custom_reason: u32, _description: &str) {
        // The remote is reset, so it is dropped here.
        self.remote = None;
        self.last_disconnect_reason = ServiceDisconnectReason::from_custom_reason(custom_reason);
        let reason = self.last_disconnect_reason;
        self.on_disconnect_callbacks.notify(&reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeState {
        bound: bool,
        idle_timeouts: Vec<Duration>,
        handler: Option<Box<dyn FnMut(u32, String)>>,
    }

    struct FakeRemote(Rc<RefCell<FakeState>>);

    impl ServiceRemote for FakeRemote {
        fn is_bound(&self) -> bool {
            self.0.borrow().bound
        }
        fn reset_on_idle_timeout(&mut self, timeout: Duration) {
            self.0.borrow_mut().idle_timeouts.push(timeout);
        }
        fn set_disconnect_with_reason_handler(&mut self, handler: Box<dyn FnMut(u32, String)>) {
            self.0.borrow_mut().handler = Some(handler);
        }
    }

    fn client() -> (
        ServiceClient<FakeRemote>,
        Rc<RefCell<FakeState>>,
        Rc<RefCell<u32>>,
    ) {
        let state = Rc::new(RefCell::new(FakeState::default()));
        let launches = Rc::new(RefCell::new(0u32));
        let state_for_launch = Rc::clone(&state);
        let launches_for_launch = Rc::clone(&launches);
        let client = ServiceClient::new(Box::new(move || {
            *launches_for_launch.borrow_mut() += 1;
            state_for_launch.borrow_mut().bound = true;
            FakeRemote(Rc::clone(&state_for_launch))
        }));
        (client, state, launches)
    }

    #[test]
    fn reason_codes_map_like_cpp() {
        assert_eq!(
            ServiceDisconnectReason::from_custom_reason(1),
            ServiceDisconnectReason::GpuBlocked
        );
        assert_eq!(
            ServiceDisconnectReason::from_custom_reason(2),
            ServiceDisconnectReason::FailedToLoadLibrary
        );
        assert_eq!(
            ServiceDisconnectReason::from_custom_reason(3),
            ServiceDisconnectReason::GpuBlockedCpuAdapter
        );
        assert_eq!(
            ServiceDisconnectReason::from_custom_reason(4),
            ServiceDisconnectReason::GpuConfigError
        );
        assert_eq!(
            ServiceDisconnectReason::from_custom_reason(0),
            ServiceDisconnectReason::Unspecified
        );
        assert_eq!(
            ServiceDisconnectReason::from_custom_reason(99),
            ServiceDisconnectReason::Unspecified
        );
    }

    #[test]
    fn get_launches_once_and_sets_idle_timeout() {
        let (mut client, state, launches) = client();
        assert!(!client.is_bound());
        client.get();
        client.get();
        assert_eq!(*launches.borrow(), 1);
        assert!(client.is_bound());
        assert_eq!(state.borrow().idle_timeouts, vec![Duration::ZERO]);
    }

    #[test]
    fn pending_usage_extends_then_shortens_idle_timeout() {
        let (mut client, state, launches) = client();
        client.add_pending_usage();
        client.add_pending_usage();
        assert_eq!(*launches.borrow(), 1);
        client.remove_pending_usage();
        assert_eq!(
            state.borrow().idle_timeouts,
            vec![Duration::ZERO, Duration::from_secs(60)]
        );
        client.remove_pending_usage();
        assert_eq!(
            state.borrow().idle_timeouts,
            vec![Duration::ZERO, Duration::from_secs(60), Duration::ZERO]
        );
    }

    #[test]
    fn disconnect_resets_remote_and_notifies_callbacks() {
        let (mut client, state, _launches) = client();
        client.get();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_for_callback = Rc::clone(&seen);
        let _subscription = client.add_on_disconnect_callback(move |reason| {
            seen_for_callback.borrow_mut().push(*reason);
        });
        let handler = state.borrow_mut().handler.take();
        if let Some(mut handler) = handler {
            handler(1, "gpu blocked".to_owned());
        }
        client.poll_disconnects();
        assert!(!client.is_bound());
        assert_eq!(
            client.last_disconnect_reason(),
            ServiceDisconnectReason::GpuBlocked
        );
        assert_eq!(*seen.borrow(), vec![ServiceDisconnectReason::GpuBlocked]);
    }

    #[test]
    fn launch_clears_last_disconnect_reason() {
        let (mut client, state, _launches) = client();
        client.get();
        let handler = state.borrow_mut().handler.take();
        if let Some(mut handler) = handler {
            handler(4, String::new());
        }
        client.poll_disconnects();
        assert_eq!(
            client.last_disconnect_reason(),
            ServiceDisconnectReason::GpuConfigError
        );
        client.get();
        assert_eq!(
            client.last_disconnect_reason(),
            ServiceDisconnectReason::Unspecified
        );
    }
}
