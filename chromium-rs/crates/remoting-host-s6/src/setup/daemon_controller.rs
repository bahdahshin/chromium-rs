// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The caller side of the host daemon controller. Ports
//! `remoting/host/setup/daemon_controller.{h,cc}`, except `Create` and
//! `SetHostTypeForSetup`, which are defined in `daemon_controller_linux.cc`.
//!
//! The platform back end is a [`Delegate`]. Its blocking calls run on the
//! delegate task queue, which stands for the background thread of the C++.
//! Requests run one at a time, in the order they were made: the next request
//! starts after the result of the one before it has reached the caller.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::value::Dict;
use remoting_host_s1::host_config::{
    DEPRECATED_HOST_OWNER_EMAIL_CONFIG_PATH, DEPRECATED_XMPP_LOGIN_CONFIG_PATH,
    HOST_ID_CONFIG_PATH, HOST_OWNER_CONFIG_PATH, SERVICE_ACCOUNT_CONFIG_PATH,
    USAGE_STATS_CONSENT_CONFIG_PATH,
};

/// `DaemonController::State`. The values are the ones the web app uses, except
/// that `NOT_INSTALLED` is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Placeholder state for platforms on which the daemon process is not
    /// implemented.
    NotImplemented = 0,
    /// The daemon is installed but not running.
    Stopped = 2,
    /// The daemon process is starting.
    Starting = 3,
    /// The daemon process is running.
    Started = 4,
    /// The daemon process is stopping.
    Stopping = 5,
    /// The state cannot be determined.
    Unknown = 6,
}

/// `DaemonController::AsyncResult`, the result of a completion callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsyncResult {
    Ok = 0,
    /// The operation has failed.
    Failed = 1,
    /// The user has cancelled the action.
    Cancelled = 2,
}

/// `DaemonController::UsageStatsConsent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsageStatsConsent {
    /// Whether crash dump reporting is supported by the host.
    pub supported: bool,
    /// Whether crash dump reporting is allowed by the user.
    pub allowed: bool,
    /// Whether the crash dump reporting is controlled by policy.
    pub set_by_policy: bool,
}

/// `DaemonController::GetConfigCallback`. `None` means the configuration is
/// corrupt or cannot be read. An empty dictionary means it is not configured.
pub type GetConfigCallback = Box<dyn FnOnce(Option<Dict>)>;

/// `DaemonController::CompletionCallback`.
pub type CompletionCallback = Box<dyn FnOnce(AsyncResult)>;

/// `DaemonController::BoolCallback`.
pub type BoolCallback = Box<dyn FnOnce(bool)>;

/// `DaemonController::GetUsageStatsConsentCallback`. The C++ passes the
/// consent by const reference, here it is copied.
pub type GetUsageStatsConsentCallback = Box<dyn FnOnce(UsageStatsConsent)>;

/// `DaemonController::Delegate`: the platform back end. Most of its methods are
/// blocking, and run on the delegate task queue. [`Delegate::get_state`],
/// [`Delegate::check_permission`] and the two flags run on the caller side.
pub trait Delegate {
    /// Returns the installed or running state of the daemon process.
    fn get_state(&mut self) -> State;

    /// Queries the host configuration, with any values that might be security
    /// sensitive still in it. `None` if the configuration is corrupt.
    fn get_config(&mut self) -> Option<Dict>;

    /// Checks that the required OS permissions are granted, asking the user if
    /// needed. Calls `callback` with true if all of them are granted.
    fn check_permission(&mut self, it2me: bool, callback: BoolCallback);

    /// Writes the configuration and starts the daemon. Calls `done` when the
    /// operation is complete.
    fn set_config_and_start(&mut self, config: Dict, consent: bool, done: CompletionCallback);

    /// Updates the host configuration with the values in `config`. The other
    /// values are kept. Calls `done` when the operation is complete.
    fn update_config(&mut self, config: Dict, done: CompletionCallback);

    /// Stops the daemon process. Calls `done` when the operation is complete.
    fn stop(&mut self, done: CompletionCallback);

    /// Returns the user's consent to crash reporting.
    fn get_usage_stats_consent(&mut self) -> UsageStatsConsent;

    /// Returns true if the current process may change the daemon.
    fn is_privileged(&self) -> bool;

    /// Returns true if the host has a multi-process architecture.
    fn is_multi_process(&self) -> bool;
}

