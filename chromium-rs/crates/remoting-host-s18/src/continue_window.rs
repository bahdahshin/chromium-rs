// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/continue_window.{h,cc}`.
//!
//! [`ContinueWindow`] asks the local user whether a session that has run for
//! 30 minutes should be continued. The input of the client is disabled while
//! the window is shown. If the user does not answer within 5 minutes, the
//! session is disconnected. The buttons are enabled 2 seconds after the window
//! is shown, so an early click does not count.
//!
//! The C++ class is a base class: the platform draws the window and implements
//! `ShowUi`, `HideUi` and `SetButtonsEnabled`. Here that part is the trait
//! [`ContinueWindowUi`], which the platform passes to [`ContinueWindow::new`].
//! The UI calls go through a shared `Rc`, so a UI call can reach the window
//! again without a `RefCell` borrow being held.
//!
//! The three `OneShotTimer`s are tasks of the `TaskQueue` given to `new`. A
//! timer that is started again while it runs is restarted, as in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::source_location::SourceLocation;
use remoting_base_s2::source_location_here;
use remoting_host_s2::host_window::HostWindow;
use remoting_host_s9::client_session_control::ClientSessionControl;

/// `kSessionExpirationTimeout`: how long a session runs before the user is asked.
pub const SESSION_EXPIRATION_TIMEOUT: TimeDelta = TimeDelta::from_minutes(30);

/// `kSessionDisconnectTimeout`: how long the window waits for an answer.
pub const SESSION_DISCONNECT_TIMEOUT: TimeDelta = TimeDelta::from_minutes(5);

/// `kInitialActivationDelay`: the time before the buttons are enabled.
pub const INITIAL_ACTIVATION_DELAY: TimeDelta = TimeDelta::from_secs(2);

/// The disconnect reason of `DisconnectSession()`.
const MAX_SESSION_LENGTH_DETAILS: &str = "Maximum session duration has been reached.";

/// The UI of the window, which the platform implements. The C++ methods
/// `ShowUi`, `HideUi` and `SetButtonsEnabled`.
pub trait ContinueWindowUi {
    /// Shows the window.
    fn show_ui(&self);
    /// Hides the window.
    fn hide_ui(&self);
    /// Enables or disables the buttons of the window.
    fn set_buttons_enabled(&self, enabled: bool);
}

/// The part of `ClientSessionControl` that this window calls.
pub trait ContinueSessionControl {
    /// Disables or enables the remote input in the client session.
    fn set_disable_inputs(&mut self, disable_inputs: bool);
    /// Disconnects the client session.
    fn disconnect_session(
        &mut self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    );
}

impl<T: ClientSessionControl + ?Sized> ContinueSessionControl for T {
    fn set_disable_inputs(&mut self, disable_inputs: bool) {
        ClientSessionControl::set_disable_inputs(self, disable_inputs);
    }

    fn disconnect_session(
        &mut self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    ) {
        ClientSessionControl::disconnect_session(self, error, error_details, error_location);
    }
}

/// The three timers of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timer {
    /// `session_expired_timer_`.
    SessionExpired,
    /// `disconnect_timer_`.
    Disconnect,
    /// `activation_delay_timer_`.
    ActivationDelay,
}

#[derive(Default)]
struct State {
    /// `client_session_control_`.
    client_session_control: Option<Weak<RefCell<dyn ContinueSessionControl>>>,
    /// The pending task of `disconnect_timer_`.
    disconnect_timer: Option<TaskId>,
    /// The pending task of `session_expired_timer_`.
    session_expired_timer: Option<TaskId>,
    /// The pending task of `activation_delay_timer_`.
    activation_delay_timer: Option<TaskId>,
}

struct Shared {
    task_queue: TaskQueue,
    ui: Rc<dyn ContinueWindowUi>,
    state: RefCell<State>,
}

impl Shared {
    fn slot(state: &mut State, timer: Timer) -> &mut Option<TaskId> {
        match timer {
            Timer::SessionExpired => &mut state.session_expired_timer,
            Timer::Disconnect => &mut state.disconnect_timer,
            Timer::ActivationDelay => &mut state.activation_delay_timer,
        }
    }

