// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/actor/action_result.{h,cc}`.
//!
//! `mojom::ActionResult` is declared in `chrome/common/actor.mojom`, which
//! `chromium-mojom` does not generate. Its fields are ported here as
//! [`ActionResult`]. The short types it holds that are not generated either
//! are ported too: [`ScriptToolResponse`] and [`ExecuteJsResponse`] (structs of
//! `actor.mojom`), and the enums [`ScreenshotPolicy`],
//! [`PageContentExtractionPolicy`] and [`AttemptLoginStatus`]. The one type of
//! another generated module is `blink.mojom.ScriptTool`, which
//! `chromium-mojom` has.
//!
//! `base::TimeTicks::Now()` is the [`Clock`] passed to the functions that
//! create a result.

use chromium_base::time::{Clock, TimeTicks};
use chromium_mojom::components::actor::public::mojom::actor_types::ActionResultCode;
use chromium_mojom::third_party::blink::public::mojom::content_extraction::script_tools::ScriptTool;

/// `mojom::ScreenshotPolicy` of `actor.mojom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum ScreenshotPolicy {
    /// `kSkipped = 0`: a screenshot should be skipped.
    kSkipped = 0,
    /// `kRequested = 1`: a screenshot should be taken, but may be skipped.
    #[default]
    kRequested = 1,
    /// `kRequired = 2`: a screenshot must be taken.
    kRequired = 2,
}

/// `mojom::PageContentExtractionPolicy` of `actor.mojom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum PageContentExtractionPolicy {
    /// `kSkipped = 0`: page content extraction should be skipped.
    kSkipped = 0,
    /// `kRequested = 1`: page content extraction should be done, but may be
    /// skipped.
    #[default]
    kRequested = 1,
    /// `kRequired = 2`: page content extraction must be done.
    kRequired = 2,
}

/// `mojom::AttemptLoginStatus` of `actor.mojom`: the type of login attempted
/// by an AttemptLoginTool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum AttemptLoginStatus {
    /// `kPasswordManager = 0`.
    kPasswordManager = 0,
    /// `kFederated = 1`.
    kFederated = 1,
}

/// `mojom::ScriptToolResponse` of `actor.mojom`.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptToolResponse {
    /// `input_arguments`: the input arguments of the script tool action.
    pub input_arguments: String,
    /// `tool`: the corresponding tool declaration.
    pub tool: ScriptTool,
    /// `result`: the result of executing the action. `None` if the action
    /// resulted in a navigation.
    pub result: Option<String>,
}

/// `mojom::ExecuteJsResponse` of `actor.mojom`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecuteJsResponse {
    /// `result`: the value the script produced.
    pub result: String,
    /// `truncated`: whether `result` was truncated to fit the size limit.
    pub truncated: bool,
    /// `js_error_message`: the JavaScript error that made the script fail.
    pub js_error_message: Option<String>,
    /// `console_logs`: the console output captured while the script ran.
    pub console_logs: String,
}

/// `mojom::ActionResult` of `actor.mojom`.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionResult {
    /// `code`: the outcome of the tool invocation.
    pub code: ActionResultCode,
    /// `requires_page_stabilization`: whether any action was taken on the
    /// page, so that the page has to settle.
    pub requires_page_stabilization: bool,
    /// `message`: an English message, the error or the details of the
    /// execution.
    pub message: String,
    /// `script_tool_response`: the result of a script tool.
    pub script_tool_response: Option<ScriptToolResponse>,
    /// `execute_js_response`: the result of execute_js.
    pub execute_js_response: Option<ExecuteJsResponse>,
    /// `execution_end_time`: when execution of the action was complete.
    pub execution_end_time: Option<TimeTicks>,
    /// `screenshot_policy`.
    pub screenshot_policy: ScreenshotPolicy,
    /// `page_content_policy`.
    pub page_content_policy: PageContentExtractionPolicy,
    /// `attempt_login_status`.
    pub attempt_login_status: Option<AttemptLoginStatus>,
}

/// `actor::IsOk(const mojom::ActionResult&)`.
pub fn is_ok(result: &ActionResult) -> bool {
    is_ok_code(result.code)
}

