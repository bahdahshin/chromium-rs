// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/chromoting_host_services_client.{h,cc}`, except the
//! default constructors and `ConnectToServer`.
//!
//! The class keeps one mojo connection to the `ChromotingHostServices` server
//! and one `ChromotingSessionServices` connection on top of it. The connection
//! to the server is taken as a closure, which returns the pending remote (or
//! `None` when the server cannot be reached). The environment lookup for
//! `CHROME_REMOTE_DESKTOP_SESSION` is taken as a closure too.
//!
//! `GetSessionServices` returns a stable object, `SessionServicesSlot`. It
//! forwards calls to the bound `Remote` when there is one, and drops them
//! otherwise, which matches the C++ behaviour after a disconnect.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::strings::string_to_int;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::remoting::host::mojom::chromoting_host_services::{
    ChromotingHostServices, ChromotingSessionServices,
};
use chromium_mojom::remoting::host::mojom::common::AgentStatus;
use chromium_mojom::remoting::host::mojom::remote_url_opener::RemoteUrlOpener;
use chromium_mojom::remoting::host::mojom::webauthn_proxy::WebAuthnProxy;
use chromium_proto::remoting::proto::terminal::{
    TerminalControl_AgentInfo, TerminalControl_AgentInfo_AgentState,
};
use remoting_base_s1::constants::CHROME_REMOTE_DESKTOP_SESSION_ENV_VAR;
use remoting_host_s1::base::switches::{
    AGENT_STATUS_SWITCH_NAME, TERMINAL_ID_SWITCH_NAME, TERMINAL_TITLE_SWITCH_NAME,
};
use remoting_host_s2::chromoting_host_services_provider::ChromotingHostServicesProvider;

/// The `ChromotingSessionServices` object that `GetSessionServices` returns.
///
/// It is the same object for the life of the client. Its `Remote` is bound
/// and dropped as the connection comes and goes, so a pointer taken before a
/// disconnect is still valid after a reconnect.
pub struct SessionServicesSlot {
    remote: RefCell<Option<Remote<dyn ChromotingSessionServices>>>,
}

impl SessionServicesSlot {
    fn new() -> Self {
        Self {
            remote: RefCell::new(None),
        }
    }

    fn is_bound(&self) -> bool {
        self.remote.borrow().is_some()
    }

    fn take_remote(&self) -> Option<Remote<dyn ChromotingSessionServices>> {
        self.remote.borrow_mut().take()
    }
}

impl ChromotingSessionServices for SessionServicesSlot {
    fn bind_web_authn_proxy(&self, receiver: PendingReceiver<dyn WebAuthnProxy>) {
        // Without a bound remote the receiver is dropped, which closes its pipe.
        if let Some(remote) = self.remote.borrow().as_ref() {
            remote.call(move |services| services.bind_web_authn_proxy(receiver));
        }
    }

    fn bind_remote_url_opener(&self, receiver: PendingReceiver<dyn RemoteUrlOpener>) {
        if let Some(remote) = self.remote.borrow().as_ref() {
            remote.call(move |services| services.bind_remote_url_opener(receiver));
        }
    }

    fn set_agent_status(
        &self,
        terminal_id: i32,
        agent_status: AgentStatus,
        callback: Box<dyn FnOnce()>,
    ) {
        // Without a bound remote the callback is dropped, as a mojo reply
        // callback is when its pipe closes.
        if let Some(remote) = self.remote.borrow().as_ref() {
            remote.call(move |services| {
                services.set_agent_status(terminal_id, agent_status, callback)
            });
        }
    }
}

/// State that the disconnect handlers of the pipes also reach, so they hold a
/// `Weak` to it.
struct ClientState {
    remote: RefCell<Option<Remote<dyn ChromotingHostServices>>>,
    session_services: SessionServicesSlot,
    disconnect_handler: RefCell<Option<Box<dyn FnOnce()>>>,
}

/// Runs the disconnect handler, which is taken out first so that a callback
/// that sets a new handler does not hold a borrow.
fn run_disconnect_handler(state: &ClientState) {
    let handler = state.disconnect_handler.borrow_mut().take();
    if let Some(handler) = handler {
        handler();
    }
}

