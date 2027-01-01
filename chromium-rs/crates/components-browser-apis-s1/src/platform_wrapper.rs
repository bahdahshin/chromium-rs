// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/device_signals/core/common/platform_wrapper.h` and its
//! `.cc`.
//!
//! [`PlatformWrapper`] runs commands and checks paths for the device signals
//! collectors, so that tests can replace it. The C++ keeps the instance in a
//! global pointer and a `NoDestructor` default. Here the instance is per
//! thread: [`PlatformWrapper::get`] returns the test instance if one is set,
//! and otherwise the [`SystemPlatformWrapper`].

use std::cell::RefCell;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;

/// `device_signals::PlatformWrapper`.
pub trait PlatformWrapper {
    /// `Execute(command_line, output)`: runs the command and stores its
    /// standard output in `output`. Returns true when the command succeeded.
    fn execute(&self, command_line: &CommandLine, output: &mut String) -> bool;

    /// `PathExists(path)`.
    fn path_exists(&self, path: &Path) -> bool;
}

/// The wrapper that uses the real system: `base::GetAppOutput` and
/// `base::PathExists`.
#[derive(Debug, Default)]
pub struct SystemPlatformWrapper;

/// The argument list of `command_line`, as the command line string would give
/// it: the switches as `--name=value` (or `--name` with an empty value), then
/// the arguments. `chromium_base::command_line` keeps the switches in name
/// order, so they come out sorted by name, where the C++ `argv` keeps the
/// order in which they were appended.
fn argv_of(command_line: &CommandLine) -> Vec<String> {
    let mut argv = Vec::new();
    for (name, value) in command_line.switches() {
        if value.is_empty() {
            argv.push(format!("--{name}"));
        } else {
            argv.push(format!("--{name}={value}"));
        }
    }
    argv.extend(command_line.args().iter().cloned());
    argv
}

impl PlatformWrapper for SystemPlatformWrapper {
    fn execute(&self, command_line: &CommandLine, output: &mut String) -> bool {
        if command_line.program.is_empty() {
            return false;
        }
        match Command::new(&command_line.program)
            .args(argv_of(command_line))
            .output()
        {
            Ok(result) if result.status.success() => {
                *output = String::from_utf8_lossy(&result.stdout).into_owned();
                true
            }
            _ => false,
        }
    }

    fn path_exists(&self, path: &Path) -> bool {
        path.exists()
    }
}

thread_local! {
    static TEST_INSTANCE: RefCell<Option<Rc<dyn PlatformWrapper>>> = const { RefCell::new(None) };
}

impl dyn PlatformWrapper {
    /// `PlatformWrapper::Get()`: the test instance if one is set, and the
    /// system wrapper otherwise.
    pub fn get() -> Rc<dyn PlatformWrapper> {
        if let Some(instance) = TEST_INSTANCE.with(|slot| slot.borrow().clone()) {
            return instance;
        }
        Rc::new(SystemPlatformWrapper)
    }

    /// `PlatformWrapper::SetInstanceForTesting(executor)`. `None` clears the
    /// test instance.
    pub fn set_instance_for_testing(instance: Option<Rc<dyn PlatformWrapper>>) {
        TEST_INSTANCE.with(|slot| *slot.borrow_mut() = instance);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeWrapper;

    impl PlatformWrapper for FakeWrapper {
        fn execute(&self, _command_line: &CommandLine, output: &mut String) -> bool {
            output.push_str("fake");
            true
        }

        fn path_exists(&self, _path: &Path) -> bool {
            true
        }
    }

    #[test]
    fn test_instance_replaces_the_system_wrapper() {
        let fake: Rc<dyn PlatformWrapper> = Rc::new(FakeWrapper);
        <dyn PlatformWrapper>::set_instance_for_testing(Some(fake));
        let wrapper = <dyn PlatformWrapper>::get();
        assert!(wrapper.path_exists(Path::new("/definitely/not/there")));
        <dyn PlatformWrapper>::set_instance_for_testing(None);
    }

    #[test]
    fn argv_has_switches_then_arguments() {
        let mut command_line = CommandLine::from_argv(["tool", "arg"]);
        command_line.append_switch("name", "value");
        command_line.append_switch("flag", "");
        assert_eq!(
            argv_of(&command_line),
            vec![
                "--flag".to_string(),
                "--name=value".to_string(),
                "arg".to_string()
            ]
        );
    }

    #[test]
    fn system_wrapper_reports_a_missing_program_as_failure() {
        let command_line = CommandLine::from_argv([""]);
        let mut output = String::new();
        assert!(!SystemPlatformWrapper.execute(&command_line, &mut output));
        assert!(output.is_empty());
    }
}
