// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/scanner/scanner_feedback_info.h` and `.cc`: what the user
//! sends with a scanner feedback report.

use std::rc::Rc;

/// `ash::ScannerFeedbackInfo`. The C++ `scoped_refptr<base::RefCountedMemory>`
/// is an `Rc` of the bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScannerFeedbackInfo {
    pub action_details: String,
    /// If `None`, no image is shown in the feedback form.
    pub screenshot: Option<Rc<[u8]>>,
}

impl ScannerFeedbackInfo {
    /// `ScannerFeedbackInfo(std::string action_details, screenshot)`.
    pub fn new(action_details: String, screenshot: Option<Rc<[u8]>>) -> Self {
        Self {
            action_details,
            screenshot,
        }
    }
}