/// `ChromotingHostServicesClient::OnDisconnected`.
fn on_disconnected(state: &ClientState) {
    let remote = state.remote.borrow_mut().take();
    drop(remote);
    run_disconnect_handler(state);
}

/// `ChromotingHostServicesClient::OnSessionDisconnected`.
fn on_session_disconnected(state: &ClientState) {
    let remote = state.session_services.take_remote();
    drop(remote);
    run_disconnect_handler(state);
}

/// Maintains connection to a `ChromotingHostServices` server, and provides the
/// `ChromotingHostServices` interface (`ChromotingHostServicesClient`).
pub struct ChromotingHostServicesClient {
    queue: TaskQueue,
    /// `base::Environment::HasVar`.
    has_env_var: Box<dyn Fn(&str) -> bool>,
    /// `ConnectToServerCallback`: `None` when the connection cannot be made.
    connect_to_server: Box<dyn Fn() -> Option<PendingRemote<dyn ChromotingHostServices>>>,
    state: Rc<ClientState>,
}

impl ChromotingHostServicesClient {
    /// `ChromotingHostServicesClient(std::unique_ptr<base::Environment>,
    /// ConnectToServerCallback)`. The pipes are created on `queue`.
    pub fn new(
        queue: TaskQueue,
        has_env_var: Box<dyn Fn(&str) -> bool>,
        connect_to_server: Box<dyn Fn() -> Option<PendingRemote<dyn ChromotingHostServices>>>,
    ) -> Self {
        Self {
            queue,
            has_env_var,
            connect_to_server,
            state: Rc::new(ClientState {
                remote: RefCell::new(None),
                session_services: SessionServicesSlot::new(),
                disconnect_handler: RefCell::new(None),
            }),
        }
    }

    /// `EnsureConnection`: connects to the server unless it is connected.
    fn ensure_connection(&self) -> bool {
        if self.state.remote.borrow().is_some() {
            return true;
        }
        let Some(pending_remote) = (self.connect_to_server)() else {
            // LOG(WARNING) << "Invalid message pipe."
            return false;
        };
        let remote = pending_remote.bind();
        let state = Rc::downgrade(&self.state);
        remote.set_disconnect_handler(move || {
            if let Some(state) = state.upgrade() {
                on_disconnected(&state);
            }
        });
        *self.state.remote.borrow_mut() = Some(remote);
        true
    }

    /// `EnsureSessionServicesBinding`: binds the session services unless they
    /// are bound.
    fn ensure_session_services_binding(&self) -> bool {
        if self.state.session_services.is_bound() {
            return true;
        }
        if cfg!(target_os = "linux") && !(self.has_env_var)(CHROME_REMOTE_DESKTOP_SESSION_ENV_VAR) {
            // LOG(WARNING) << "Current desktop environment is not remotable."
            return false;
        }
        if !self.ensure_connection() {
            return false;
        }
        let (pending_remote, receiver) =
            bindings::pipe::<dyn ChromotingSessionServices>(&self.queue);
        if let Some(remote) = self.state.remote.borrow().as_ref() {
            remote.call(move |services| services.bind_session_services(receiver));
        }
        let remote = pending_remote.bind();
        let state = Rc::downgrade(&self.state);
        remote.set_disconnect_handler(move || {
            if let Some(state) = state.upgrade() {
                on_session_disconnected(&state);
            }
        });
        *self.state.session_services.remote.borrow_mut() = Some(remote);
        true
    }
}

impl ChromotingHostServicesProvider for ChromotingHostServicesClient {
    fn get_session_services(&self) -> Option<&dyn ChromotingSessionServices> {
        if !self.ensure_session_services_binding() {
            return None;
        }
        Some(&self.state.session_services)
    }

    fn set_disconnect_handler(&mut self, disconnect_handler: Box<dyn FnOnce()>) {
        *self.state.disconnect_handler.borrow_mut() = Some(disconnect_handler);
    }
}

