// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/utils/url_loader_factory_params.{h,cc}`.

use chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides;
use chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo;
use chromium_mojom::services::network::public::mojom::network_context::{
    TrustTokenOperationPolicyVerdict, URLLoaderFactoryParams,
};
use chromium_mojom::services::network::public::mojom::originating_process_id::{
    BrowserProcessId, OriginatingProcessId,
};

/// `safe_browsing::GetUrlLoaderFactoryParams()`: the params of the Safe Browsing
/// URLLoaderFactory. The factory is trusted and runs in the browser process,
/// with ORB disabled. Every other field has the default that the mojom file
/// gives, as the C++ `New()` does.
#[must_use]
pub fn get_url_loader_factory_params() -> URLLoaderFactoryParams {
    URLLoaderFactoryParams {
        process_id: OriginatingProcessId::BrowserProcessId(BrowserProcessId {}),
        request_initiator_origin_lock: None,
        is_orb_enabled: false,
        ignore_isolated_world_origin: true,
        isolated_world_origin_lock: None,
        unsafe_non_webby_initiator: false,
        disable_web_security: false,
        header_client: None,
        isolation_info: IsolationInfo::default(),
        disable_secure_dns: false,
        is_trusted: true,
        is_outermost_main_frame: false,
        automatically_assign_isolation_info: false,
        top_frame_id: None,
        factory_override: None,
        client_security_state: None,
        coep_reporter: None,
        dip_reporter: None,
        cookie_observer: None,
        trust_token_observer: None,
        shared_dictionary_observer: None,
        url_loader_network_observer: None,
        devtools_observer: None,
        device_bound_session_observer: None,
        trust_token_issuance_policy: TrustTokenOperationPolicyVerdict::kPotentiallyPermit,
        trust_token_redemption_policy: TrustTokenOperationPolicyVerdict::kPotentiallyPermit,
        debug_tag: String::new(),
        cookie_setting_overrides: CookieSettingOverrides::default(),
        devtools_cookie_setting_overrides: CookieSettingOverrides::default(),
        require_cross_site_request_for_cookies: false,
        ignore_factory_reset: false,
        is_main_frame_origin_recently_accessed: false,
        renderer_accessible_http_cache_write_enabled: false,
        network_restrictions_id: None,
        prefer_factory_site_for_cookies: false,
        target_network: None,
        is_storage_access_potentially_allowed: true,
        devtools_throttling_profile_id: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_browser_process_trusted_and_orb_disabled() {
        let params = get_url_loader_factory_params();
        assert!(matches!(
            params.process_id,
            OriginatingProcessId::BrowserProcessId(_)
        ));
        assert!(!params.is_orb_enabled);
        assert!(params.is_trusted);
    }

    #[test]
    fn other_fields_have_the_mojom_defaults() {
        let params = get_url_loader_factory_params();
        // These defaults are `true` in the mojom file, not `false`.
        assert!(params.ignore_isolated_world_origin);
        assert!(params.is_storage_access_potentially_allowed);
        assert_eq!(
            params.trust_token_issuance_policy,
            TrustTokenOperationPolicyVerdict::kPotentiallyPermit
        );
        assert_eq!(
            params.trust_token_redemption_policy,
            TrustTokenOperationPolicyVerdict::kPotentiallyPermit
        );
        assert!(params.debug_tag.is_empty());
        assert!(params.header_client.is_none());
        assert!(params.network_restrictions_id.is_none());
        assert!(!params.disable_web_security);
        assert!(!params.disable_secure_dns);
    }
}