    fn delay(timer: Timer) -> TimeDelta {
        match timer {
            Timer::SessionExpired => SESSION_EXPIRATION_TIMEOUT,
            Timer::Disconnect => SESSION_DISCONNECT_TIMEOUT,
            Timer::ActivationDelay => INITIAL_ACTIVATION_DELAY,
        }
    }

    /// `OneShotTimer::Start()`: starts `timer`, restarting it if it runs.
    fn start_timer(self: &Rc<Self>, timer: Timer) {
        let weak = Rc::downgrade(self);
        let id = self.task_queue.post_delayed(Self::delay(timer), move || {
            if let Some(shared) = weak.upgrade() {
                shared.on_timer_fired(timer);
            }
        });
        let previous = {
            let mut state = self.state.borrow_mut();
            Self::slot(&mut state, timer).replace(id)
        };
        if let Some(previous) = previous {
            self.task_queue.cancel(previous);
        }
    }

    /// `OneShotTimer::Stop()`.
    fn stop_timer(&self, timer: Timer) {
        let previous = {
            let mut state = self.state.borrow_mut();
            Self::slot(&mut state, timer).take()
        };
        if let Some(previous) = previous {
            self.task_queue.cancel(previous);
        }
    }

    /// `OneShotTimer::IsRunning()`.
    fn is_running(&self, timer: Timer) -> bool {
        let mut state = self.state.borrow_mut();
        match *Self::slot(&mut state, timer) {
            Some(id) => self.task_queue.is_pending(id),
            None => false,
        }
    }

    /// The client session, if it still exists.
    fn client(&self) -> Option<Rc<RefCell<dyn ContinueSessionControl>>> {
        let weak = self.state.borrow().client_session_control.clone();
        weak.and_then(|weak| weak.upgrade())
    }

    fn on_timer_fired(self: &Rc<Self>, timer: Timer) {
        // A timer that has run is no longer running.
        {
            let mut state = self.state.borrow_mut();
            Self::slot(&mut state, timer).take();
        }
        match timer {
            Timer::SessionExpired => self.on_session_expired(),
            Timer::Disconnect => self.disconnect_session(),
            Timer::ActivationDelay => self.ui.set_buttons_enabled(true),
        }
    }

    /// `OnSessionExpired()`.
    fn on_session_expired(self: &Rc<Self>) {
        let Some(client) = self.client() else {
            return;
        };
        // Stop the remote input while the Continue window is shown.
        client.borrow_mut().set_disable_inputs(true);
        // Show the Continue window and wait for the local user input.
        self.ui.show_ui();
        self.ui.set_buttons_enabled(false);
        self.start_timer(Timer::Disconnect);
        self.start_timer(Timer::ActivationDelay);
    }

    /// `DisconnectSession()`, without the activation check.
    fn disconnect_session(&self) {
        self.stop_timer(Timer::Disconnect);
        if let Some(client) = self.client() {
            client.borrow_mut().disconnect_session(
                ErrorCode::MaxSessionLength,
                MAX_SESSION_LENGTH_DETAILS,
                &source_location_here!(),
            );
        }
    }
}

/// `ContinueWindow`.
pub struct ContinueWindow {
    shared: Rc<Shared>,
}

impl ContinueWindow {
    /// The constructor. The UI is `ui`, and the timers run on `task_queue`.
    pub fn new(task_queue: TaskQueue, ui: Rc<dyn ContinueWindowUi>) -> Self {
        Self {
            shared: Rc::new(Shared {
                task_queue,
                ui,
                state: RefCell::new(State::default()),
            }),
        }
    }

    /// `ContinueSession()`: resumes the paused client session. Ignored during the
    /// activation delay.
    pub fn continue_session(&self) {
        let shared = &self.shared;
        if shared.is_running(Timer::ActivationDelay) {
            return;
        }
        shared.stop_timer(Timer::Disconnect);
        let Some(client) = shared.client() else {
            return;
        };
        // Hide the Continue window and resume the session.
        shared.ui.hide_ui();
        client.borrow_mut().set_disable_inputs(false);
        shared.start_timer(Timer::SessionExpired);
    }

