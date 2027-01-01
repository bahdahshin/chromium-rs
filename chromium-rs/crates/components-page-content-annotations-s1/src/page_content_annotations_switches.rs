// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_content_annotations_switches.{h,cc}`.
//!
//! The functions read the command line that the caller passes in. The C++
//! reads `CommandLine::ForCurrentProcess()`, and `ShouldLogPageContentAnnotationsInput`
//! caches its answer in a static; here each call reads the command line again.

use std::path::PathBuf;

use chromium_base::command_line::CommandLine;
use chromium_base::time::TimeDelta;

pub const PAGE_CONTENT_ANNOTATIONS_LOGGING_ENABLED: &str =
    "enable-page-content-annotations-logging";
pub const PAGE_CONTENT_ANNOTATIONS_VALIDATION_STARTUP_DELAY_SECONDS: &str =
    "page-content-annotations-validation-startup-delay-seconds";
pub const PAGE_CONTENT_ANNOTATIONS_VALIDATION_BATCH_SIZE_OVERRIDE: &str =
    "page-content-annotations-validation-batch-size";
pub const PAGE_CONTENT_ANNOTATIONS_VALIDATION_CONTENT_VISIBILITY: &str =
    "page-content-annotations-validation-content-visibility";
pub const PAGE_CONTENT_ANNOTATIONS_VALIDATION_WRITE_TO_FILE: &str =
    "page-content-annotations-validation-write-to-file";
pub const PAGE_CONTENT_ANNOTATIONS_SKIP_FCP_WAIT_FOR_TESTING: &str =
    "page-content-annotations-skip-fcp-wait-for-testing";

/// `base::StringToSizeT()`: a whole number that fits in `size_t`.
fn string_to_size_t(text: &str) -> Option<usize> {
    chromium_base::strings::string_to_int::<usize>(text)
}

/// `ShouldLogPageContentAnnotationsInput()`.
pub fn should_log_page_content_annotations_input(command_line: &CommandLine) -> bool {
    command_line.has_switch(PAGE_CONTENT_ANNOTATIONS_LOGGING_ENABLED)
}

/// `PageContentAnnotationsValidationStartupDelay()`: the delay in whole seconds,
/// or `None` when the switch is absent or its value is not a number.
pub fn page_content_annotations_validation_startup_delay(
    command_line: &CommandLine,
) -> Option<TimeDelta> {
    if !command_line.has_switch(PAGE_CONTENT_ANNOTATIONS_VALIDATION_STARTUP_DELAY_SECONDS) {
        return None;
    }
    let value =
        command_line.switch_value(PAGE_CONTENT_ANNOTATIONS_VALIDATION_STARTUP_DELAY_SECONDS);
    let seconds = string_to_size_t(value)?;
    // `base::Seconds(size_t)`: the count is converted to `int64_t` by
    // wrapping, as the C++ implicit conversion does.
    Some(TimeDelta::from_secs(seconds as i64))
}

/// `PageContentAnnotationsValidationBatchSize()` from the switch.
pub fn page_content_annotations_validation_batch_size(command_line: &CommandLine) -> Option<usize> {
    if !command_line.has_switch(PAGE_CONTENT_ANNOTATIONS_VALIDATION_BATCH_SIZE_OVERRIDE) {
        return None;
    }
    let value = command_line.switch_value(PAGE_CONTENT_ANNOTATIONS_VALIDATION_BATCH_SIZE_OVERRIDE);
    string_to_size_t(value)
}

/// `LogPageContentAnnotationsValidationToConsole()`.
pub fn log_page_content_annotations_validation_to_console(command_line: &CommandLine) -> bool {
    command_line.has_switch(PAGE_CONTENT_ANNOTATIONS_VALIDATION_CONTENT_VISIBILITY)
}

/// `PageContentAnnotationsValidationWriteToFile()`: the path in the switch, which
/// is `None` when the switch is absent. A switch without a value gives an empty path.
pub fn page_content_annotations_validation_write_to_file(
    command_line: &CommandLine,
) -> Option<PathBuf> {
    if !command_line.has_switch(PAGE_CONTENT_ANNOTATIONS_VALIDATION_WRITE_TO_FILE) {
        return None;
    }
    Some(PathBuf::from(command_line.switch_value(
        PAGE_CONTENT_ANNOTATIONS_VALIDATION_WRITE_TO_FILE,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logging_switch() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        assert!(!should_log_page_content_annotations_input(&command_line));
        command_line.append_switch(PAGE_CONTENT_ANNOTATIONS_LOGGING_ENABLED, "");
        assert!(should_log_page_content_annotations_input(&command_line));
    }

    #[test]
    fn startup_delay_is_read_in_seconds_and_rejects_bad_values() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            None,
            page_content_annotations_validation_startup_delay(&command_line)
        );
        command_line.append_switch(
            PAGE_CONTENT_ANNOTATIONS_VALIDATION_STARTUP_DELAY_SECONDS,
            "12",
        );
        assert_eq!(
            Some(TimeDelta::from_secs(12)),
            page_content_annotations_validation_startup_delay(&command_line)
        );
        command_line.append_switch(
            PAGE_CONTENT_ANNOTATIONS_VALIDATION_STARTUP_DELAY_SECONDS,
            "-3",
        );
        assert_eq!(
            None,
            page_content_annotations_validation_startup_delay(&command_line)
        );
    }

    #[test]
    fn batch_size_override() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            None,
            page_content_annotations_validation_batch_size(&command_line)
        );
        command_line.append_switch(PAGE_CONTENT_ANNOTATIONS_VALIDATION_BATCH_SIZE_OVERRIDE, "7");
        assert_eq!(
            Some(7),
            page_content_annotations_validation_batch_size(&command_line)
        );
        command_line.append_switch(PAGE_CONTENT_ANNOTATIONS_VALIDATION_BATCH_SIZE_OVERRIDE, "x");
        assert_eq!(
            None,
            page_content_annotations_validation_batch_size(&command_line)
        );
    }

    #[test]
    fn console_and_write_to_file_switches() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        assert!(!log_page_content_annotations_validation_to_console(
            &command_line
        ));
        assert_eq!(
            None,
            page_content_annotations_validation_write_to_file(&command_line)
        );
        command_line.append_switch(PAGE_CONTENT_ANNOTATIONS_VALIDATION_CONTENT_VISIBILITY, "");
        command_line.append_switch(
            PAGE_CONTENT_ANNOTATIONS_VALIDATION_WRITE_TO_FILE,
            "/tmp/out.json",
        );
        assert!(log_page_content_annotations_validation_to_console(
            &command_line
        ));
        assert_eq!(
            Some(PathBuf::from("/tmp/out.json")),
            page_content_annotations_validation_write_to_file(&command_line)
        );
    }
}