/// `actor::IsOk(mojom::ActionResultCode)`.
pub fn is_ok_code(code: ActionResultCode) -> bool {
    code == ActionResultCode::kOk
}

/// `actor::RequiresPageStabilization`.
pub fn requires_page_stabilization(result: &ActionResult) -> bool {
    result.requires_page_stabilization
}

/// `actor::MakeOkResult`. The C++ default of `requires_page_stabilization` is
/// `true`; the caller passes it.
pub fn make_ok_result(clock: &dyn Clock, requires_page_stabilization: bool) -> ActionResult {
    make_ok_result_with_message(clock, requires_page_stabilization, "")
}

/// `actor::MakeOkResultWithMessage`.
pub fn make_ok_result_with_message(
    clock: &dyn Clock,
    requires_page_stabilization: bool,
    message: &str,
) -> ActionResult {
    ActionResult {
        code: ActionResultCode::kOk,
        requires_page_stabilization,
        message: message.to_string(),
        script_tool_response: None,
        execute_js_response: None,
        execution_end_time: Some(clock.now_ticks()),
        screenshot_policy: ScreenshotPolicy::kRequested,
        page_content_policy: PageContentExtractionPolicy::kRequested,
        attempt_login_status: None,
    }
}

/// `actor::MakeResult`. Use [`make_ok_result`] for success: the C++ checks it
/// with `DCHECK`, which is `debug_assert!` here. The C++ defaults are
/// `requires_page_stabilization = false` and an empty `msg`.
pub fn make_result(
    clock: &dyn Clock,
    code: ActionResultCode,
    requires_page_stabilization: bool,
    msg: &str,
) -> ActionResult {
    debug_assert!(!is_ok_code(code));
    ActionResult {
        code,
        requires_page_stabilization,
        message: msg.to_string(),
        script_tool_response: None,
        execute_js_response: None,
        execution_end_time: Some(clock.now_ticks()),
        screenshot_policy: ScreenshotPolicy::kRequested,
        page_content_policy: PageContentExtractionPolicy::kRequested,
        attempt_login_status: None,
    }
}

