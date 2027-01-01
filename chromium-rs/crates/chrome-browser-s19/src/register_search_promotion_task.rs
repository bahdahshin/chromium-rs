// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/search_promotion/register_search_promotion_task.h`
//! and `.cc`.

use chrome_browser_s17::delegated_task::{DelegatedTask, DelegatedTaskType};
use chromium_base::command_line::CommandLine;
use chromium_base::strings::string_to_int;
use chromium_base::time::TimeDelta;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

const EXTENSION_ID_SWITCH: &str = "extension-id";
const POST_INSTALL_URL_SWITCH: &str = "post-install-url";
const ESCAPE_HATCH_URL_SWITCH: &str = "escape-hatch-url";
const ESCAPE_HATCH_TIME_MS_SWITCH: &str = "escape-hatch-time-ms";

/// `SearchPromotionExitCode`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SearchPromotionExitCode {
    // Pre-execution registration errors:
    InvalidExtensionId = 100,
    InvalidPostInstallUrl = 101,
    RegistryWriteFailed = 102,
    // Open action:
    UrlLaunchFailed = 103,
    UrlLaunchSuccess = 104,
    // Install action:
    Timeout = 105,
    SuccessBackground = 106,
    SuccessWithForegroundFallback = 107,
    ForegroundFallbackLaunchFailed = 108,
    EscapeHatchSuccess = 109,
    EscapeHatchLaunchFailed = 110,
}

/// `SearchPromotionExitCodeToString`.
pub fn search_promotion_exit_code_to_string(code: SearchPromotionExitCode) -> &'static str {
    match code {
        SearchPromotionExitCode::InvalidExtensionId => "InvalidExtensionId",
        SearchPromotionExitCode::InvalidPostInstallUrl => "InvalidPostInstallUrl",
        SearchPromotionExitCode::RegistryWriteFailed => "RegistryWriteFailed",
        SearchPromotionExitCode::UrlLaunchFailed => "UrlLaunchFailed",
        SearchPromotionExitCode::UrlLaunchSuccess => "UrlLaunchSuccess",
        SearchPromotionExitCode::Timeout => "Timeout",
        SearchPromotionExitCode::SuccessBackground => "SuccessBackground",
        SearchPromotionExitCode::SuccessWithForegroundFallback => "SuccessWithForegroundFallback",
        SearchPromotionExitCode::ForegroundFallbackLaunchFailed => "ForegroundFallbackLaunchFailed",
        SearchPromotionExitCode::EscapeHatchSuccess => "EscapeHatchSuccess",
        SearchPromotionExitCode::EscapeHatchLaunchFailed => "EscapeHatchLaunchFailed",
    }
}

