// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/constants/chromeos_switches.{h,cc}`: the command-line
//! switches that ash-chrome and lacros-chrome share.

use chromium_base::command_line::CommandLine;
use chromium_base::time::Time;

/// `kGeminiAppPreinstallActivationTimeThreshold`. The activation time threshold
/// of the Gemini app, used in tests only.
pub const GEMINI_APP_PREINSTALL_ACTIVATION_TIME_THRESHOLD: &str =
    "gemini-app-preinstall-activation-time-threshold";

/// `kMahiRestrictionsOverride`. Overrides the age and country restrictions of
/// Mahi in tests.
pub const MAHI_RESTRICTIONS_OVERRIDE: &str = "mahi-restrictions-override";

/// `GetGeminiAppPreinstallActivationTimeThreshold()`.
///
/// The C++ reads the process-wide command line and parses the switch with
/// `base::Time::FromUTCString`. chromium-base has neither a process-wide command
/// line nor that parser, so the caller passes the command line and the parser:
/// `command_line` is the switch source, and `parse_utc` parses the text as a UTC
/// date, returning `None` when it is not one. Returns `None` when the parser
/// rejects the value, which includes an absent switch (the value is empty).
pub fn get_gemini_app_preinstall_activation_time_threshold(
    command_line: &CommandLine,
    parse_utc: impl FnOnce(&str) -> Option<Time>,
) -> Option<Time> {
    parse_utc(command_line.switch_value(GEMINI_APP_PREINSTALL_ACTIVATION_TIME_THRESHOLD))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A fake parser that accepts exactly one date, 2025-06-01 00:00 UTC, and
    // nothing else. Its time is 1748736000 seconds after the Unix epoch.
    fn fake_parse_utc(text: &str) -> Option<Time> {
        if text == "2025-06-01 00:00:00" {
            Some(Time::from_time_t(1_748_736_000))
        } else {
            None
        }
    }

    #[test]
    fn threshold_is_parsed_from_the_switch() {
        let line = CommandLine::from_argv([
            "chrome",
            "--gemini-app-preinstall-activation-time-threshold=2025-06-01 00:00:00",
        ]);
        assert_eq!(
            get_gemini_app_preinstall_activation_time_threshold(&line, fake_parse_utc),
            Some(Time::from_time_t(1_748_736_000))
        );
    }

    #[test]
    fn absent_switch_gives_none() {
        // The value is empty, which the parser rejects.
        let line = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            get_gemini_app_preinstall_activation_time_threshold(&line, fake_parse_utc),
            None
        );
    }

    #[test]
    fn unparsable_switch_gives_none() {
        let line = CommandLine::from_argv([
            "chrome",
            "--gemini-app-preinstall-activation-time-threshold=yesterday",
        ]);
        assert_eq!(
            get_gemini_app_preinstall_activation_time_threshold(&line, fake_parse_utc),
            None
        );
    }

    #[test]
    fn switch_names_match_the_cpp() {
        assert_eq!(
            GEMINI_APP_PREINSTALL_ACTIVATION_TIME_THRESHOLD,
            "gemini-app-preinstall-activation-time-threshold"
        );
        assert_eq!(MAHI_RESTRICTIONS_OVERRIDE, "mahi-restrictions-override");
    }
}