/// The arguments to a SetAgentStatus() call, as parsed from the command line
/// (`ChromotingHostServicesClient::AgentStatusArgs`).
#[derive(Clone, Debug, PartialEq)]
pub struct AgentStatusArgs {
    pub terminal_id: i32,
    pub status: TerminalControl_AgentInfo,
}

/// Maps an agent state name to its state (`ParseAgentStateString`).
///
/// `unspecified` has no name, so it is rejected, as in the C++.
fn parse_agent_state_string(state_str: &str) -> Option<TerminalControl_AgentInfo_AgentState> {
    match state_str {
        "authenticating" => Some(TerminalControl_AgentInfo_AgentState::AUTHENTICATING),
        "error" => Some(TerminalControl_AgentInfo_AgentState::ERROR),
        "idle" => Some(TerminalControl_AgentInfo_AgentState::IDLE),
        "initializing" => Some(TerminalControl_AgentInfo_AgentState::INITIALIZING),
        "reviewing" => Some(TerminalControl_AgentInfo_AgentState::REVIEWING),
        "tool_use" => Some(TerminalControl_AgentInfo_AgentState::TOOL_USE),
        "working" => Some(TerminalControl_AgentInfo_AgentState::WORKING),
        _ => None,
    }
}

/// Parses `--agent-status`, `--terminal-title`, and `--terminal-id` switches
/// (`ChromotingHostServicesClient::ParseAgentStatusArgs`).
///
/// Requires `--terminal-id` and at least one of `--agent-status` or
/// `--terminal-title`. Returns `None` if the arguments are invalid. The C++ also
/// returns `nullopt` for a null command line, which here is `None` as well.
pub fn parse_agent_status_args(command_line: Option<&CommandLine>) -> Option<AgentStatusArgs> {
    let command_line = command_line?;
    if !command_line.has_switch(TERMINAL_ID_SWITCH_NAME)
        || (!command_line.has_switch(AGENT_STATUS_SWITCH_NAME)
            && !command_line.has_switch(TERMINAL_TITLE_SWITCH_NAME))
    {
        return None;
    }

    let terminal_id_str = command_line.switch_value(TERMINAL_ID_SWITCH_NAME);
    let terminal_id: i32 = match string_to_int::<i32>(terminal_id_str) {
        Some(terminal_id) if terminal_id >= 0 => terminal_id,
        _ => {
            // LOG(ERROR) << "Invalid --terminal-id: " << terminal_id_str;
            return None;
        }
    };

    let mut state = None;
    if command_line.has_switch(AGENT_STATUS_SWITCH_NAME) {
        let status_arg = command_line.switch_value(AGENT_STATUS_SWITCH_NAME);
        // LOG(ERROR) << "Unknown agent status: " << status_arg;
        state = Some(parse_agent_state_string(status_arg)?);
    }

    let mut status = TerminalControl_AgentInfo::default();
    if let Some(state) = state {
        status.agent_state = Some(state);
    }
    if command_line.has_switch(TERMINAL_TITLE_SWITCH_NAME) {
        status.conversation_title = Some(
            command_line
                .switch_value(TERMINAL_TITLE_SWITCH_NAME)
                .to_string(),
        );
    }
    Some(AgentStatusArgs {
        terminal_id,
        status,
    })
}

#[cfg(test)]
mod client_tests {
    use super::*;
    use std::cell::Cell;

    /// The `ChromotingHostServices` implementation of the test server.
    #[derive(Default)]
    struct FakeHostServices {
        session_services_receivers: RefCell<Vec<PendingReceiver<dyn ChromotingSessionServices>>>,
    }

    impl ChromotingHostServices for FakeHostServices {
        fn bind_session_services(&self, receiver: PendingReceiver<dyn ChromotingSessionServices>) {
            self.session_services_receivers.borrow_mut().push(receiver);
        }
    }

    /// The test server: whether it runs, and the receivers it holds.
    struct ServerState {
        queue: TaskQueue,
        is_server_started: Cell<bool>,
        host_services_receivers: bindings::ReceiverSet<dyn ChromotingHostServices>,
        fake: Rc<FakeHostServices>,
    }