/// The spec of a URL. Canonical specs are ASCII.
fn spec_string(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `InMillisecondsRoundedUp` of a positive delta.
fn in_milliseconds_rounded_up(delta: TimeDelta) -> i64 {
    delta.in_micros().saturating_add(999) / 1000
}

/// `RegisterSearchPromotionTask`: a delegated task that registers a search
/// promotion extension in the platform experience helper.
#[derive(Clone, Debug)]
pub struct RegisterSearchPromotionTask {
    post_install_url: GURL,
    extension_id: String,
    escape_hatch_url: GURL,
    escape_hatch_time: Option<TimeDelta>,
}

impl RegisterSearchPromotionTask {
    /// `escape_hatch_url` and `escape_hatch_time` are either both set or both
    /// empty.
    ///
    /// # Panics
    ///
    /// Panics if `post_install_url` is not valid, or if the escape hatch
    /// arguments are not both set (with a valid URL and a positive time) or
    /// both empty.
    pub fn new(
        post_install_url: GURL,
        extension_id: &str,
        escape_hatch_url: GURL,
        escape_hatch_time: Option<TimeDelta>,
    ) -> Self {
        assert!(post_install_url.is_valid());
        assert!(if escape_hatch_url.is_empty() {
            escape_hatch_time.is_none()
        } else {
            escape_hatch_url.is_valid()
                && escape_hatch_time.is_some_and(|time| time > TimeDelta::ZERO)
        });
        Self {
            post_install_url,
            extension_id: extension_id.to_owned(),
            escape_hatch_url,
            escape_hatch_time,
        }
    }

    /// `FromCommandLine`: deserializes the task that Chrome passed to the
    /// out-of-process platform experience helper. `None` if the switches are
    /// not valid.
    pub fn from_command_line(command_line: &CommandLine) -> Option<Self> {
        let post_install_url = gurl(command_line.switch_value(POST_INSTALL_URL_SWITCH));
        if !post_install_url.is_valid() {
            return None;
        }
        let mut escape_hatch_url = GURL::default();
        let mut escape_hatch_time = None;
        if command_line.has_switch(ESCAPE_HATCH_URL_SWITCH)
            || command_line.has_switch(ESCAPE_HATCH_TIME_MS_SWITCH)
        {
            escape_hatch_url = gurl(command_line.switch_value(ESCAPE_HATCH_URL_SWITCH));
            let escape_hatch_time_ms: Option<i64> =
                string_to_int(command_line.switch_value(ESCAPE_HATCH_TIME_MS_SWITCH));
            match escape_hatch_time_ms {
                Some(ms) if escape_hatch_url.is_valid() && ms > 0 => {
                    escape_hatch_time = Some(TimeDelta::from_millis(ms));
                }
                _ => return None,
            }
        }
        let extension_id = command_line.switch_value(EXTENSION_ID_SWITCH);
        Some(Self::new(
            post_install_url,
            extension_id,
            escape_hatch_url,
            escape_hatch_time,
        ))
    }

    /// `post_install_url()`.
    pub fn post_install_url(&self) -> &GURL {
        &self.post_install_url
    }

    /// `extension_id()`.
    pub fn extension_id(&self) -> &str {
        &self.extension_id
    }

    /// `escape_hatch_url()`.
    pub fn escape_hatch_url(&self) -> &GURL {
        &self.escape_hatch_url
    }

    /// `escape_hatch_time()`.
    pub fn escape_hatch_time(&self) -> Option<TimeDelta> {
        self.escape_hatch_time
    }
}

impl DelegatedTask for RegisterSearchPromotionTask {
    fn task_type(&self) -> DelegatedTaskType {
        DelegatedTaskType::RegisterSearchPromotion
    }

    fn task_name(&self) -> &str {
        "RegisterSearchPromotion"
    }

    fn timeout(&self) -> TimeDelta {
        TimeDelta::from_secs(15)
    }

    fn append_command_line_switches(&self, command_line: &mut CommandLine) {
        command_line.append_switch(
            POST_INSTALL_URL_SWITCH,
            &spec_string(&self.post_install_url),
        );
        if !self.extension_id.is_empty() {
            command_line.append_switch(EXTENSION_ID_SWITCH, &self.extension_id);
        }
        if let (true, Some(time)) = (self.escape_hatch_url.is_valid(), self.escape_hatch_time) {
            command_line.append_switch(
                ESCAPE_HATCH_URL_SWITCH,
                &spec_string(&self.escape_hatch_url),
            );
            // Round up so sub-millisecond values stay positive.
            command_line.append_switch(
                ESCAPE_HATCH_TIME_MS_SWITCH,
                &in_milliseconds_rounded_up(time).to_string(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(escape: Option<TimeDelta>) -> RegisterSearchPromotionTask {
        let (url, time) = match escape {
            Some(time) => (gurl("https://escape.example.com/"), Some(time)),
            None => (GURL::default(), None),
        };
        RegisterSearchPromotionTask::new(gurl("https://install.example.com/"), "abc", url, time)
    }

    #[test]
    fn exit_code_names() {
        assert_eq!(
            search_promotion_exit_code_to_string(SearchPromotionExitCode::EscapeHatchLaunchFailed),
            "EscapeHatchLaunchFailed"
        );
        assert_eq!(
            search_promotion_exit_code_to_string(SearchPromotionExitCode::Timeout),
            "Timeout"
        );
        assert_eq!(SearchPromotionExitCode::Timeout as i32, 105);
    }

    #[test]
    fn timeout_and_name() {
        let task = task(None);
        assert_eq!(task.timeout(), TimeDelta::from_secs(15));
        assert_eq!(task.task_name(), "RegisterSearchPromotion");
        assert_eq!(task.task_type(), DelegatedTaskType::RegisterSearchPromotion);
    }

    #[test]
    fn switches_round_trip_through_the_command_line() {
        let task = task(Some(TimeDelta::from_micros(1500)));
        let mut command_line = CommandLine::default();
        task.append_command_line_switches(&mut command_line);
        assert_eq!(command_line.switch_value("extension-id"), "abc");
        assert_eq!(command_line.switch_value("escape-hatch-time-ms"), "2");
        let parsed = RegisterSearchPromotionTask::from_command_line(&command_line);
        let Some(parsed) = parsed else {
            panic!("the switches must parse");
        };
        assert_eq!(parsed.extension_id(), "abc");
        assert_eq!(parsed.escape_hatch_time(), Some(TimeDelta::from_millis(2)));
        assert_eq!(
            spec_string(parsed.post_install_url()),
            "https://install.example.com/"
        );
    }

    #[test]
    fn non_positive_escape_time_is_rejected() {
        let mut command_line = CommandLine::default();
        command_line.append_switch("post-install-url", "https://install.example.com/");
        command_line.append_switch("escape-hatch-url", "https://escape.example.com/");
        command_line.append_switch("escape-hatch-time-ms", "0");
        assert!(RegisterSearchPromotionTask::from_command_line(&command_line).is_none());
    }
}
