// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `ash/webui/os_feedback_ui/mojom/os_feedback_ui.mojom` that the
//! feedback backend uses: the feedback context, the report and its status.
//!
//! `chromium-mojom` does not have this mojom file, so the types are written
//! here. The enums of the feedback metrics are in
//! `ash_webui_s1::os_feedback_histogram_util`. The `String16` field is
//! `Vec<u16>`, as in `ash-webui-s2`.

use url_s2::gurl::GURL;

/// `mojom::FeedbackContext`. `Default` gives the values that the C++ struct has
/// when it is made with `New()`: the `bool` fields are `false`, and the
/// optional fields are `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedbackContext {
    pub email: Option<String>,
    pub wifi_debug_logs_allowed: bool,
    pub is_internal_account: bool,
    pub settings_search_do_not_record_metrics: bool,
    pub from_autofill: bool,
    pub autofill_metadata: Option<String>,
    pub page_url: Option<GURL>,
    pub extra_diagnostics: Option<String>,
    pub category_tag: Option<String>,
}

/// `mojom::SendReportStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SendReportStatus {
    #[default]
    Unknown = 0,
    Success = 1,
    Delayed = 2,
}

/// `mojom::AttachedFile`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachedFile {
    pub file_data: Vec<u8>,
    pub file_name: String,
}

/// `mojom::Report`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub feedback_context: FeedbackContext,
    pub description: Vec<u16>,
    pub attached_file: Option<AttachedFile>,
    pub include_system_logs_and_histograms: bool,
    pub include_screenshot: bool,
    pub contact_user_consent_granted: bool,
    pub send_bluetooth_logs: bool,
    pub send_wifi_debug_logs: bool,
    pub include_autofill_metadata: bool,
}