/// The state of the request queue, shared by the handles and the requests.
#[derive(Default)]
struct Requests {
    /// True from the time a request is posted to the delegate until its result
    /// has reached the caller.
    servicing_request: bool,
    /// Requests that wait for the one being serviced.
    pending: VecDeque<Box<dyn FnOnce()>>,
}

/// The shared part of the controller, which the requests and callbacks hold.
struct Inner {
    /// The queue on which the public methods are called.
    caller_task_runner: TaskQueue,
    /// The queue that stands for the background thread of the delegate.
    delegate_task_runner: TaskQueue,
    /// The delegate. It is borrowed only for the duration of one call into it.
    delegate: Rc<RefCell<Box<dyn Delegate>>>,
    requests: RefCell<Requests>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // The delegate is deleted on the delegate thread, as in C++. Dropping
        // the last clone there drops the delegate.
        let delegate = Rc::clone(&self.delegate);
        self.delegate_task_runner.post(move || drop(delegate));
    }
}

/// Controls the host daemon. Each handle is a reference to the same controller,
/// as `scoped_refptr` is in C++. The controller is dropped when the last handle
/// is dropped and its requests have run.
#[derive(Clone)]
pub struct DaemonController {
    inner: Rc<Inner>,
}

/// State of a call to [`DaemonController::check_permission`] while the delegate
/// may still be running. See that method.
struct PermissionRelay {
    /// The caller's callback. Taken when it runs.
    callback: Option<BoolCallback>,
    /// True while the delegate call that started the check is running.
    in_delegate: bool,
    /// The answer, if the delegate gave it during its call.
    early: Option<bool>,
}

