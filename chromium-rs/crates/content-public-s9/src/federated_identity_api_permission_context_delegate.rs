// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/webid/federated_identity_api_permission_context_delegate.{h,cc}`.

use content_public_s7::stand_ins::RenderFrameHost;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `FederatedIdentityApiPermissionContextDelegate::PermissionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionStatus {
    Granted,
    BlockedVariations,
    BlockedSettings,
    BlockedEmbargo,
}

/// `content::FederatedIdentityApiPermissionContextDelegate`.
pub trait FederatedIdentityApiPermissionContextDelegate {
    fn get_api_permission_status(&mut self, relying_party_embedder: &Origin) -> PermissionStatus;

    fn record_dismiss_and_embargo(&mut self, relying_party_embedder: &Origin);

    fn remove_embargo_and_reset_counts(&mut self, relying_party_embedder: &Origin);

    /// The C++ default returns false.
    fn should_complete_request_immediately(&self) -> bool {
        false
    }

    fn has_third_party_cookies_access(
        &self,
        host: &mut dyn RenderFrameHost,
        provider_url: &GURL,
        relying_party_embedder: &Origin,
    ) -> bool;

    fn are_third_party_cookies_enabled_in_settings(&self) -> bool;
}
