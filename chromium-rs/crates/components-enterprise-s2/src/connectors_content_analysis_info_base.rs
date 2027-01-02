// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/connectors/core/content_analysis_info_base.h`. This
//! header has no `.cc` file: it is the interface [`ContentAnalysisInfoBase`].
//!
//! The types that the C++ interface names and that no crate has are associated
//! types: the settings, the identity manager, the upload request, the reason,
//! the referrer chain entry and the extension info. The strings are bytes, as a
//! `std::string` holds them.

use url_s2::gurl::GURL;

/// `enterprise_connectors::ContentAnalysisInfoBase`.
pub trait ContentAnalysisInfoBase {
    /// `AnalysisSettings`.
    type AnalysisSettings;
    /// `signin::IdentityManager`.
    type IdentityManager;
    /// `BinaryUploadRequest`.
    type BinaryUploadRequest;
    /// `ContentAnalysisRequest::Reason`.
    type Reason;
    /// `safe_browsing::ReferrerChainEntry`.
    type ReferrerChainEntry;
    /// `safe_browsing::ExtensionTelemetryReportRequest::ExtensionInfo`.
    type ExtensionInfo;

    /// `InitializeRequest`: adds the shared fields to `request` before it is sent to
    /// the binary upload service. Connector-specific fields are added separately.
    fn initialize_request(
        &self,
        request: &mut Self::BinaryUploadRequest,
        include_enterprise_only_fields: bool,
    );

    /// `settings()`: the `AnalysisSettings` that apply to the scan.
    fn settings(&self) -> &Self::AnalysisSettings;

    /// `identity_manager()`: the identity manager of the browser context where
    /// the content analysis takes place. `None` where the C++ returns null.
    fn identity_manager(&self) -> Option<&Self::IdentityManager>;

    /// `user_action_requests_count()`.
    fn user_action_requests_count(&self) -> i32;

    /// `tab_title()`.
    fn tab_title(&self) -> Vec<u8>;

    /// `user_action_id()`.
    fn user_action_id(&self) -> Vec<u8>;

    /// `email()`.
    fn email(&self) -> Vec<u8>;

    /// `url()`.
    fn url(&self) -> &GURL;

    /// `tab_url()`.
    fn tab_url(&self) -> &GURL;

    /// `reason()`.
    fn reason(&self) -> Self::Reason;

    /// `referrer_chain()`.
    fn referrer_chain(&self) -> Vec<Self::ReferrerChainEntry>;

    /// `frame_url_chain()`.
    fn frame_url_chain(&self) -> Vec<Vec<u8>>;

    /// `GetContentAreaAccountEmail()`: computes and returns the user email of the
    /// content area.
    fn get_content_area_account_email(&self) -> Vec<u8>;

    /// `extension_initiator()`: the extension that started the action, if known.
    fn extension_initiator(&self) -> Option<Self::ExtensionInfo>;
}