impl DaemonController {
    /// `UNPRIVILEGED_CONFIG_KEYS`: the configuration keys that
    /// [`DaemonController::get_config`] keeps. The others may be sensitive.
    pub const UNPRIVILEGED_CONFIG_KEYS: &'static [&'static str] = &[
        HOST_ID_CONFIG_PATH,
        SERVICE_ACCOUNT_CONFIG_PATH,
        DEPRECATED_XMPP_LOGIN_CONFIG_PATH,
        USAGE_STATS_CONSENT_CONFIG_PATH,
    ];

    /// The configuration keys that [`DaemonController::update_config`] refuses.
    const READONLY_CONFIG_KEYS: &'static [&'static str] = &[
        HOST_ID_CONFIG_PATH,
        HOST_OWNER_CONFIG_PATH,
        SERVICE_ACCOUNT_CONFIG_PATH,
        DEPRECATED_XMPP_LOGIN_CONFIG_PATH,
        DEPRECATED_HOST_OWNER_EMAIL_CONFIG_PATH,
    ];

    /// Creates a controller for `delegate`. The public methods must be called
    /// on `caller_task_runner`, which is the queue of the current thread in the
    /// C++. The delegate runs on [`DaemonController::delegate_task_runner`],
    /// which the host runs.
    pub fn new(caller_task_runner: TaskQueue, delegate: Box<dyn Delegate>) -> Self {
        Self {
            inner: Rc::new(Inner {
                caller_task_runner,
                delegate_task_runner: TaskQueue::default(),
                delegate: Rc::new(RefCell::new(delegate)),
                requests: RefCell::default(),
            }),
        }
    }

    /// The queue on which the public methods are called.
    pub fn caller_task_runner(&self) -> &TaskQueue {
        &self.inner.caller_task_runner
    }

    /// The queue that runs the delegate. It must be run for any request to
    /// finish.
    pub fn delegate_task_runner(&self) -> &TaskQueue {
        &self.inner.delegate_task_runner
    }

    /// Returns the installed or running state of the daemon process.
    pub fn get_state(&self) -> State {
        self.inner.delegate.borrow_mut().get_state()
    }

    /// Queries the host configuration. `done` is called with the configuration
    /// without the values that might be security sensitive.
    pub fn get_config(&self, done: GetConfigCallback) {
        let wrapped_done: GetConfigCallback = {
            let this = Rc::clone(&self.inner);
            Box::new(move |config| invoke_config_callback_and_schedule_next(&this, done, config))
        };
        let this = Rc::clone(&self.inner);
        service_or_queue_request(
            &self.inner,
            Box::new(move || do_get_config(&this, wrapped_done)),
        );
    }

    /// Checks whether the required OS permissions are granted. The callback is
    /// called with true if they all are.
    pub fn check_permission(&self, it2me: bool, callback: BoolCallback) {
        // The delegate may call `callback` before it returns, while it is
        // borrowed. Such a call is held here, and the callback runs after the
        // borrow ends, so that it may call back into this controller.
        let relay = Rc::new(RefCell::new(PermissionRelay {
            callback: Some(callback),
            in_delegate: true,
            early: None,
        }));
        let forward = Rc::clone(&relay);
        let delegate = Rc::clone(&self.inner.delegate);
        delegate.borrow_mut().check_permission(
            it2me,
            Box::new(move |granted| {
                let mut state = forward.borrow_mut();
                if state.in_delegate {
                    state.early = Some(granted);
                    return;
                }
                let callback = state.callback.take();
                drop(state);
                if let Some(callback) = callback {
                    callback(granted);
                }
            }),
        );
        let early = {
            let mut state = relay.borrow_mut();
            state.in_delegate = false;
            state.early.take()
        };
        if let Some(granted) = early {
            let callback = relay.borrow_mut().callback.take();
            if let Some(callback) = callback {
                callback(granted);
            }
        }
    }

    /// Writes `config` and starts the daemon. `done` is called when the
    /// operation has finished or failed.
    pub fn set_config_and_start(&self, config: Dict, consent: bool, done: CompletionCallback) {
        let wrapped_done: CompletionCallback = {
            let this = Rc::clone(&self.inner);
            Box::new(move |result| {
                invoke_completion_callback_and_schedule_next(&this, done, result)
            })
        };
        let this = Rc::clone(&self.inner);
        service_or_queue_request(
            &self.inner,
            Box::new(move || do_set_config_and_start(&this, config, consent, wrapped_done)),
        );
    }

    /// Updates the host configuration with the values in `config`. A key that
    /// is read-only fails the call at once, and `done` is called with
    /// [`AsyncResult::Failed`] before this returns.
    pub fn update_config(&self, config: Dict, done: CompletionCallback) {
        for key in Self::READONLY_CONFIG_KEYS {
            if config.contains_key(*key) {
                done(AsyncResult::Failed);
                return;
            }
        }
        let wrapped_done: CompletionCallback = {
            let this = Rc::clone(&self.inner);
            Box::new(move |result| {
                invoke_completion_callback_and_schedule_next(&this, done, result)
            })
        };
        let this = Rc::clone(&self.inner);
        service_or_queue_request(
            &self.inner,
            Box::new(move || do_update_config(&this, config, wrapped_done)),
        );
    }

    /// Stops the daemon process. `done` is called when the operation has
    /// finished or failed.
    pub fn stop(&self, done: CompletionCallback) {
        let wrapped_done: CompletionCallback = {
            let this = Rc::clone(&self.inner);
            Box::new(move |result| {
                invoke_completion_callback_and_schedule_next(&this, done, result)
            })
        };
        let this = Rc::clone(&self.inner);
        service_or_queue_request(&self.inner, Box::new(move || do_stop(&this, wrapped_done)));
    }

    /// Gets the user's consent to crash reporting.
    pub fn get_usage_stats_consent(&self, done: GetUsageStatsConsentCallback) {
        let wrapped_done: GetUsageStatsConsentCallback = {
            let this = Rc::clone(&self.inner);
            Box::new(move |consent| invoke_consent_callback_and_schedule_next(&this, done, consent))
        };
        let this = Rc::clone(&self.inner);
        service_or_queue_request(
            &self.inner,
            Box::new(move || do_get_usage_stats_consent(&this, wrapped_done)),
        );
    }

    /// Returns true if the current process may change the daemon.
    pub fn is_privileged(&self) -> bool {
        self.inner.delegate.borrow().is_privileged()
    }

    /// Returns true if the host has a multi-process architecture.
    pub fn is_multi_process(&self) -> bool {
        self.inner.delegate.borrow().is_multi_process()
    }
}

/// `DoGetConfig`: runs on the delegate queue. Removes the keys that are not in
/// [`DaemonController::UNPRIVILEGED_CONFIG_KEYS`], then posts `done` to the
/// caller.
fn do_get_config(this: &Rc<Inner>, done: GetConfigCallback) {
    let config = this.delegate.borrow_mut().get_config().map(|mut config| {
        config.retain(|key, _| DaemonController::UNPRIVILEGED_CONFIG_KEYS.contains(&key.as_str()));
        config
    });
    this.caller_task_runner.post(move || done(config));
}

