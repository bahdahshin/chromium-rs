// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/policy/content/proceed_until_response_navigation_throttle.{h,cc}`:
//! a throttle that wraps an internal throttle which may start an asynchronous
//! task on WillStartRequest or WillRedirectRequest and then needs a final
//! decision. The navigation proceeds up to WillProcessResponse while that task
//! runs, and only a DEFER that reaches WillProcessResponse is exposed.
//!
//! The C++ base class keeps a reference to the registry. The Rust trait
//! [`NavigationThrottle`] does not, so the wrapper holds the registry as
//! `Rc<dyn NavigationThrottleRegistry>` and gives it to
//! [`content_public_s2::navigation_throttle::resume`] and
//! [`content_public_s2::navigation_throttle::cancel_deferred_navigation`].
//!
//! # Panics
//!
//! The `CHECK`s and `NOTREACHED`s of the C++ are `assert!` and `unreachable!`
//! here. They guard the state machine, which the registry drives, not data
//! from the caller.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::{Mutex, OnceLock};

use content_public_s2::navigation_throttle::{
    cancel_deferred_navigation, resume, NavigationThrottle, NavigationThrottleCallbacks,
    ThrottleAction, ThrottleCheckResult,
};
use content_public_s2::navigation_throttle_registry::NavigationThrottleRegistry;

/// `ProceedUntilResponseNavigationThrottle::DeferredResultCallback`: called
/// with `proceed` and, if `proceed` is false, the result to cancel with.
pub type DeferredResultCallback = Rc<dyn Fn(bool, Option<ThrottleCheckResult>)>;

/// `ProceedUntilResponseNavigationThrottle::Client`: the internal throttle.
/// It is a [`NavigationThrottle`] that also gets the callback to report the
/// result of its asynchronous task.
///
/// The C++ constructor takes the registry of the base class. The Rust
/// implementation stores whatever it needs itself.
pub trait Client: NavigationThrottle {
    /// `SetDeferredResultCallback()`. The wrapper calls it once, when the
    /// wrapper is constructed.
    fn set_deferred_result_callback(&mut self, deferred_result_callback: DeferredResultCallback);
}

/// The name of the wrapper without the client's name.
const NAME_FOR_LOGGING: &str = "ProceedUntilResponseNavigationThrottle";

/// `ProceedUntilResponseNavigationThrottle::name_`: `NAME_FOR_LOGGING`, then
/// `::`, then the client's name. The result is `'static`, because the trait
/// returns `&'static str`. Each distinct client name is stored once.
fn full_name_for_logging(client_name: &'static str) -> &'static str {
    static NAMES: OnceLock<Mutex<BTreeMap<&'static str, &'static str>>> = OnceLock::new();
    let names = NAMES.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut names = match names.lock() {
        Ok(names) => names,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(name) = names.get(client_name) {
        return name;
    }
    let name: &'static str =
        Box::leak(format!("{NAME_FOR_LOGGING}::{client_name}").into_boxed_str());
    names.insert(client_name, name);
    name
}

/// `ProceedUntilResponseNavigationThrottle::Event`: a copy of the navigation
/// throttle runner's events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Nothing,
    WillStartRequest,
    WillRedirectRequest,
    WillFailRequest,
    WillProcessResponse,
    WillCommitWithoutUrlLoader,
}

/// `ProceedUntilResponseNavigationThrottle::DeferredState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeferredState {
    /// The internal throttle doesn't request a DEFER.
    NotDeferred,
    /// The internal throttle requests a DEFER, but the wrapper hides it.
    DeferredNotExposed,
    /// The wrapper exposes a DEFER to the runner, and the internal throttle
    /// still runs its asynchronous task.
    DeferredExposed,
}

/// The state that the deferred result callback changes.
struct Core {
    deferred_state: DeferredState,
    pending_event: Event,
    /// `result_`: the result of the internal throttle's asynchronous task,
    /// returned at the next event.
    result: Option<ThrottleCheckResult>,
    client: Box<dyn Client>,
    /// `deferred_result_callback_`: the owner's override of Resume and
    /// CancelDeferredNavigation.
    deferred_result_callback: Option<DeferredResultCallback>,
    /// `name_` of the wrapper, as `GetNameForLogging()` returns it.
    name: &'static str,
    /// A copy of the wrapper's callbacks, taken at each event that the wrapper
    /// receives. The deferred result is resolved without the wrapper, so
    /// `Resume` and `CancelDeferredNavigation` use this copy. A callback that
    /// is set after the last event is not seen.
    callbacks: NavigationThrottleCallbacks,
}

/// `ProceedUntilResponseNavigationThrottle`.
pub struct ProceedUntilResponseNavigationThrottle {
    core: Rc<RefCell<Core>>,
    registry: Rc<dyn NavigationThrottleRegistry>,
    callbacks: NavigationThrottleCallbacks,
    name: &'static str,
}

/// The throttle that the registry sees in `resume` and in
/// `cancel_deferred_navigation`, when the deferred result is resolved after
/// the wrapper has been handed to the runner. It has the wrapper's name and
/// the copy of its callbacks.
struct Identity {
    name: &'static str,
    callbacks: NavigationThrottleCallbacks,
}

