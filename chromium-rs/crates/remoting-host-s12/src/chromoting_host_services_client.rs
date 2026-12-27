// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the argument parsing of `remoting/host/chromoting_host_services_client.cc`
//! (`ChromotingHostServicesClient::ParseAgentStatusArgs` and the parsing of the
//! agent state strings).
//!
//! The rest of the class is not ported. It connects to the
//! `ChromotingHostServices` server through the named IPC channel
//! (`named_mojo_ipc_server`), which is in no crate, and it hands out
//! `ChromotingSessionServices` as a pointer to a live mojo `Remote`. The
//! bindings in `chromium-mojom` do not expose the bound interface object, so
//! there is nothing to return from `GetSessionServices` yet.

use chromium_base::command_line::CommandLine;
use chromium_base::strings::string_to_int;
use chromium_proto::remoting::proto::terminal::{
    TerminalControl_AgentInfo, TerminalControl_AgentInfo_AgentState,
};
use remoting_host_s1::base::switches::{
    AGENT_STATUS_SWITCH_NAME, TERMINAL_ID_SWITCH_NAME, TERMINAL_TITLE_SWITCH_NAME,
};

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