/// `DoSetConfigAndStart`: runs on the delegate queue.
fn do_set_config_and_start(
    this: &Rc<Inner>,
    config: Dict,
    consent: bool,
    done: CompletionCallback,
) {
    this.delegate
        .borrow_mut()
        .set_config_and_start(config, consent, done);
}

/// `DoUpdateConfig`: runs on the delegate queue.
fn do_update_config(this: &Rc<Inner>, config: Dict, done: CompletionCallback) {
    this.delegate.borrow_mut().update_config(config, done);
}

/// `DoStop`: runs on the delegate queue.
fn do_stop(this: &Rc<Inner>, done: CompletionCallback) {
    this.delegate.borrow_mut().stop(done);
}

/// `DoGetUsageStatsConsent`: runs on the delegate queue. Posts `done` to the
/// caller with the consent.
fn do_get_usage_stats_consent(this: &Rc<Inner>, done: GetUsageStatsConsentCallback) {
    let consent = this.delegate.borrow_mut().get_usage_stats_consent();
    this.caller_task_runner.post(move || done(consent));
}

/// `InvokeCompletionCallbackAndScheduleNext`. The delegate reports its results
/// from the delegate queue, so this always posts to the caller, where it runs
/// `done` and then starts the next request.
fn invoke_completion_callback_and_schedule_next(
    this: &Rc<Inner>,
    done: CompletionCallback,
    result: AsyncResult,
) {
    let caller = this.caller_task_runner.clone();
    let this = Rc::clone(this);
    caller.post(move || {
        done(result);
        on_servicing_done(&this);
    });
}

/// `InvokeConfigCallbackAndScheduleNext`: runs on the caller queue.
fn invoke_config_callback_and_schedule_next(
    this: &Rc<Inner>,
    done: GetConfigCallback,
    config: Option<Dict>,
) {
    done(config);
    on_servicing_done(this);
}

/// `InvokeConsentCallbackAndScheduleNext`: runs on the caller queue.
fn invoke_consent_callback_and_schedule_next(
    this: &Rc<Inner>,
    done: GetUsageStatsConsentCallback,
    consent: UsageStatsConsent,
) {
    done(consent);
    on_servicing_done(this);
}

/// `OnServicingDone`: runs on the caller queue.
fn on_servicing_done(this: &Rc<Inner>) {
    this.requests.borrow_mut().servicing_request = false;
    service_next_request(this);
}

/// `ServiceOrQueueRequest`: starts `request` now, unless another request is
/// being serviced, in which case it waits its turn.
fn service_or_queue_request(this: &Rc<Inner>, request: Box<dyn FnOnce()>) {
    let start_now = {
        let mut requests = this.requests.borrow_mut();
        requests.pending.push_back(request);
        !requests.servicing_request
    };
    if start_now {
        service_next_request(this);
    }
}