impl NavigationThrottle for Identity {
    fn callbacks(&self) -> &NavigationThrottleCallbacks {
        &self.callbacks
    }

    fn callbacks_mut(&mut self) -> &mut NavigationThrottleCallbacks {
        &mut self.callbacks
    }

    fn get_name_for_logging(&self) -> &'static str {
        self.name
    }
}

impl ProceedUntilResponseNavigationThrottle {
    /// `ProceedUntilResponseNavigationThrottle(registry, client,
    /// deferred_result_callback)`. Sets the deferred result callback on the
    /// client, which reports to this wrapper.
    pub fn new(
        registry: Rc<dyn NavigationThrottleRegistry>,
        client: Box<dyn Client>,
        deferred_result_callback: Option<DeferredResultCallback>,
    ) -> Self {
        let name = full_name_for_logging(client.get_name_for_logging());
        let core = Rc::new(RefCell::new(Core {
            deferred_state: DeferredState::NotDeferred,
            pending_event: Event::Nothing,
            result: None,
            client,
            deferred_result_callback,
            name,
            callbacks: NavigationThrottleCallbacks::default(),
        }));
        // The callback holds a weak reference, so the client does not keep the
        // wrapper alive.
        let weak: Weak<RefCell<Core>> = Rc::downgrade(&core);
        let registry_for_callback = Rc::clone(&registry);
        let on_deferred_result: DeferredResultCallback = Rc::new(move |proceed, result| {
            if let Some(core) = weak.upgrade() {
                resolve_deferred_result(&core, registry_for_callback.as_ref(), proceed, result);
            }
        });
        core.borrow_mut()
            .client
            .set_deferred_result_callback(on_deferred_result);
        Self {
            core,
            registry,
            callbacks: NavigationThrottleCallbacks::default(),
            name,
        }
    }

    /// The name of the wrapper, with the name of the client, as the C++
    /// `GetNameForLogging()` returns it.
    pub fn name(&self) -> &str {
        self.name
    }

    /// The registry that the wrapper was constructed with.
    pub fn registry(&self) -> &dyn NavigationThrottleRegistry {
        self.registry.as_ref()
    }

    /// Copies the wrapper's callbacks into the state that a deferred result
    /// uses. Called at the start of each event.
    fn sync_callbacks(&self) {
        self.core.borrow_mut().callbacks = self.callbacks.clone();
    }
}

impl NavigationThrottle for ProceedUntilResponseNavigationThrottle {
    fn callbacks(&self) -> &NavigationThrottleCallbacks {
        &self.callbacks
    }

    fn callbacks_mut(&mut self) -> &mut NavigationThrottleCallbacks {
        &mut self.callbacks
    }

    /// `WillStartRequest()`.
    fn will_start_request(&mut self) -> ThrottleCheckResult {
        self.sync_callbacks();
        {
            let core = self.core.borrow();
            assert_eq!(core.deferred_state, DeferredState::NotDeferred);
            assert!(core.result.is_none());
        }
        process_locked(&self.core, Event::WillStartRequest)
    }

    /// `WillRedirectRequest()`.
    fn will_redirect_request(&mut self) -> ThrottleCheckResult {
        self.sync_callbacks();
        process_locked(&self.core, Event::WillRedirectRequest)
    }

    /// `WillFailRequest()`. The C++ logs NOTIMPLEMENTED here, which does not
    /// change the behaviour.
    fn will_fail_request(&mut self) -> ThrottleCheckResult {
        self.sync_callbacks();
        process_locked(&self.core, Event::WillFailRequest)
    }

    /// `WillProcessResponse()`.
    fn will_process_response(&mut self) -> ThrottleCheckResult {
        self.sync_callbacks();
        process_locked(&self.core, Event::WillProcessResponse)
    }

    /// `WillCommitWithoutUrlLoader()`. The C++ logs NOTIMPLEMENTED here, which
    /// does not change the behaviour.
    fn will_commit_without_url_loader(&mut self) -> ThrottleCheckResult {
        self.sync_callbacks();
        process_locked(&self.core, Event::WillCommitWithoutUrlLoader)
    }

    /// `GetNameForLogging()`: the name with the client's name.
    fn get_name_for_logging(&self) -> &'static str {
        self.name
    }
}

/// `ProcessEvent()` on the state that the wrapper keeps.
fn process_event(core: &mut Core, event: Event) -> ThrottleCheckResult {
    match core.deferred_state {
        DeferredState::NotDeferred => {
            // The internal throttle isn't running an asynchronous task. If the
            // previous asynchronous task returned a non-PROCEED action, return
            // it. The C++ moves the value out, but the action stays, so the
            // result is cloned here.
            if let Some(result) = &core.result {
                if result.action() != ThrottleAction::PROCEED {
                    return result.clone();
                }
            }
            // Otherwise, forward the event to the internal throttle.
            let result = call_internal_throttle(core.client.as_mut(), event);
            if result.action() == ThrottleAction::DEFER {
                // The C++ logs NOTIMPLEMENTED when the event cannot proceed
                // speculatively. Nothing else changes, so the Rust has no branch.
                let _can_proceed_speculatively = can_proceed_speculatively(event);
                // Hides the DEFER action and proceeds.
                core.deferred_state = DeferredState::DeferredNotExposed;
                core.pending_event = Event::Nothing;
                return ThrottleCheckResult::new(ThrottleAction::PROCEED);
            }
            result
        }
        DeferredState::DeferredNotExposed => {
            // The internal throttle is still running an asynchronous task.
            // Expose the DEFER, and revisit the event when the task completes.
            core.deferred_state = DeferredState::DeferredExposed;
            core.pending_event = event;
            ThrottleCheckResult::new(ThrottleAction::DEFER)
        }
        DeferredState::DeferredExposed => {
            unreachable!("no event is delivered while a DEFER is exposed")
        }
    }
}

