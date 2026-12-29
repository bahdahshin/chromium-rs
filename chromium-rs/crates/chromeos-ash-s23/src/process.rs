// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The process-wide state that the C++ reads through `base::CommandLine::
//! ForCurrentProcess()`. It is per thread here, so that tests on several
//! threads do not change each other's switches.

use std::cell::RefCell;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::metrics::Histograms;

thread_local! {
    static COMMAND_LINE: RefCell<Option<CommandLine>> = const { RefCell::new(None) };
}

/// The command line of this thread. The first use starts from the arguments
/// of the process, as `CommandLine::ForCurrentProcess` does.
pub fn command_line_for_current_process() -> CommandLine {
    COMMAND_LINE.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                let arguments: Vec<String> = std::env::args_os()
                    .map(|argument| argument.to_string_lossy().into_owned())
                    .collect();
                CommandLine::from_argv(arguments.iter().map(String::as_str))
            })
            .clone()
    })
}

/// Replaces the command line of this thread. Used by tests, which add their
/// switches before the code under test reads them.
pub fn set_command_line_for_current_process(command_line: CommandLine) {
    COMMAND_LINE.with(|cell| *cell.borrow_mut() = Some(command_line));
}

thread_local! {
    static FEATURE_LIST: RefCell<Option<FeatureList>> = const { RefCell::new(None) };
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// `base::FeatureList::GetInstance()` with `IsEnabled`. The feature is off when
/// there is no feature list on this thread.
pub fn feature_enabled_for_current_process(feature: &Feature) -> bool {
    FEATURE_LIST.with(|cell| {
        cell.borrow()
            .as_ref()
            .is_some_and(|features| features.is_enabled(feature))
    })
}

/// Replaces the feature list of this thread. `None` is no feature list.
pub fn set_feature_list_for_current_process(feature_list: Option<FeatureList>) {
    FEATURE_LIST.with(|cell| *cell.borrow_mut() = feature_list);
}

/// The histograms that the code records to. Clones share the samples.
pub fn histograms_for_current_process() -> Histograms {
    HISTOGRAMS.with(|cell| cell.borrow().clone())
}

thread_local! {
    static RUNNING_ON_CHROMEOS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `base::SysInfo::IsRunningOnChromeOS`. False on Linux unless a test sets it
/// with [`set_running_on_chromeos`].
pub fn is_running_on_chromeos() -> bool {
    RUNNING_ON_CHROMEOS.with(std::cell::Cell::get)
}

/// Sets what [`is_running_on_chromeos`] returns on this thread. Used by tests,
/// as `ScopedChromeOSVersionInfo` does in C++.
pub fn set_running_on_chromeos(running: bool) {
    RUNNING_ON_CHROMEOS.with(|cell| cell.set(running));
}
