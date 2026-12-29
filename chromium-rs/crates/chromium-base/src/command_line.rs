// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::CommandLine`, for Linux.

use crate::strings::trim_ascii_whitespace;
use std::collections::BTreeMap;

/// The program, switches such as `--name=value`, and other arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandLine {
    pub program: String,
    switches: BTreeMap<String, String>,
    args: Vec<String>,
}

impl CommandLine {
    /// The first item is the program. After `--`, everything is an argument.
    pub fn from_argv<'a>(argv: impl IntoIterator<Item = &'a str>) -> Self {
        let mut argv = argv.into_iter();
        let mut line = Self {
            program: trim_ascii_whitespace(argv.next().unwrap_or_default()).to_owned(),
            ..Self::default()
        };
        let mut parse_switches = true;
        for item in argv {
            let item = trim_ascii_whitespace(item);
            // Only the first "--" has a meaning. Later ones are arguments.
            if parse_switches && item == "--" {
                parse_switches = false;
                continue;
            }
            // C++ takes one dash or two, but does not take "-" or "--".
            let switch = item.strip_prefix("--").or_else(|| item.strip_prefix('-'));
            match switch.filter(|s| parse_switches && !s.is_empty()) {
                Some(switch) => {
                    let (name, value) = switch.split_once('=').unwrap_or((switch, ""));
                    line.append_switch(name, value);
                }
                None => line.args.push(item.to_owned()),
            }
        }
        line
    }
    pub fn has_switch(&self, name: &str) -> bool {
        self.switches.contains_key(name)
    }
    /// `GetSwitchValueASCII()`: empty if there is no such switch.
    pub fn switch_value(&self, name: &str) -> &str {
        self.switches.get(name).map_or("", String::as_str)
    }
    /// Replaces an earlier value. Pass an empty value for a plain switch.
    pub fn append_switch(&mut self, name: &str, value: &str) {
        self.switches.insert(name.to_owned(), value.to_owned());
    }
    pub fn remove_switch(&mut self, name: &str) {
        self.switches.remove(name);
    }
    pub fn switches(&self) -> &BTreeMap<String, String> {
        &self.switches
    }
    pub fn args(&self) -> &[String] {
        &self.args
    }
    pub fn append_arg(&mut self, value: &str) {
        self.args.push(value.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_switches_and_arguments() {
        let line =
            CommandLine::from_argv(["p", "--a=b=c", "-d", "e", "-", "--a=2", "--", "--f", "--"]);
        assert_eq!("p", line.program);
        assert_eq!("2", line.switch_value("a"));
        assert!(line.has_switch("d") && !line.has_switch("f"));
        assert_eq!("", line.switch_value("d"));
        assert_eq!(["e", "-", "--f", "--"], line.args());
    }
}
