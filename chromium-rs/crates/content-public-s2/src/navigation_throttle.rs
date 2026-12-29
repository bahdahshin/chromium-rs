// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/navigation_throttle.h` and `.cc`: a throttle that
//! can delay, cancel or block a navigation.
//!
//! C++ keeps a reference to the registry in each throttle. Here the registry
//! is passed to the functions that need it, [`resume`] and
//! [`cancel_deferred_navigation`]. The `NavigationRequest` that C++ finds
//! through the registry is not in this slice, so the registry supplies it
//! through [`NavigationThrottleRegistry::resume_navigation_throttle`] and
//! [`NavigationThrottleRegistry::cancel_deferred_navigation_throttle`].

use crate::navigation_throttle_registry::NavigationThrottleRegistry;
use net_base_s2::net_error_list::{
    Error, ERR_ABORTED, ERR_BLOCKED_BY_CLIENT, ERR_BLOCKED_BY_RESPONSE, OK,
};
use std::rc::Rc;

/// `NavigationThrottle::ThrottleAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThrottleAction {
    /// `PROCEED`, which is also `FIRST`.
    PROCEED = 0,
    /// `DEFER`.
    DEFER,
    /// `CANCEL`.
    CANCEL,
    /// `CANCEL_AND_IGNORE`.
    CANCEL_AND_IGNORE,
    /// `BLOCK_REQUEST`.
    BLOCK_REQUEST,
    /// `BLOCK_REQUEST_AND_COLLAPSE`.
    BLOCK_REQUEST_AND_COLLAPSE,
    /// `BLOCK_RESPONSE`, which is also `LAST`.
    BLOCK_RESPONSE,
}

impl ThrottleAction {
    /// `NavigationThrottle::FIRST`.
    pub const FIRST: Self = Self::PROCEED;
    /// `NavigationThrottle::LAST`.
    pub const LAST: Self = Self::BLOCK_RESPONSE;
}

/// `NavigationThrottle::ThrottleCheckResult`: the action of a throttle, with
/// the net error and the error page content for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThrottleCheckResult {
    action: ThrottleAction,
    net_error_code: Error,
    error_page_content: Option<String>,
}

/// The net error that an action gives when none is chosen, as the C++
/// `DefaultNetErrorCode` does.
fn default_net_error_code(action: ThrottleAction) -> Error {
    match action {
        ThrottleAction::PROCEED | ThrottleAction::DEFER => OK,
        ThrottleAction::CANCEL | ThrottleAction::CANCEL_AND_IGNORE => ERR_ABORTED,
        ThrottleAction::BLOCK_REQUEST | ThrottleAction::BLOCK_REQUEST_AND_COLLAPSE => {
            ERR_BLOCKED_BY_CLIENT
        }
        ThrottleAction::BLOCK_RESPONSE => ERR_BLOCKED_BY_RESPONSE,
    }
}

impl ThrottleCheckResult {
    /// `ThrottleCheckResult(ThrottleAction)`: the default net error for the
    /// action and no error page.
    pub fn new(action: ThrottleAction) -> Self {
        Self::with_net_error(action, default_net_error_code(action))
    }

    /// `ThrottleCheckResult(ThrottleAction, net::Error)`.
    pub fn with_net_error(action: ThrottleAction, net_error_code: Error) -> Self {
        Self::with_error_page(action, net_error_code, None)
    }

    /// `ThrottleCheckResult(ThrottleAction, net::Error, std::optional<std::string>)`.
    pub fn with_error_page(
        action: ThrottleAction,
        net_error_code: Error,
        error_page_content: Option<String>,
    ) -> Self {
        Self {
            action,
            net_error_code,
            error_page_content,
        }
    }

    /// `action()`.
    pub fn action(&self) -> ThrottleAction {
        self.action
    }

    /// `net_error_code()`.
    pub fn net_error_code(&self) -> Error {
        self.net_error_code
    }

    /// `error_page_content()`.
    pub fn error_page_content(&self) -> Option<&str> {
        self.error_page_content.as_deref()
    }
}

/// `operator==(ThrottleAction, const ThrottleCheckResult&)`, which the C++
/// defines for unit tests only. It is always compiled here.
impl PartialEq<ThrottleAction> for ThrottleCheckResult {
    fn eq(&self, other: &ThrottleAction) -> bool {
        self.action == *other
    }
}

/// The callbacks that a test sets on a throttle.
#[derive(Clone, Default)]
pub struct NavigationThrottleCallbacks {
    /// `resume_callback_`: when set, [`resume`] calls it instead of the
    /// registry.
    pub resume_callback: Option<Rc<dyn Fn()>>,
    /// `cancel_deferred_navigation_callback_`: when set,
    /// [`cancel_deferred_navigation`] calls it instead of the registry.
    pub cancel_deferred_navigation_callback: Option<Rc<dyn Fn(ThrottleCheckResult)>>,
}

/// `content::NavigationThrottle`. The defaults are the C++ defaults, which
/// return `PROCEED`.
pub trait NavigationThrottle {
    /// The callbacks of this throttle, which hold the test hooks.
    fn callbacks(&self) -> &NavigationThrottleCallbacks;

    /// The callbacks of this throttle, for changing them.
    fn callbacks_mut(&mut self) -> &mut NavigationThrottleCallbacks;

    /// `WillStartRequest()`.
    fn will_start_request(&mut self) -> ThrottleCheckResult {
        ThrottleCheckResult::new(ThrottleAction::PROCEED)
    }

    /// `WillRedirectRequest()`.
    fn will_redirect_request(&mut self) -> ThrottleCheckResult {
        ThrottleCheckResult::new(ThrottleAction::PROCEED)
    }

    /// `WillFailRequest()`.
    fn will_fail_request(&mut self) -> ThrottleCheckResult {
        ThrottleCheckResult::new(ThrottleAction::PROCEED)
    }

    /// `WillProcessResponse()`.
    fn will_process_response(&mut self) -> ThrottleCheckResult {
        ThrottleCheckResult::new(ThrottleAction::PROCEED)
    }

    /// `WillCommitWithoutUrlLoader()`.
    fn will_commit_without_url_loader(&mut self) -> ThrottleCheckResult {
        ThrottleCheckResult::new(ThrottleAction::PROCEED)
    }

    /// `GetNameForLogging()`: pure virtual in C++.
    fn get_name_for_logging(&self) -> &'static str;
}

/// `NavigationThrottle::Resume()`: runs the resume callback if there is one,
/// otherwise the registry resumes the navigation.
pub fn resume(throttle: &dyn NavigationThrottle, registry: &dyn NavigationThrottleRegistry) {
    if let Some(callback) = throttle.callbacks().resume_callback.clone() {
        callback();
        return;
    }
    registry.resume_navigation_throttle(throttle);
}

/// `NavigationThrottle::CancelDeferredNavigation()`: runs the cancel callback
/// if there is one, otherwise the registry cancels the navigation.
pub fn cancel_deferred_navigation(
    throttle: &dyn NavigationThrottle,
    registry: &dyn NavigationThrottleRegistry,
    result: ThrottleCheckResult,
) {
    if let Some(callback) = throttle
        .callbacks()
        .cancel_deferred_navigation_callback
        .clone()
    {
        callback(result);
        return;
    }
    registry.cancel_deferred_navigation_throttle(throttle, result);
}