/// `ProcessEvent()` with the state borrowed for the event only.
fn process_locked(core: &RefCell<Core>, event: Event) -> ThrottleCheckResult {
    process_event(&mut core.borrow_mut(), event)
}

/// `CanProceedSpeculatively()`.
fn can_proceed_speculatively(event: Event) -> bool {
    match event {
        Event::Nothing => unreachable!("no event is being processed"),
        Event::WillStartRequest | Event::WillRedirectRequest => true,
        Event::WillFailRequest | Event::WillProcessResponse | Event::WillCommitWithoutUrlLoader => {
            false
        }
    }
}

/// `CallInternalThrottle()`.
fn call_internal_throttle(client: &mut dyn Client, event: Event) -> ThrottleCheckResult {
    match event {
        Event::Nothing => unreachable!("no event is being processed"),
        Event::WillStartRequest => client.will_start_request(),
        Event::WillRedirectRequest => client.will_redirect_request(),
        Event::WillFailRequest => client.will_fail_request(),
        Event::WillProcessResponse => client.will_process_response(),
        Event::WillCommitWithoutUrlLoader => client.will_commit_without_url_loader(),
    }
}

/// What `ResolveDeferredResult` does once the state is updated. The state
/// borrow ends first, so that the callback, `resume` and the registry can run
/// without it.
enum Outcome {
    /// Nothing more to do.
    Nothing,
    /// Run the owner's callback with `proceed` and the result.
    Callback(DeferredResultCallback, bool, Option<ThrottleCheckResult>),
    /// Resume the navigation.
    Resume,
    /// Cancel the deferred navigation with the result.
    Cancel(ThrottleCheckResult),
}

/// `ResolveDeferredResult()`: called when the internal throttle's asynchronous
/// task has finished.
fn resolve_deferred_result(
    core: &Rc<RefCell<Core>>,
    registry: &dyn NavigationThrottleRegistry,
    proceed: bool,
    result: Option<ThrottleCheckResult>,
) {
    // Ensure that `proceed` and `result` are consistent with each other.
    assert!(
        proceed
            || result
                .as_ref()
                .is_some_and(|result| result.action() != ThrottleAction::PROCEED)
    );
    let (outcome, identity) = {
        let mut core = core.borrow_mut();
        let identity = Identity {
            name: core.name,
            callbacks: core.callbacks.clone(),
        };
        let outcome = match core.deferred_state {
            DeferredState::NotDeferred => unreachable!("no DEFER is pending"),
            DeferredState::DeferredNotExposed => {
                // An asynchronous task finished before the next navigation event
                // arrives. Remember the result only if `proceed` is false. If it
                // is true, `result` may hold a value that is to be ignored.
                if !proceed {
                    core.result = result;
                }
                core.deferred_state = DeferredState::NotDeferred;
                Outcome::Nothing
            }
            DeferredState::DeferredExposed => {
                // The asynchronous task finished after the next navigation event
                // arrived, and the runner is suspended.
                core.deferred_state = DeferredState::NotDeferred;
                let mut proceed = proceed;
                let mut result = result;
                if proceed {
                    // Process the pending event again now. `process_event` always
                    // hides the internal DEFER, so it cannot be DEFER here.
                    let pending_event = core.pending_event;
                    let new_result = process_event(&mut core, pending_event);
                    assert_ne!(new_result.action(), ThrottleAction::DEFER);
                    proceed = new_result.action() == ThrottleAction::PROCEED;
                    result = Some(new_result);
                }
                match (proceed, core.deferred_result_callback.clone()) {
                    (true, Some(callback)) => Outcome::Callback(callback, true, None),
                    (true, None) => Outcome::Resume,
                    (false, callback) => {
                        let Some(result) = result else {
                            unreachable!("a result is set when the navigation is not proceeding")
                        };
                        match callback {
                            Some(callback) => Outcome::Callback(callback, false, Some(result)),
                            None => Outcome::Cancel(result),
                        }
                    }
                }
            }
        };
        (outcome, identity)
    };
    match outcome {
        Outcome::Nothing => {}
        Outcome::Callback(callback, proceed, result) => callback(proceed, result),
        Outcome::Resume => resume(&identity, registry),
        Outcome::Cancel(result) => cancel_deferred_navigation(&identity, registry, result),
    }
}

#[cfg(test)]
mod tests;