/// `ServiceNextRequest`: posts the first pending request to the delegate queue.
fn service_next_request(this: &Rc<Inner>) {
    let next = {
        let mut requests = this.requests.borrow_mut();
        let next = requests.pending.pop_front();
        if next.is_some() {
            requests.servicing_request = true;
        }
        next
    };
    if let Some(request) = next {
        this.delegate_task_runner.post(request);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::value::Value;

    use super::*;

    /// What the fake delegate records and holds. The test reads it between
    /// calls, never while a delegate call runs.
    struct Shared {
        state: State,
        config: Option<Dict>,
        privileged: bool,
        multi_process: bool,
        consent: UsageStatsConsent,
        /// The fake calls the permission callback before it returns.
        sync_permission: bool,
        calls: Vec<&'static str>,
        completions: Vec<CompletionCallback>,
        permissions: Vec<BoolCallback>,
    }

    impl Default for Shared {
        fn default() -> Self {
            Self {
                state: State::Started,
                config: None,
                privileged: true,
                multi_process: false,
                consent: UsageStatsConsent {
                    supported: true,
                    allowed: false,
                    set_by_policy: true,
                },
                sync_permission: false,
                calls: Vec::new(),
                completions: Vec::new(),
                permissions: Vec::new(),
            }
        }
    }

    struct Fake {
        shared: Rc<RefCell<Shared>>,
        dropped: Rc<Cell<bool>>,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            self.dropped.set(true);
        }
    }

    impl Delegate for Fake {
        fn get_state(&mut self) -> State {
            self.shared.borrow().state
        }

        fn get_config(&mut self) -> Option<Dict> {
            let mut shared = self.shared.borrow_mut();
            shared.calls.push("get_config");
            shared.config.clone()
        }

        fn check_permission(&mut self, _it2me: bool, callback: BoolCallback) {
            let sync = {
                let mut shared = self.shared.borrow_mut();
                shared.calls.push("check_permission");
                shared.sync_permission
            };
            if sync {
                callback(true);
            } else {
                self.shared.borrow_mut().permissions.push(callback);
            }
        }

        fn set_config_and_start(
            &mut self,
            _config: Dict,
            _consent: bool,
            done: CompletionCallback,
        ) {
            let mut shared = self.shared.borrow_mut();
            shared.calls.push("set_config_and_start");
            shared.completions.push(done);
        }

        fn update_config(&mut self, _config: Dict, done: CompletionCallback) {
            let mut shared = self.shared.borrow_mut();
            shared.calls.push("update_config");
            shared.completions.push(done);
        }

        fn stop(&mut self, done: CompletionCallback) {
            let mut shared = self.shared.borrow_mut();
            shared.calls.push("stop");
            shared.completions.push(done);
        }

        fn get_usage_stats_consent(&mut self) -> UsageStatsConsent {
            let mut shared = self.shared.borrow_mut();
            shared.calls.push("get_usage_stats_consent");
            shared.consent
        }

        fn is_privileged(&self) -> bool {
            self.shared.borrow().privileged
        }

        fn is_multi_process(&self) -> bool {
            self.shared.borrow().multi_process
        }
    }

    fn make_controller(shared: Rc<RefCell<Shared>>) -> (DaemonController, Rc<Cell<bool>>) {
        let dropped = Rc::new(Cell::new(false));
        let fake = Fake {
            shared,
            dropped: Rc::clone(&dropped),
        };
        let controller = DaemonController::new(TaskQueue::default(), Box::new(fake));
        (controller, dropped)
    }

    /// Runs both queues until neither has work left.
    fn pump(controller: &DaemonController) {
        for _ in 0..4 {
            controller.delegate_task_runner().run_until_idle();
            controller.caller_task_runner().run_until_idle();
        }
    }

    fn take_completion(shared: &Rc<RefCell<Shared>>) -> CompletionCallback {
        shared.borrow_mut().completions.remove(0)
    }

    fn dict(entries: &[(&str, &str)]) -> Dict {
        let mut dict = Dict::new();
        for (key, value) in entries {
            dict.insert((*key).to_string(), Value::from(*value));
        }
        dict
    }

    #[test]
    fn get_config_keeps_only_unprivileged_keys() {
        let shared = Rc::new(RefCell::new(Shared {
            config: Some(dict(&[
                ("host_id", "id"),
                ("host_owner", "owner"),
                ("service_account", "account"),
                ("xmpp_login", "login"),
                ("usage_stats_consent", "yes"),
                ("private_key", "secret"),
                ("host_owner_email", "mail"),
                ("host_name", "name"),
            ])),
            ..Shared::default()
        }));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        let received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        controller.get_config(Box::new(move |config| *sink.borrow_mut() = Some(config)));
        // The request waits for the delegate queue.
        assert!(received.borrow().is_none());
        pump(&controller);

        let config = received.borrow_mut().take().flatten();
        let keys: Vec<String> = config.unwrap_or_default().keys().cloned().collect();
        assert_eq!(
            keys,
            vec![
                "host_id",
                "service_account",
                "usage_stats_consent",
                "xmpp_login"
            ]
        );
        assert_eq!(shared.borrow().calls, vec!["get_config"]);
    }

    #[test]
    fn get_config_passes_none_and_empty_dictionary() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        let received = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&received);
        controller.get_config(Box::new(move |config| sink.borrow_mut().push(config)));
        pump(&controller);
        assert_eq!(received.borrow().as_slice(), &[None]);

        shared.borrow_mut().config = Some(Dict::new());
        let sink = Rc::clone(&received);
        controller.get_config(Box::new(move |config| sink.borrow_mut().push(config)));
        pump(&controller);
        assert_eq!(received.borrow().as_slice(), &[None, Some(Dict::new())]);
    }

    #[test]
    fn update_config_refuses_read_only_key_at_once() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        let received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        controller.update_config(
            dict(&[("host_owner_email", "a@b")]),
            Box::new(move |result| *sink.borrow_mut() = Some(result)),
        );
        // The callback runs before the call returns, and the delegate is not called.
        assert_eq!(*received.borrow(), Some(AsyncResult::Failed));
        pump(&controller);
        assert!(shared.borrow().calls.is_empty());
    }

    #[test]
    fn requests_run_one_at_a_time_in_order() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        let results = Rc::new(RefCell::new(Vec::new()));
        for _ in 0..2 {
            let sink = Rc::clone(&results);
            controller.stop(Box::new(move |result| sink.borrow_mut().push(result)));
        }
        pump(&controller);
        // The second stop waits until the first has reported its result.
        assert_eq!(shared.borrow().calls, vec!["stop"]);
        assert!(results.borrow().is_empty());

        take_completion(&shared)(AsyncResult::Ok);
        pump(&controller);
        assert_eq!(shared.borrow().calls, vec!["stop", "stop"]);
        assert_eq!(results.borrow().as_slice(), &[AsyncResult::Ok]);

        take_completion(&shared)(AsyncResult::Cancelled);
        pump(&controller);
        assert_eq!(
            results.borrow().as_slice(),
            &[AsyncResult::Ok, AsyncResult::Cancelled]
        );
    }

    #[test]
    fn update_config_result_reaches_caller() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        let received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        controller.update_config(
            dict(&[("usage_stats_consent", "yes")]),
            Box::new(move |result| *sink.borrow_mut() = Some(result)),
        );
        pump(&controller);
        assert_eq!(shared.borrow().calls, vec!["update_config"]);
        take_completion(&shared)(AsyncResult::Failed);
        pump(&controller);
        assert_eq!(*received.borrow(), Some(AsyncResult::Failed));
    }

    #[test]
    fn check_permission_callback_may_call_back_into_controller() {
        let shared = Rc::new(RefCell::new(Shared {
            sync_permission: true,
            ..Shared::default()
        }));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        let seen = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&seen);
        let inner = controller.clone();
        controller.check_permission(
            true,
            Box::new(move |granted| *sink.borrow_mut() = Some((granted, inner.get_state()))),
        );
        // The delegate ran the callback before returning, and the callback ran
        // after the delegate was released.
        assert_eq!(*seen.borrow(), Some((true, State::Started)));
    }

    #[test]
    fn check_permission_answer_later_is_passed_on() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        controller.check_permission(
            false,
            Box::new(move |granted| sink.borrow_mut().push(granted)),
        );
        assert!(seen.borrow().is_empty());
        let callback = shared.borrow_mut().permissions.remove(0);
        callback(false);
        assert_eq!(seen.borrow().as_slice(), &[false]);
    }

    #[test]
    fn usage_stats_consent_reaches_caller() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        let received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        controller.get_usage_stats_consent(Box::new(move |consent| {
            *sink.borrow_mut() = Some(consent);
        }));
        pump(&controller);
        assert_eq!(
            *received.borrow(),
            Some(UsageStatsConsent {
                supported: true,
                allowed: false,
                set_by_policy: true,
            })
        );
        assert_eq!(shared.borrow().calls, vec!["get_usage_stats_consent"]);
    }

    #[test]
    fn state_and_flags_come_from_delegate() {
        let shared = Rc::new(RefCell::new(Shared {
            state: State::Stopping,
            privileged: false,
            multi_process: true,
            ..Shared::default()
        }));
        let (controller, _dropped) = make_controller(Rc::clone(&shared));
        assert_eq!(controller.get_state(), State::Stopping);
        assert!(!controller.is_privileged());
        assert!(controller.is_multi_process());
    }

    #[test]
    fn dropping_last_handle_drops_delegate_on_delegate_queue() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let (controller, dropped) = make_controller(Rc::clone(&shared));
        let delegate_queue = controller.delegate_task_runner().clone();
        let second = controller.clone();
        drop(controller);
        assert!(!dropped.get());
        drop(second);
        // The delegate is deleted on the delegate queue, not at once.
        assert!(!dropped.get());
        delegate_queue.run_until_idle();
        assert!(dropped.get());
    }
}
