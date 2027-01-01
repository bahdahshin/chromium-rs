// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/contextual_tasks/contextual_tasks_ui_service_delegate.h.
//!
//! The C++ class has only pure virtual methods, so it is a trait. The browser
//! window, the navigation parameters and the web contents are in other crates
//! or in no crate, so they are associated types here.

use url_s2::gurl::GURL;

/// The callback of [`ContextualTasksUiServiceDelegate::navigate`], with the
/// web contents that were navigated (`NavigateCompleteCallback`).
pub type NavigateCompleteCallback<W> = Box<dyn FnOnce(Option<&W>)>;

/// `contextual_tasks::ContextualTasksUiServiceDelegate`.
pub trait ContextualTasksUiServiceDelegate {
    /// `BrowserWindowInterface`.
    type Browser;
    /// `NavigateParams`.
    type NavigateParams;
    /// `content::WebContents`.
    type WebContents;

    /// Opens the feedback page UI, which files reports to "cobrowse"
    /// (`kFeedbackSourceAI`).
    fn open_feedback_ui(&self, browser: &Self::Browser, page_url: &GURL);

    /// Opens the dogfood feedback form, which files reports to
    /// "contextual_tasks_rearch" (`kFeedbackSourceContextualTasks`).
    fn open_dogfood_feedback_ui(&self, browser: &Self::Browser, page_url: &GURL);

    /// Shows the undo closure snackbar.
    fn show_undo_snackbar(&self, browser_window_interface: &Self::Browser);

    /// Invokes the platform's native voice recognition system.
    fn start_platform_voice_recognition(&self, browser_window_interface: &Self::Browser);

    /// Executes `params` and runs `callback`, now or later, with the resulting
    /// web contents, or with `None` when the navigation failed or the web
    /// contents were destroyed. The caller keeps `params` alive until
    /// `callback` has run or has been dropped.
    fn navigate(
        &self,
        params: &mut Self::NavigateParams,
        callback: NavigateCompleteCallback<Self::WebContents>,
    );
}
