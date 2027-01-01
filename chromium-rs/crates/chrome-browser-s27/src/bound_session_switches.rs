// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/signin/bound_session_credentials/bound_session_switches.{h,cc}`.
//!
//! Command line flags that help manual testing of the device bound session
//! credentials feature. The C++ reads `CommandLine::ForCurrentProcess()`. Here
//! the command line is passed in.

use chrome_browser_s7::bound_session_refresh_cookie_fetcher::RefreshResult;
use chromium_base::command_line::CommandLine;
use chromium_base::time::TimeDelta;

/// Used to add an artificial delay to the cookie rotation request. Its value is
/// the delay in milliseconds.
pub const COOKIE_ROTATION_DELAY: &str = "bound-session-cookie-rotation-delay";

/// Used to simulate the cookie rotation network request response. Its value is
/// the number of the `RefreshResult` to simulate. This should be used to simulate
/// error cases, not success: success (`0`) does not set bound cookies.
pub const COOKIE_ROTATION_RESULT: &str = "bound-session-cookie-rotation-result";

/// `GetSizeTValueIfSetByCommandLineFlag`: the value of the switch, if the switch
/// is set and its value is a `size_t`.
fn get_size_t_value_if_set_by_command_line_flag(
    command_line: &CommandLine,
    switch_key: &str,
) -> Option<usize> {
    if command_line.has_switch(switch_key) {
        command_line.switch_value(switch_key).parse().ok()
    } else {
        None
    }
}

/// Returns the delay of [`COOKIE_ROTATION_DELAY`], if it is set on the command
/// line.
pub fn get_cookie_rotation_delay_if_set_by_command_line(
    command_line: &CommandLine,
) -> Option<TimeDelta> {
    get_size_t_value_if_set_by_command_line_flag(command_line, COOKIE_ROTATION_DELAY)
        // `base::Milliseconds` saturates a value that does not fit in `int64_t`,
        // and so does `TimeDelta::from_millis`.
        .map(|value| TimeDelta::from_millis(i64::try_from(value).unwrap_or(i64::MAX)))
}

/// The `RefreshResult` values in the order of the C++ enum, so that the index is
/// the value.
const REFRESH_RESULTS: [RefreshResult; 9] = [
    RefreshResult::Success,
    RefreshResult::ConnectionError,
    RefreshResult::ServerTransientError,
    RefreshResult::ServerPersistentError,
    RefreshResult::ServerUnexpectedResponse,
    RefreshResult::ChallengeRequiredUnexpectedFormat,
    RefreshResult::ChallengeRequiredLimitExceeded,
    RefreshResult::SignChallengeFailed,
    RefreshResult::ChallengeRequiredSessionIdMismatch,
];

/// Returns the `RefreshResult` of [`COOKIE_ROTATION_RESULT`], if it is set on the
/// command line and its value is a valid result.
pub fn get_cookie_rotation_result_if_set_by_command_line(
    command_line: &CommandLine,
) -> Option<RefreshResult> {
    let value = get_size_t_value_if_set_by_command_line_flag(command_line, COOKIE_ROTATION_RESULT)?;
    if value > RefreshResult::MAX_VALUE as usize {
        return None;
    }
    REFRESH_RESULTS.get(value).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_line(switches: &[&str]) -> CommandLine {
        CommandLine::from_argv(switches.iter().copied())
    }

    #[test]
    fn delay_is_read_in_milliseconds() {
        let line = command_line(&["chrome", "--bound-session-cookie-rotation-delay=1500"]);
        assert_eq!(
            Some(TimeDelta::from_millis(1500)),
            get_cookie_rotation_delay_if_set_by_command_line(&line)
        );
        let unset = command_line(&["chrome"]);
        assert_eq!(
            None,
            get_cookie_rotation_delay_if_set_by_command_line(&unset)
        );
        let bad = command_line(&["chrome", "--bound-session-cookie-rotation-delay=-5"]);
        assert_eq!(None, get_cookie_rotation_delay_if_set_by_command_line(&bad));
    }

    #[test]
    fn huge_delay_saturates_like_base_milliseconds() {
        let line = command_line(&[
            "chrome",
            "--bound-session-cookie-rotation-delay=18446744073709551615",
        ]);
        assert_eq!(
            Some(TimeDelta::from_micros(i64::MAX)),
            get_cookie_rotation_delay_if_set_by_command_line(&line)
        );
    }

    #[test]
    fn result_must_be_a_valid_value() {
        let line = command_line(&["chrome", "--bound-session-cookie-rotation-result=8"]);
        assert_eq!(
            Some(RefreshResult::ChallengeRequiredSessionIdMismatch),
            get_cookie_rotation_result_if_set_by_command_line(&line)
        );
        let line = command_line(&["chrome", "--bound-session-cookie-rotation-result=7"]);
        assert_eq!(
            Some(RefreshResult::SignChallengeFailed),
            get_cookie_rotation_result_if_set_by_command_line(&line)
        );
        let line = command_line(&["chrome", "--bound-session-cookie-rotation-result=9"]);
        assert_eq!(
            None,
            get_cookie_rotation_result_if_set_by_command_line(&line)
        );
        let line = command_line(&["chrome", "--bound-session-cookie-rotation-result=x"]);
        assert_eq!(
            None,
            get_cookie_rotation_result_if_set_by_command_line(&line)
        );
    }
}
