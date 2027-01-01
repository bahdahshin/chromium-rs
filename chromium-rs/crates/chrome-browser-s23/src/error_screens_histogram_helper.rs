// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tracks how long the user spends on an OOBE error screen.
//!
//! Port of `chrome/browser/ash/login/error_screens_histogram_helper.{h,cc}`.
//! The helper records two histograms when it is dropped:
//!
//! 1. `OOBE.NetworkErrorShown.{parent_screen}`
//! 2. `OOBE.ErrorScreensTime.{parent_screen}.{error_state}`
//!
//! Histograms go to the [`Histograms`] handle that the caller passes in, and
//! time is read from the [`Clock`] that the caller passes in.

use std::rc::Rc;

use chrome_browser_s4::network_error::ErrorState;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};

const OOBE_ERROR_SCREENS_COUNTER_PREFIX: &str = "OOBE.NetworkErrorShown.";
const OOBE_TIME_SPENT_ON_ERROR_SCREENS_PREFIX: &str = "OOBE.ErrorScreensTime.";

/// The screens that were shown when the error occurred. This enum is tied to
/// the `OOBEScreenShownBeforeNetworkError` variants in
/// //tools/metrics/histograms/metadata/oobe/histograms.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorParentScreen {
    Enrollment,
    Signin,
    Update,
    UpdateRequired,
    UserCreation,
    AddChild,
    ConsumerUpdate,
}

fn parent_screen_string(screen: ErrorParentScreen) -> &'static str {
    match screen {
        ErrorParentScreen::Enrollment => "Enrollment",
        ErrorParentScreen::Signin => "Signin",
        ErrorParentScreen::Update => "Update",
        ErrorParentScreen::UpdateRequired => "UpdateRequired",
        ErrorParentScreen::UserCreation => "UserCreation",
        ErrorParentScreen::AddChild => "AddChild",
        ErrorParentScreen::ConsumerUpdate => "ConsumerUpdate",
    }
}

/// The value of an error state in the histograms.
fn state_value(state: ErrorState) -> i64 {
    state as i64
}

/// True for the states that are logged to histograms: `Portal` to `None`.
fn is_logged_state(state: ErrorState) -> bool {
    let value = state_value(state);
    value > state_value(ErrorState::Unknown) && value <= state_value(ErrorState::None)
}

/// The suffix of the time histogram for an error state.
///
/// # Panics
///
/// Panics for the states that are not logged, where the C++ `NOTREACHED`
/// fails.
fn error_state_string(state: ErrorState) -> &'static str {
    match state {
        ErrorState::Portal => ".Portal",
        ErrorState::Offline => ".Offline",
        ErrorState::Proxy => ".Proxy",
        ErrorState::LoadingTimeout => ".LoadingTimeout",
        ErrorState::None => ".None",
        ErrorState::Unknown | ErrorState::KioskOnline => {
            panic!("Invalid ErrorState {}", state_value(state))
        }
    }
}

fn record_error_state_count_on_parent_screen(
    histograms: &Histograms,
    state: ErrorState,
    screen: ErrorParentScreen,
) {
    if !is_logged_state(state) {
        return;
    }
    let histogram_name = format!(
        "{}{}",
        OOBE_ERROR_SCREENS_COUNTER_PREFIX,
        parent_screen_string(screen)
    );
    histograms.record(&histogram_name, state_value(state));
}

fn record_error_screen_time_on_parent_screen_with_last_error(
    histograms: &Histograms,
    time_delta: TimeDelta,
    screen: ErrorParentScreen,
    state: ErrorState,
) {
    if !is_logged_state(state) {
        return;
    }
    let histogram_name = format!(
        "{}{}{}",
        OOBE_TIME_SPENT_ON_ERROR_SCREENS_PREFIX,
        parent_screen_string(screen),
        error_state_string(state)
    );
    histograms.record(&histogram_name, time_delta.in_millis());
}

/// Records how long the user spends on error screens, while they go through
/// `parent_screen`.
pub struct ErrorScreensHistogramHelper {
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    was_shown: bool,
    parent_screen: ErrorParentScreen,
    last_error_shown: ErrorState,
    error_screen_start_time: Time,
    time_on_error_screens: TimeDelta,
}

