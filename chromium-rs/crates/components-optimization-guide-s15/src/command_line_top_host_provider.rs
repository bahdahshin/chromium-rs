// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/command_line_top_host_provider.{h,cc}`.
//!
//! The C++ reads `base::CommandLine::ForCurrentProcess()`. Here the command
//! line is passed in, so that tests do not share state.

use chromium_base::command_line::CommandLine;
use chromium_base::strings::trim_ascii_whitespace;

use components_optimization_guide_s2::top_host_provider::TopHostProvider;

/// `kFetchHintsOverrideSwitch`.
pub const FETCH_HINTS_OVERRIDE_SWITCH: &str = "optimization-guide-fetch-hints-override";

/// `CommandLineTopHostProvider`: returns the hosts given on the command line.
#[derive(Debug)]
pub struct CommandLineTopHostProvider {
    top_hosts: Vec<Vec<u8>>,
}

/// `ParseHintsFetchOverrideFromCommandLine()`: the hosts of the switch, split
/// at commas. Whitespace around each host is trimmed and empty entries are
/// skipped. `None` if the switch is absent or no host is left.
fn parse_hints_fetch_override_from_command_line(
    command_line: &CommandLine,
) -> Option<Vec<Vec<u8>>> {
    if !command_line.has_switch(FETCH_HINTS_OVERRIDE_SWITCH) {
        return None;
    }
    let override_hosts_value = command_line.switch_value(FETCH_HINTS_OVERRIDE_SWITCH);
    let hosts: Vec<Vec<u8>> = override_hosts_value
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|host| !host.is_empty())
        .map(|host| host.as_bytes().to_vec())
        .collect();
    if hosts.is_empty() {
        return None;
    }
    Some(hosts)
}

impl CommandLineTopHostProvider {
    /// `CreateIfEnabled()`: a provider if the switch names at least one host,
    /// else `None`.
    pub fn create_if_enabled(command_line: &CommandLine) -> Option<Self> {
        parse_hints_fetch_override_from_command_line(command_line)
            .map(|top_hosts| Self { top_hosts })
    }
}

impl TopHostProvider for CommandLineTopHostProvider {
    /// `GetTopHosts()`: returns a copy of the hosts.
    fn get_top_hosts(&mut self) -> Vec<Vec<u8>> {
        self.top_hosts.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_line_with(value: Option<&str>) -> CommandLine {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        if let Some(value) = value {
            command_line.append_switch(FETCH_HINTS_OVERRIDE_SWITCH, value);
        }
        command_line
    }

    #[test]
    fn does_not_create_if_flag_not_enabled() {
        assert!(CommandLineTopHostProvider::create_if_enabled(&command_line_with(None)).is_none());
    }

    #[test]
    fn does_not_create_if_switch_enabled_but_no_hosts() {
        let command_line = command_line_with(Some(""));
        assert!(CommandLineTopHostProvider::create_if_enabled(&command_line).is_none());
    }

    #[test]
    fn create_if_flag_enabled_and_has_hosts() {
        let command_line = command_line_with(Some("whatever.com"));
        assert!(CommandLineTopHostProvider::create_if_enabled(&command_line).is_some());
    }

    #[test]
    fn get_top_hosts_max_less_than_provided_size_returns_everything() {
        let command_line = command_line_with(Some("whatever.com"));
        let mut provider = CommandLineTopHostProvider::create_if_enabled(&command_line)
            .expect("provider is created when a host is given");
        let top_hosts = provider.get_top_hosts();
        assert_eq!(1, top_hosts.len());
        assert_eq!(b"whatever.com".to_vec(), top_hosts[0]);
    }

    #[test]
    fn get_top_hosts_max_greater_than_total_vector_size_returns_first_n() {
        let command_line = command_line_with(Some("whatever.com, whatever-2.com, ,"));
        let mut provider = CommandLineTopHostProvider::create_if_enabled(&command_line)
            .expect("provider is created when a host is given");
        let top_hosts = provider.get_top_hosts();
        assert_eq!(2, top_hosts.len());
        assert_eq!(b"whatever.com".to_vec(), top_hosts[0]);
        assert_eq!(b"whatever-2.com".to_vec(), top_hosts[1]);
    }
}