    struct Fixture {
        server: Rc<ServerState>,
        is_crd_session: Rc<Cell<bool>>,
        client: ChromotingHostServicesClient,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let server = Rc::new(ServerState {
                queue: queue.clone(),
                is_server_started: Cell::new(true),
                host_services_receivers: bindings::ReceiverSet::default(),
                fake: Rc::new(FakeHostServices::default()),
            });
            let is_crd_session = Rc::new(Cell::new(true));
            let connect_server = Rc::clone(&server);
            let env_crd = Rc::clone(&is_crd_session);
            let client = ChromotingHostServicesClient::new(
                queue,
                Box::new(move |name| {
                    // base::Environment::HasVar; only the remoting session
                    // variable is set in these tests.
                    name == CHROME_REMOTE_DESKTOP_SESSION_ENV_VAR && env_crd.get()
                }),
                Box::new(move || {
                    if !connect_server.is_server_started.get() {
                        return None;
                    }
                    let (pending_remote, pending_receiver) =
                        bindings::pipe::<dyn ChromotingHostServices>(&connect_server.queue);
                    let target: Rc<dyn ChromotingHostServices> = connect_server.fake.clone();
                    connect_server
                        .host_services_receivers
                        .add(target, pending_receiver);
                    Some(pending_remote)
                }),
            );
            Self {
                server,
                is_crd_session,
                client,
            }
        }

        fn set_crd_session_env_var(&self, is_crd_session: bool) {
            self.is_crd_session.set(is_crd_session);
        }

        /// Runs the queue until the server has received everything sent to it.
        fn wait_for_session_services_bound(&self) {
            self.server.queue.run_until_idle();
        }

        fn session_services_receiver_count(&self) -> usize {
            self.server.fake.session_services_receivers.borrow().len()
        }