/// `actor::ToDebugString(const mojom::ActionResult&)`. The enum names are the
/// Rust variant names, and the booleans are `true` or `false`.
pub fn to_debug_string(result: &ActionResult) -> String {
    if is_ok(result) {
        "ActionResult[OK]".to_string()
    } else if result.message.is_empty() {
        format!(
            "ActionResult[{:?}][Stability:{}]",
            result.code, result.requires_page_stabilization
        )
    } else {
        format!(
            "ActionResult[{:?}][Stability:{}]: {}",
            result.code, result.requires_page_stabilization, result.message
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};

    #[test]
    fn only_ok_is_ok() {
        assert!(is_ok_code(ActionResultCode::kOk));
        assert!(!is_ok_code(ActionResultCode::kUrlBlocked));
        assert!(!is_ok_code(ActionResultCode::kToolTimeout));
    }

    #[test]
    fn is_ok_looks_at_the_code() {
        let clock = TestClock::default();
        assert!(is_ok(&make_ok_result(&clock, true)));
        assert!(!is_ok(&make_result(
            &clock,
            ActionResultCode::kToolTimeout,
            false,
            ""
        )));
    }

    #[test]
    fn requires_page_stabilization_reads_the_flag() {
        let clock = TestClock::default();
        assert!(requires_page_stabilization(&make_ok_result(&clock, true)));
        assert!(!requires_page_stabilization(&make_ok_result(&clock, false)));
        assert!(!requires_page_stabilization(&make_result(
            &clock,
            ActionResultCode::kUrlBlocked,
            false,
            ""
        )));
    }

    #[test]
    fn ok_result_has_the_defaults_of_the_c_plus_plus_code() {
        let clock = TestClock::default();
        let result = make_ok_result(&clock, true);
        assert_eq!(result.code, ActionResultCode::kOk);
        assert!(result.requires_page_stabilization);
        assert_eq!(result.message, "");
        assert_eq!(result.script_tool_response, None);
        assert_eq!(result.execute_js_response, None);
        assert_eq!(result.execution_end_time, Some(clock.now_ticks()));
        assert_eq!(result.screenshot_policy, ScreenshotPolicy::kRequested);
        assert_eq!(
            result.page_content_policy,
            PageContentExtractionPolicy::kRequested
        );
        assert_eq!(result.attempt_login_status, None);
    }

    #[test]
    fn ok_result_with_message_keeps_the_message() {
        let clock = TestClock::default();
        let result = make_ok_result_with_message(&clock, false, "done");
        assert_eq!(result.code, ActionResultCode::kOk);
        assert!(!result.requires_page_stabilization);
        assert_eq!(result.message, "done");
    }

    #[test]
    fn end_time_is_taken_from_the_clock() {
        let clock = TestClock::default();
        clock.advance(TimeDelta::from_secs(5));
        let result = make_ok_result(&clock, true);
        assert_eq!(result.execution_end_time, Some(clock.now_ticks()));
    }

    #[test]
    fn error_result_keeps_code_flag_and_message() {
        let clock = TestClock::default();
        let result = make_result(&clock, ActionResultCode::kUrlBlocked, true, "blocked");
        assert_eq!(result.code, ActionResultCode::kUrlBlocked);
        assert!(result.requires_page_stabilization);
        assert_eq!(result.message, "blocked");
        assert_eq!(result.screenshot_policy, ScreenshotPolicy::kRequested);
        assert_eq!(
            result.page_content_policy,
            PageContentExtractionPolicy::kRequested
        );
        assert_eq!(result.attempt_login_status, None);
    }

    #[test]
    fn error_result_defaults_are_false_and_empty() {
        let clock = TestClock::default();
        let result = make_result(&clock, ActionResultCode::kToolTimeout, false, "");
        assert!(!result.requires_page_stabilization);
        assert_eq!(result.message, "");
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic]
    fn make_result_rejects_the_ok_code() {
        let clock = TestClock::default();
        let _ = make_result(&clock, ActionResultCode::kOk, false, "");
    }

    #[test]
    fn debug_string_of_ok_result() {
        let clock = TestClock::default();
        assert_eq!(
            to_debug_string(&make_ok_result(&clock, true)),
            "ActionResult[OK]"
        );
        assert_eq!(
            to_debug_string(&make_ok_result_with_message(&clock, false, "details")),
            "ActionResult[OK]"
        );
    }

    #[test]
    fn debug_string_of_error_without_message() {
        let clock = TestClock::default();
        let result = make_result(&clock, ActionResultCode::kUrlBlocked, false, "");
        assert_eq!(
            to_debug_string(&result),
            "ActionResult[kUrlBlocked][Stability:false]"
        );
        let result = make_result(&clock, ActionResultCode::kToolTimeout, true, "");
        assert_eq!(
            to_debug_string(&result),
            "ActionResult[kToolTimeout][Stability:true]"
        );
    }

    #[test]
    fn debug_string_of_error_with_message() {
        let clock = TestClock::default();
        let result = make_result(&clock, ActionResultCode::kToolTimeout, true, "too slow");
        assert_eq!(
            to_debug_string(&result),
            "ActionResult[kToolTimeout][Stability:true]: too slow"
        );
    }

    #[test]
    fn enum_values_match_the_mojom_numbers() {
        assert_eq!(ScreenshotPolicy::kSkipped as i32, 0);
        assert_eq!(ScreenshotPolicy::kRequested as i32, 1);
        assert_eq!(ScreenshotPolicy::kRequired as i32, 2);
        assert_eq!(PageContentExtractionPolicy::kSkipped as i32, 0);
        assert_eq!(PageContentExtractionPolicy::kRequested as i32, 1);
        assert_eq!(PageContentExtractionPolicy::kRequired as i32, 2);
        assert_eq!(AttemptLoginStatus::kPasswordManager as i32, 0);
        assert_eq!(AttemptLoginStatus::kFederated as i32, 1);
    }

    #[test]
    fn execute_js_response_defaults_to_nothing_set() {
        let response = ExecuteJsResponse::default();
        assert_eq!(response.result, "");
        assert!(!response.truncated);
        assert_eq!(response.js_error_message, None);
        assert_eq!(response.console_logs, "");
    }
}