impl ErrorScreensHistogramHelper {
    /// Creates a helper for `parent_screen`.
    pub fn new(
        parent_screen: ErrorParentScreen,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            histograms,
            clock,
            was_shown: false,
            parent_screen,
            last_error_shown: ErrorState::None,
            error_screen_start_time: Time::default(),
            time_on_error_screens: TimeDelta::default(),
        }
    }

    /// Notes that the screen was shown.
    pub fn on_screen_show(&mut self) {
        self.was_shown = true;
    }

    /// Notes that `error` is shown.
    pub fn on_error_show(&mut self, error: ErrorState) {
        // Don't record anything if the same error is shown.
        if self.last_error_shown == error {
            return;
        }
        // ErrorState::None represents that the ErrorScreen was hidden or not
        // shown. Start recording time at this point.
        if self.last_error_shown == ErrorState::None {
            self.error_screen_start_time = self.clock.now();
        }
        // New error state is shown so we want to record it.
        self.last_error_shown = error;
        record_error_state_count_on_parent_screen(
            &self.histograms,
            self.last_error_shown,
            self.parent_screen,
        );
    }

    /// Notes that the error screen is hidden.
    pub fn on_error_hide(&mut self) {
        if self.error_screen_start_time.is_null() {
            return;
        }
        // Reset last error to represent that the ErrorScreen is hidden.
        self.last_error_shown = ErrorState::None;
        // Increase the time spent on the ErrorScreen.
        self.time_on_error_screens += self.clock.now() - self.error_screen_start_time;
        self.error_screen_start_time = Time::default();
    }
}

impl Drop for ErrorScreensHistogramHelper {
    fn drop(&mut self) {
        if !self.was_shown {
            return;
        }
        if !self.error_screen_start_time.is_null() {
            self.time_on_error_screens += self.clock.now() - self.error_screen_start_time;
            self.error_screen_start_time = Time::default();
        }
        record_error_screen_time_on_parent_screen_with_last_error(
            &self.histograms,
            self.time_on_error_screens,
            self.parent_screen,
            self.last_error_shown,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;

    const ERROR_SHOWN_SIGNIN_HISTOGRAM: &str = "OOBE.NetworkErrorShown.Signin";
    const ERROR_TIME_SIGNIN_PORTAL_HISTOGRAM: &str = "OOBE.ErrorScreensTime.Signin.Portal";
    const ERROR_TIME_SIGNIN_NONE_HISTOGRAM: &str = "OOBE.ErrorScreensTime.Signin.None";

    struct Fixture {
        histograms: Histograms,
        queue: TaskQueue,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                histograms: Histograms::default(),
                queue: TaskQueue::default(),
            }
        }

        fn helper(&self) -> ErrorScreensHistogramHelper {
            ErrorScreensHistogramHelper::new(
                ErrorParentScreen::Signin,
                self.histograms.clone(),
                Rc::new(self.queue.clone()),
            )
        }

        fn fast_forward(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }
    }

    // No errors when screen was not shown.
    #[test]
    fn does_not_show_screen() {
        let fixture = Fixture::new();
        drop(fixture.helper());
        assert_eq!(fixture.histograms.total(ERROR_SHOWN_SIGNIN_HISTOGRAM), 0);
    }

    // No errors when screen was shown and error was not.
    #[test]
    fn show_screen_without_error() {
        let fixture = Fixture::new();
        let mut helper = fixture.helper();
        helper.on_screen_show();
        drop(helper);
        assert_eq!(fixture.histograms.total(ERROR_SHOWN_SIGNIN_HISTOGRAM), 0);
    }