        fn host_services_receiver_count(&self) -> usize {
            self.server.host_services_receivers.len()
        }
    }

    #[test]
    fn server_not_running_get_session_services_returns_null() {
        let fixture = Fixture::new();
        fixture.server.is_server_started.set(false);
        assert!(fixture.client.get_session_services().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn not_in_remote_desktop_session_get_session_services_returns_null() {
        let fixture = Fixture::new();
        fixture.set_crd_session_env_var(false);
        assert!(fixture.client.get_session_services().is_none());
    }

    #[test]
    fn call_get_session_services_twice_same_pointer_returned() {
        let fixture = Fixture::new();
        let session_services = fixture
            .client
            .get_session_services()
            .expect("the session services are bound");
        assert_eq!(fixture.host_services_receiver_count(), 1);
        fixture.wait_for_session_services_bound();
        assert_eq!(fixture.session_services_receiver_count(), 1);

        let again = fixture
            .client
            .get_session_services()
            .expect("the session services are still bound");
        assert!(std::ptr::eq(session_services, again));
        assert_eq!(fixture.host_services_receiver_count(), 1);
        assert_eq!(fixture.session_services_receiver_count(), 1);
    }

    #[test]
    fn server_closes_session_host_receiver_disconnect_handler_called() {
        let mut fixture = Fixture::new();
        assert!(fixture.client.get_session_services().is_some());
        fixture.wait_for_session_services_bound();
        assert_eq!(fixture.session_services_receiver_count(), 1);

        let disconnected = Rc::new(Cell::new(false));
        let flag = Rc::clone(&disconnected);
        fixture
            .client
            .set_disconnect_handler(Box::new(move || flag.set(true)));
        fixture.server.host_services_receivers.clear();
        fixture.server.queue.run_until_idle();
        assert!(disconnected.get());
    }

    #[test]
    fn server_closes_session_services_receiver_and_client_reconnects() {
        let mut fixture = Fixture::new();
        assert!(fixture.client.get_session_services().is_some());
        fixture.wait_for_session_services_bound();
        assert_eq!(fixture.session_services_receiver_count(), 1);

        let disconnected = Rc::new(Cell::new(false));
        let flag = Rc::clone(&disconnected);
        fixture
            .client
            .set_disconnect_handler(Box::new(move || flag.set(true)));
        fixture
            .server
            .fake
            .session_services_receivers
            .borrow_mut()
            .clear();
        fixture.server.queue.run_until_idle();
        assert!(disconnected.get());

        assert!(fixture.client.get_session_services().is_some());
        fixture.wait_for_session_services_bound();
        assert_eq!(fixture.session_services_receiver_count(), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_line(switches: &[(&str, &str)]) -> CommandLine {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        for (name, value) in switches {
            command_line.append_switch(name, value);
        }
        command_line
    }

    #[test]
    fn parses_status_title_and_id() {
        // Explicit --agent-status, --terminal-title, and --terminal-id switches.
        let cmd = command_line(&[
            (AGENT_STATUS_SWITCH_NAME, "working"),
            (TERMINAL_TITLE_SWITCH_NAME, "My Title"),
            (TERMINAL_ID_SWITCH_NAME, "3"),
        ]);
        let args = parse_agent_status_args(Some(&cmd)).expect("valid arguments");
        assert_eq!(args.terminal_id, 3);
        assert!(args.status.has_agent_state());
        assert_eq!(
            args.status.agent_state(),
            TerminalControl_AgentInfo_AgentState::WORKING
        );
        assert!(args.status.has_conversation_title());
        assert_eq!(args.status.conversation_title(), "My Title");
    }

    #[test]
    fn parses_status_without_title() {
        // --agent-status and --terminal-id without title.
        let cmd = command_line(&[
            (AGENT_STATUS_SWITCH_NAME, "tool_use"),
            (TERMINAL_ID_SWITCH_NAME, "5"),
        ]);
        let args = parse_agent_status_args(Some(&cmd)).expect("valid arguments");
        assert_eq!(args.terminal_id, 5);
        assert!(args.status.has_agent_state());
        assert_eq!(
            args.status.agent_state(),
            TerminalControl_AgentInfo_AgentState::TOOL_USE
        );
        assert!(!args.status.has_conversation_title());
    }

    #[test]
    fn parses_title_only_update() {
        // Title-only update with --terminal-id.
        let cmd = command_line(&[
            (TERMINAL_TITLE_SWITCH_NAME, "Custom Tab"),
            (TERMINAL_ID_SWITCH_NAME, "7"),
        ]);
        let args = parse_agent_status_args(Some(&cmd)).expect("valid arguments");
        assert_eq!(args.terminal_id, 7);
        assert!(!args.status.has_agent_state());
        assert!(args.status.has_conversation_title());
        assert_eq!(args.status.conversation_title(), "Custom Tab");
    }

    #[test]
    fn missing_terminal_id_is_rejected() {
        let cmd = command_line(&[(AGENT_STATUS_SWITCH_NAME, "idle")]);
        assert_eq!(parse_agent_status_args(Some(&cmd)), None);
    }

    #[test]
    fn invalid_state_or_terminal_id_is_rejected() {
        // "unspecified" has no name in the C++ map.
        let cmd = command_line(&[
            (AGENT_STATUS_SWITCH_NAME, "unspecified"),
            (TERMINAL_ID_SWITCH_NAME, "1"),
        ]);
        assert_eq!(parse_agent_status_args(Some(&cmd)), None);

        let cmd = command_line(&[
            (AGENT_STATUS_SWITCH_NAME, "unknown_state"),
            (TERMINAL_ID_SWITCH_NAME, "1"),
        ]);
        assert_eq!(parse_agent_status_args(Some(&cmd)), None);

        let cmd = command_line(&[
            (AGENT_STATUS_SWITCH_NAME, "1:working"),
            (TERMINAL_ID_SWITCH_NAME, "1"),
        ]);
        assert_eq!(parse_agent_status_args(Some(&cmd)), None);

        let cmd = command_line(&[
            (AGENT_STATUS_SWITCH_NAME, "working"),
            (TERMINAL_ID_SWITCH_NAME, "-1"),
        ]);
        assert_eq!(parse_agent_status_args(Some(&cmd)), None);
    }

    #[test]
    fn null_command_line_is_rejected() {
        assert_eq!(parse_agent_status_args(None), None);
    }
}
