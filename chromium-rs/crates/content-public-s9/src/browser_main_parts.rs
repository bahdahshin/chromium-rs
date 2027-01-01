// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browser_main_parts.{h,cc}`.
//!
//! `BrowserMainParts` is the embedder's hook into the startup phases. Every
//! method has the C++ default body.

use chromium_base::task::RunLoop;
use content_public_s5::result_codes::ResultCode;

/// `RESULT_CODE_NORMAL_EXIT`.
const RESULT_CODE_NORMAL_EXIT: i32 = ResultCode::NormalExit as i32;

/// `content::BrowserMainParts`.
///
/// A return value other than `RESULT_CODE_NORMAL_EXIT` from the methods that
/// return `i32` aborts startup and is used as the exit status.
pub trait BrowserMainParts {
    fn pre_early_initialization(&mut self) -> i32 {
        RESULT_CODE_NORMAL_EXIT
    }

    fn post_early_initialization(&mut self) {}

    fn toolkit_initialized(&mut self) {}

    fn pre_create_main_message_loop(&mut self) {}

    fn post_create_main_message_loop(&mut self) {}

    fn pre_create_threads(&mut self) -> i32 {
        RESULT_CODE_NORMAL_EXIT
    }

    fn post_create_threads(&mut self) -> i32 {
        RESULT_CODE_NORMAL_EXIT
    }

    fn pre_main_message_loop_run(&mut self) -> i32 {
        RESULT_CODE_NORMAL_EXIT
    }

    /// Returns true by default, so that `InterceptMainMessageLoopRun` tries to
    /// intercept the main message loop run. Returning false cancels both.
    fn should_intercept_main_message_loop_run(&mut self) -> bool {
        true
    }

    /// Gives the embedder one last chance to change the run loop about to run.
    /// It may replace `run_loop`, but must not leave it empty.
    fn will_run_main_message_loop(&mut self, run_loop: &mut Option<RunLoop>) {
        let _ = run_loop;
    }

    fn on_first_idle(&mut self) {}

    fn post_main_message_loop_run(&mut self) {}

    fn post_destroy_threads(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Defaults;

    impl BrowserMainParts for Defaults {}

    #[test]
    fn phases_return_normal_exit_by_default() {
        let mut parts: Box<dyn BrowserMainParts> = Box::new(Defaults);
        assert_eq!(parts.pre_early_initialization(), RESULT_CODE_NORMAL_EXIT);
        assert_eq!(parts.pre_create_threads(), RESULT_CODE_NORMAL_EXIT);
        assert_eq!(parts.post_create_threads(), RESULT_CODE_NORMAL_EXIT);
        assert_eq!(parts.pre_main_message_loop_run(), RESULT_CODE_NORMAL_EXIT);
    }

    #[test]
    fn main_loop_is_intercepted_by_default() {
        let mut parts = Defaults;
        assert!(parts.should_intercept_main_message_loop_run());
    }

    #[test]
    fn will_run_keeps_the_run_loop() {
        let mut parts = Defaults;
        let mut run_loop = Some(RunLoop::default());
        parts.will_run_main_message_loop(&mut run_loop);
        assert!(run_loop.is_some());
    }
}