    // Show 3 offline errors and 1 portal error. Make sure in time histograms
    // logged portal error only.
    #[test]
    fn show_different_errors_without_resolution() {
        let fixture = Fixture::new();
        let mut helper = fixture.helper();
        helper.on_screen_show();
        helper.on_error_show(ErrorState::Offline);
        helper.on_error_show(ErrorState::Offline);
        helper.on_error_hide();
        helper.on_error_show(ErrorState::Offline);
        fixture.fast_forward(TimeDelta::from_millis(1000));
        helper.on_error_show(ErrorState::Portal);
        drop(helper);
        assert_eq!(fixture.histograms.count(ERROR_SHOWN_SIGNIN_HISTOGRAM, 2), 2);
        assert_eq!(fixture.histograms.count(ERROR_SHOWN_SIGNIN_HISTOGRAM, 1), 1);
        assert_eq!(fixture.histograms.total(ERROR_SHOWN_SIGNIN_HISTOGRAM), 3);
        assert_eq!(
            fixture.histograms.samples(ERROR_SHOWN_SIGNIN_HISTOGRAM),
            vec![2, 2, 1]
        );
        assert_eq!(
            fixture
                .histograms
                .samples(ERROR_TIME_SIGNIN_PORTAL_HISTOGRAM),
            vec![1000]
        );
        assert_eq!(
            fixture.histograms.total(ERROR_TIME_SIGNIN_NONE_HISTOGRAM),
            0
        );
    }

    // Show error and hide it after 1 sec.
    #[test]
    fn test_show_hide_time() {
        let fixture = Fixture::new();
        let mut helper = fixture.helper();
        helper.on_screen_show();
        helper.on_error_show(ErrorState::Offline);
        fixture.fast_forward(TimeDelta::from_millis(1000));
        helper.on_error_hide();
        drop(helper);
        assert_eq!(
            fixture.histograms.samples(ERROR_TIME_SIGNIN_NONE_HISTOGRAM),
            vec![1000]
        );
        assert_eq!(
            fixture.histograms.samples(ERROR_SHOWN_SIGNIN_HISTOGRAM),
            vec![2]
        );
    }

    // Show, hide, show, hide error with 1 sec interval. Make sure time logged in
    // histogram is 2 sec.
    #[test]
    fn test_show_hide_show_hide_time() {
        let fixture = Fixture::new();
        let mut helper = fixture.helper();
        helper.on_screen_show();
        helper.on_error_show(ErrorState::Portal);
        fixture.fast_forward(TimeDelta::from_millis(1000));
        helper.on_error_hide();
        helper.on_error_show(ErrorState::Portal);
        fixture.fast_forward(TimeDelta::from_millis(1000));
        helper.on_error_hide();
        fixture.fast_forward(TimeDelta::from_millis(1000));
        drop(helper);
        assert_eq!(
            fixture.histograms.samples(ERROR_TIME_SIGNIN_NONE_HISTOGRAM),
            vec![2000]
        );
        assert_eq!(
            fixture.histograms.samples(ERROR_SHOWN_SIGNIN_HISTOGRAM),
            vec![1, 1]
        );
    }

    // Show, show, hide error with 1 sec interval. Make sure time logged in
    // histogram is 2 sec.
    #[test]
    fn test_show_show_hide_time() {
        let fixture = Fixture::new();
        let mut helper = fixture.helper();
        helper.on_screen_show();
        helper.on_error_show(ErrorState::Proxy);
        fixture.fast_forward(TimeDelta::from_millis(1000));
        helper.on_error_show(ErrorState::Portal);
        fixture.fast_forward(TimeDelta::from_millis(1000));
        helper.on_error_hide();
        drop(helper);
        assert_eq!(
            fixture.histograms.samples(ERROR_TIME_SIGNIN_NONE_HISTOGRAM),
            vec![2000]
        );
        assert_eq!(fixture.histograms.count(ERROR_SHOWN_SIGNIN_HISTOGRAM, 3), 1);
        assert_eq!(fixture.histograms.count(ERROR_SHOWN_SIGNIN_HISTOGRAM, 1), 1);
    }

    // Check that calling on_error_show with the same error doesn't change the
    // total count.
    #[test]
    fn test_show_called_several_times() {
        let fixture = Fixture::new();
        let mut helper = fixture.helper();
        helper.on_screen_show();
        helper.on_error_show(ErrorState::Offline);
        fixture.fast_forward(TimeDelta::from_millis(100));
        helper.on_error_show(ErrorState::Offline);
        drop(helper);
        assert_eq!(
            fixture.histograms.samples(ERROR_SHOWN_SIGNIN_HISTOGRAM),
            vec![2]
        );
    }
}
