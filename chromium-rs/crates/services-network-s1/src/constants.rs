// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/constants.h` and `constants.cc`.

use chromium_base::command_line::CommandLine;
use chromium_base::token::{SystemRandom, UnguessableToken};
use std::sync::OnceLock;

/// `kDefaultAcceptHeaderValue`.
pub const DEFAULT_ACCEPT_HEADER_VALUE: &str = "*/*";

static NOOP_NETWORK_RESTRICTIONS_ID: OnceLock<UnguessableToken> = OnceLock::new();
static TODO_NETWORK_RESTRICTIONS_ID: OnceLock<UnguessableToken> = OnceLock::new();
static TEST_NETWORK_RESTRICTIONS_ID: OnceLock<UnguessableToken> = OnceLock::new();

/// `CheckBrowserProcess()`. The C++ reads the command line of the current
/// process; here the caller passes it.
///
/// # Panics
///
/// Panics when the command line has a `--type` switch, as the CHECK in C++ does.
fn check_browser_process(command_line: &CommandLine) {
    assert!(
        !command_line.has_switch("type"),
        "This function should only be called in the browser process."
    );
}

/// `GetNoOpNetworkRestrictionsId()`. This is a process-wide value, so it is
/// only for the browser process.
///
/// # Panics
///
/// Panics when `command_line` has a `--type` switch.
pub fn get_noop_network_restrictions_id(command_line: &CommandLine) -> UnguessableToken {
    check_browser_process(command_line);
    *NOOP_NETWORK_RESTRICTIONS_ID.get_or_init(|| UnguessableToken::create(&SystemRandom))
}

/// `GetTODONetworkRestrictionsId()`.
pub fn get_todo_network_restrictions_id() -> UnguessableToken {
    *TODO_NETWORK_RESTRICTIONS_ID.get_or_init(|| UnguessableToken::create(&SystemRandom))
}

/// `GetTestNetworkRestrictionsId()`.
pub fn get_test_network_restrictions_id() -> UnguessableToken {
    *TEST_NETWORK_RESTRICTIONS_ID.get_or_init(|| UnguessableToken::create(&SystemRandom))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_id_is_stable_and_not_todo_or_test() {
        let command_line = CommandLine::from_argv(["browser"]);
        let first = get_noop_network_restrictions_id(&command_line);
        assert_eq!(first, get_noop_network_restrictions_id(&command_line));
        assert_ne!(first, get_todo_network_restrictions_id());
        assert_ne!(first, get_test_network_restrictions_id());
        assert_ne!(
            get_todo_network_restrictions_id(),
            get_test_network_restrictions_id()
        );
    }

    #[test]
    #[should_panic]
    fn noop_id_panics_in_renderer_process() {
        let command_line = CommandLine::from_argv(["renderer", "--type=renderer"]);
        let _ = get_noop_network_restrictions_id(&command_line);
    }

    #[test]
    fn accept_header_default() {
        assert_eq!(DEFAULT_ACCEPT_HEADER_VALUE, "*/*");
    }
}