    /// `DisconnectSession()`: disconnects the client session. Ignored during the
    /// activation delay.
    pub fn disconnect_session(&self) {
        if self.shared.is_running(Timer::ActivationDelay) {
            return;
        }
        self.shared.disconnect_session();
    }
}

impl HostWindow for ContinueWindow {
    type ClientSessionControl = RefCell<dyn ContinueSessionControl>;

    /// `Start()`: records the client session and starts the expiration timer.
    fn start(&mut self, client_session_control: Weak<RefCell<dyn ContinueSessionControl>>) {
        debug_assert!(self.shared.state.borrow().client_session_control.is_none());
        debug_assert!(client_session_control.upgrade().is_some());
        self.shared.state.borrow_mut().client_session_control = Some(client_session_control);
        self.shared.start_timer(Timer::SessionExpired);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use remoting_base_s2::protocol::errors::ErrorCode;
    use remoting_base_s2::source_location::SourceLocation;
    use remoting_host_s2::host_window::HostWindow;

    use super::{ContinueSessionControl, ContinueWindow, ContinueWindowUi};

    /// Records the calls of the window UI, in order.
    #[derive(Default)]
    struct FakeUi {
        calls: RefCell<Vec<&'static str>>,
        buttons_enabled: RefCell<Vec<bool>>,
    }

    impl FakeUi {
        fn take_calls(&self) -> Vec<&'static str> {
            std::mem::take(&mut *self.calls.borrow_mut())
        }
    }

    impl ContinueWindowUi for FakeUi {
        fn show_ui(&self) {
            self.calls.borrow_mut().push("show");
        }

        fn hide_ui(&self) {
            self.calls.borrow_mut().push("hide");
        }

        fn set_buttons_enabled(&self, enabled: bool) {
            self.calls.borrow_mut().push(if enabled {
                "buttons_enabled"
            } else {
                "buttons_disabled"
            });
            self.buttons_enabled.borrow_mut().push(enabled);
        }
    }

    /// `MockClientSessionControl`: records the calls on the session.
    #[derive(Default)]
    struct FakeClientSessionControl {
        disable_inputs: Vec<bool>,
        disconnects: Vec<ErrorCode>,
    }

    impl ContinueSessionControl for FakeClientSessionControl {
        fn set_disable_inputs(&mut self, disable_inputs: bool) {
            self.disable_inputs.push(disable_inputs);
        }

        fn disconnect_session(
            &mut self,
            error: ErrorCode,
            _error_details: &str,
            _error_location: &SourceLocation,
        ) {
            self.disconnects.push(error);
        }
    }

    struct Fixture {
        queue: TaskQueue,
        ui: Rc<FakeUi>,
        window: ContinueWindow,
        client: Rc<RefCell<FakeClientSessionControl>>,
        // The session is kept alive by the test, since the window holds a Weak.
        _client_dyn: Rc<RefCell<dyn ContinueSessionControl>>,
    }

    fn setup() -> Fixture {
        let queue = TaskQueue::default();
        let ui = Rc::new(FakeUi::default());
        let mut window = ContinueWindow::new(queue.clone(), ui.clone());
        let client = Rc::new(RefCell::new(FakeClientSessionControl::default()));
        let client_dyn: Rc<RefCell<dyn ContinueSessionControl>> = client.clone();
        window.start(Rc::downgrade(&client_dyn));
        Fixture {
            queue,
            ui,
            window,
            client,
            _client_dyn: client_dyn,
        }
    }

    fn forward(queue: &TaskQueue, delta: TimeDelta) {
        queue.fast_forward_by(delta);
    }

    /// Runs the 30 minutes of the session, so that the window is shown with the
    /// buttons disabled.
    fn expire_session(fixture: &Fixture) {
        forward(&fixture.queue, TimeDelta::from_minutes(30));
        assert_eq!(fixture.client.borrow().disable_inputs, vec![true]);
        assert_eq!(fixture.ui.take_calls(), vec!["show", "buttons_disabled"]);
    }

