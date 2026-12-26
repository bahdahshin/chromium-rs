// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/form_submission_observer.h`.

/// `FormSubmissionObserver`: told when the main frame navigates.
pub trait FormSubmissionObserver {
    /// Notifies the listener that the main frame navigation happened. Not called
    /// for same document navigation. `form_may_be_submitted` is true if the
    /// reason of this navigation might be a form submission.
    fn did_navigate_main_frame(&mut self, form_may_be_submitted: bool);
}
