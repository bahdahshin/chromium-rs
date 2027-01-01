// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/actor/enterprise_policy_checker.h` and `.cc`.

use url_parse_s1::GURL;

/// Stands in for `content::RenderFrameHost`, which no crate ports. The checker
/// only passes the frame on, so the trait has no methods.
pub trait RenderFrameHost {}

/// Whether enterprise policy blocks a URL for the actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlBlockReason {
    /// Enterprise policy did not explicitly block a URL, but it also did not
    /// explicitly allow it, so the regular safety checks should still be done.
    NotBlocked,
    /// Enterprise policy explicitly allowed a URL. Some additional safety
    /// checks are not done.
    ExplicitlyAllowed,
    /// Enterprise policy explicitly blocked a URL.
    ExplicitlyBlocked,
}

/// Whether enterprise policy allows content to be sent to the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentValidationReason {
    /// Enterprise policy found the content compliant.
    Allowed,
    /// Enterprise policy found issues with the content but allowed the user to
    /// proceed with a warning.
    Warned,
    /// Enterprise policy blocked the content.
    Blocked,
}

/// Receives the result of [`EnterprisePolicyChecker::validate_content_sent_to_renderer`].
pub type ContentValidationCallback = Box<dyn FnOnce(ContentValidationReason)>;

/// Interface for actor clients to provide policy checks for actor usage on a
/// given URL and content being sent to a renderer.
pub trait EnterprisePolicyChecker {
    /// Returns whether or not the actor is allowed to act on the provided URL.
    fn evaluate(&self, url: &GURL) -> UrlBlockReason;

    /// Returns whether any URL blocklist or allowlist policy rules are
    /// configured.
    fn has_url_policy(&self) -> bool;

    /// Returns whether `url` is blocked by an explicit URL filter (such as a
    /// scheme wildcard like `blob:*` or a `data:` prefix) rather than only a
    /// bare `*` blocklist wildcard or managed-profile default block.
    fn is_blocked_by_explicit_url_filter(&self, _url: &GURL) -> bool {
        false
    }

    /// Validates whether the provided content is allowed to be injected into
    /// the renderer by enterprise policy. The result is passed to `callback`.
    fn validate_content_sent_to_renderer(
        &self,
        frame: Option<&dyn RenderFrameHost>,
        content: &str,
        callback: ContentValidationCallback,
    );
}

/// A policy checker that permits all actions and content without restrictions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NullEnterprisePolicyChecker;

impl NullEnterprisePolicyChecker {
    /// Creates the checker. It has no state.
    pub const fn new() -> Self {
        Self
    }
}

impl EnterprisePolicyChecker for NullEnterprisePolicyChecker {
    fn evaluate(&self, _url: &GURL) -> UrlBlockReason {
        UrlBlockReason::NotBlocked
    }

    fn has_url_policy(&self) -> bool {
        false
    }

    fn validate_content_sent_to_renderer(
        &self,
        _frame: Option<&dyn RenderFrameHost>,
        _content: &str,
        callback: ContentValidationCallback,
    ) {
        callback(ContentValidationReason::Allowed);
    }
}

static NULL_ENTERPRISE_POLICY_CHECKER: NullEnterprisePolicyChecker = NullEnterprisePolicyChecker;

/// Returns a shared [`NullEnterprisePolicyChecker`] instance.
pub fn get_null_enterprise_policy_checker() -> &'static dyn EnterprisePolicyChecker {
    &NULL_ENTERPRISE_POLICY_CHECKER
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct FixedChecker;

    impl EnterprisePolicyChecker for FixedChecker {
        fn evaluate(&self, _url: &GURL) -> UrlBlockReason {
            UrlBlockReason::ExplicitlyBlocked
        }

        fn has_url_policy(&self) -> bool {
            true
        }

        fn validate_content_sent_to_renderer(
            &self,
            _frame: Option<&dyn RenderFrameHost>,
            _content: &str,
            callback: ContentValidationCallback,
        ) {
            callback(ContentValidationReason::Blocked);
        }
    }

    #[test]
    fn null_checker_permits_everything() {
        let url = url_parse_s1::gurl("https://example.com/");
        let checker = get_null_enterprise_policy_checker();
        assert_eq!(checker.evaluate(&url), UrlBlockReason::NotBlocked);
        assert!(!checker.has_url_policy());
        assert!(!checker.is_blocked_by_explicit_url_filter(&url));
    }

    #[test]
    fn null_checker_allows_content_synchronously() {
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        get_null_enterprise_policy_checker().validate_content_sent_to_renderer(
            None,
            "content",
            Box::new(move |reason| sink.set(Some(reason))),
        );
        assert_eq!(result.get(), Some(ContentValidationReason::Allowed));
    }

    #[test]
    fn default_explicit_url_filter_is_false_for_other_checkers() {
        let url = url_parse_s1::gurl("blob:https://example.com/");
        assert!(!FixedChecker.is_blocked_by_explicit_url_filter(&url));
        assert_eq!(
            FixedChecker.evaluate(&url),
            UrlBlockReason::ExplicitlyBlocked
        );
        assert!(FixedChecker.has_url_policy());
    }

    #[test]
    fn content_callback_receives_the_checker_result() {
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        FixedChecker.validate_content_sent_to_renderer(
            None,
            "<script>",
            Box::new(move |reason| sink.set(Some(reason))),
        );
        assert_eq!(result.get(), Some(ContentValidationReason::Blocked));
    }
}