    #[test]
    fn show_ui_and_disable_inputs_on_session_expired() {
        let fixture = setup();
        expire_session(&fixture);
    }

    #[test]
    fn continue_session_resumes_inputs_and_restarts_timer() {
        let fixture = setup();
        expire_session(&fixture);

        forward(&fixture.queue, TimeDelta::from_secs(2));
        assert_eq!(fixture.ui.take_calls(), vec!["buttons_enabled"]);

        fixture.window.continue_session();
        assert_eq!(fixture.ui.take_calls(), vec!["hide"]);
        assert_eq!(fixture.client.borrow().disable_inputs, vec![true, false]);

        // The session expires again after another 30 minutes.
        forward(&fixture.queue, TimeDelta::from_minutes(30));
        assert_eq!(
            fixture.client.borrow().disable_inputs,
            vec![true, false, true]
        );
        assert_eq!(fixture.ui.take_calls(), vec!["show", "buttons_disabled"]);
    }

    #[test]
    fn disconnect_session_disconnects_client() {
        let fixture = setup();
        expire_session(&fixture);
        forward(&fixture.queue, TimeDelta::from_secs(2));
        fixture.ui.take_calls();

        fixture.window.disconnect_session();
        assert_eq!(
            fixture.client.borrow().disconnects,
            vec![ErrorCode::MaxSessionLength]
        );
    }

    #[test]
    fn disconnects_on_timeout_without_user_response() {
        let fixture = setup();
        expire_session(&fixture);
        forward(&fixture.queue, TimeDelta::from_secs(2));
        fixture.ui.take_calls();

        forward(&fixture.queue, TimeDelta::from_minutes(5));
        assert_eq!(
            fixture.client.borrow().disconnects,
            vec![ErrorCode::MaxSessionLength]
        );
    }

    #[test]
    fn activation_delay_blocks_early_user_actions() {
        let fixture = setup();
        expire_session(&fixture);

        // Before the delay expires (1 second in), user actions are ignored.
        forward(&fixture.queue, TimeDelta::from_secs(1));
        fixture.window.continue_session();
        fixture.window.disconnect_session();
        assert!(fixture.ui.take_calls().is_empty());
        assert_eq!(fixture.client.borrow().disable_inputs, vec![true]);
        assert!(fixture.client.borrow().disconnects.is_empty());

        // Once the 2-second delay expires, the buttons are enabled and the
        // action succeeds.
        forward(&fixture.queue, TimeDelta::from_secs(1));
        assert_eq!(fixture.ui.take_calls(), vec!["buttons_enabled"]);
        fixture.window.continue_session();
        assert_eq!(fixture.ui.take_calls(), vec!["hide"]);
        assert_eq!(fixture.client.borrow().disable_inputs, vec![true, false]);
    }

    #[test]
    fn activation_delay_blocks_early_disconnect() {
        let fixture = setup();
        expire_session(&fixture);

        // An early disconnect during the activation delay is ignored.
        forward(&fixture.queue, TimeDelta::from_secs(1));
        fixture.window.disconnect_session();
        assert!(fixture.client.borrow().disconnects.is_empty());

        // Once the 2-second delay expires, the disconnect succeeds.
        forward(&fixture.queue, TimeDelta::from_secs(1));
        fixture.ui.take_calls();
        fixture.window.disconnect_session();
        assert_eq!(
            fixture.client.borrow().disconnects,
            vec![ErrorCode::MaxSessionLength]
        );
    }

    #[test]
    fn no_action_after_session_is_gone() {
        let queue = TaskQueue::default();
        let ui = Rc::new(FakeUi::default());
        let mut window = ContinueWindow::new(queue.clone(), ui.clone());
        {
            let client = Rc::new(RefCell::new(FakeClientSessionControl::default()));
            let client_dyn: Rc<RefCell<dyn ContinueSessionControl>> = client.clone();
            window.start(Rc::downgrade(&client_dyn));
        }
        forward(&queue, TimeDelta::from_minutes(30));
        assert!(ui.take_calls().is_empty());
        window.disconnect_session();
    }
}
