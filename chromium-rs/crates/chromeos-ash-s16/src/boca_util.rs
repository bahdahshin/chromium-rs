// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/util.{h,cc}`. The header is in no
//! crate, and `BocaRequest` needs the functions.

use chromium_base::command_line::CommandLine;

use crate::channel_info::get_channel;
use crate::version_info_channel::Channel;

/// The production server of the School Tools API.
const SCHOOL_TOOLS_API_BASE_PROD_URL: &str = "https://schooltools-pa.googleapis.com";
/// The switch that gives the server of a test environment.
const SCHOOL_TOOLS_SERVER_SWITCH: &str = "st-server";

/// The command line of this process. `base::CommandLine::ForCurrentProcess`
/// starts from the arguments of the process, and so does this.
fn command_line_for_current_process() -> CommandLine {
    let arguments: Vec<String> = std::env::args_os()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    CommandLine::from_argv(arguments.iter().map(String::as_str))
}

/// Whether this is a test environment: the channel is neither stable nor beta,
/// and the server switch is given.
pub fn is_test_environment() -> bool {
    let channel = get_channel();
    channel != Channel::Stable
        && channel != Channel::Beta
        && command_line_for_current_process().has_switch(SCHOOL_TOOLS_SERVER_SWITCH)
}

/// The base URL of the School Tools API: the value of the server switch in a
/// test environment, else the production server.
pub fn get_school_tools_url() -> String {
    if is_test_environment() {
        command_line_for_current_process()
            .switch_value(SCHOOL_TOOLS_SERVER_SWITCH)
            .to_string()
    } else {
        SCHOOL_TOOLS_API_BASE_PROD_URL.to_string()
    }
}
