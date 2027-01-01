// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/declarative_content/content_predicate_evaluator.{h,cc}`.
//!
//! The C++ interface is a subclass of `ContentPredicateFactory`. The
//! `content::WebContents` and `content::NavigationHandle` types are associated
//! types here, so that the evaluator can be used with any page type.

use std::collections::BTreeMap;

use crate::content_predicate::ContentPredicateFactory;

/// `ContentPredicateEvaluator`: creates and manages the predicates of one
/// attribute name, such as `pageUrl` or `css`, and tracks the state that they
/// need.
///
/// The `const void*` keys of the C++ predicate map are `usize` keys here: each
/// group is identified by the address that the caller chose for it.
pub trait ContentPredicateEvaluator: ContentPredicateFactory {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::NavigationHandle`.
    type NavigationHandle: ?Sized;

    /// `GetPredicateApiAttributeName()`: the attribute name in the API, such
    /// as `"pageUrl"`.
    fn predicate_api_attribute_name(&self) -> &str;

    /// `TrackPredicates(predicates)`. Called after each set of predicates is
    /// created. An empty map means that the predicates are not tracked.
    fn track_predicates(&self, predicates: &BTreeMap<usize, Vec<&Self::Predicate>>);

    /// `StopTrackingPredicates(predicate_groups)`.
    fn stop_tracking_predicates(&self, predicate_groups: &[usize]);

    /// `TrackForWebContents(contents)`.
    fn track_for_web_contents(&self, contents: &Self::WebContents);

    /// `OnWebContentsNavigation(contents, navigation_handle)`. The caller
    /// notifies every evaluator of the same navigation, so that they all
    /// evaluate against the same URL.
    fn on_web_contents_navigation(
        &self,
        contents: &Self::WebContents,
        navigation_handle: &Self::NavigationHandle,
    );

    /// `OnWatchedPageChanged(contents, css_selectors)`.
    fn on_watched_page_changed(&self, contents: &Self::WebContents, css_selectors: &[String]);

    /// `EvaluatePredicate(predicate, tab)`: whether `predicate` holds on the
    /// state of `tab`.
    fn evaluate_predicate(&self, predicate: &Self::Predicate, tab: &Self::WebContents) -> bool;
}

/// `ContentPredicateEvaluator::Delegate`: lets an evaluator report that its
/// state changed, and asks whether it manages a browser context.
pub trait ContentPredicateEvaluatorDelegate {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;

    /// `NotifyPredicateStateUpdated(contents)`. Called whenever the URL or
    /// page state changes, even if the evaluation itself does not change.
    fn notify_predicate_state_updated(&self, contents: &Self::WebContents);

    /// `ShouldManagePredicatesForBrowserContext(context)`.
    fn should_manage_predicates_for_browser_context(&self, context: &Self::BrowserContext) -> bool;
}
