// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/web/web_security_policy.h`.
//!
//! `WebSecurityPolicy` is a class of static functions that the header declares.
//! Their definitions are in a `.cc` file outside this slice, so the class is a
//! trait here, which the embedder implements. `WebString` is `&str`, and
//! `WebURL` is the URL text as `&str`.

use chromium_mojom::services::network::public::mojom::cors_origin_pattern::{
    CorsDomainMatchMode, CorsOriginAccessMatchPriority, CorsPortMatchMode,
};
use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;

/// The static functions of `blink::WebSecurityPolicy`.
pub trait WebSecurityPolicy {
    fn register_url_scheme_as_display_isolated(scheme: &str);
    fn register_url_scheme_as_allowing_service_workers(scheme: &str);
    fn register_url_scheme_as_allowing_wasm_eval_csp(scheme: &str);
    fn register_url_scheme_as_supporting_fetch_api(scheme: &str);
    fn register_url_scheme_as_first_party_when_top_level(scheme: &str);
    fn register_url_scheme_as_first_party_when_top_level_embedding_secure(scheme: &str);
    fn register_url_as_first_party_when_top_level_embedding_secure(url: &str);
    fn register_url_scheme_as_allowing_shared_array_buffers(scheme: &str);
    fn add_origin_access_allow_list_entry(
        source_origin: &str,
        destination_protocol: &str,
        destination_host: &str,
        destination_port: u16,
        domain_match_mode: CorsDomainMatchMode,
        port_match_mode: CorsPortMatchMode,
        priority: CorsOriginAccessMatchPriority,
    );
    fn add_origin_access_block_list_entry(
        source_origin: &str,
        destination_protocol: &str,
        destination_host: &str,
        destination_port: u16,
        domain_match_mode: CorsDomainMatchMode,
        port_match_mode: CorsPortMatchMode,
        priority: CorsOriginAccessMatchPriority,
    );
    fn clear_origin_access_list_for_origin(source_origin: &str);
    fn clear_origin_access_list();
    fn add_scheme_to_secure_context_safelist(scheme: &str);
    fn generate_referrer_header(policy: ReferrerPolicy, url: &str, referrer: &str) -> String;
    fn register_url_scheme_as_not_allowing_javascript_urls(scheme: &str);
    fn register_url_scheme_as_allowed_for_referrer(scheme: &str);
    fn register_url_scheme_as_error(scheme: &str);
    fn register_url_scheme_as_extension(scheme: &str);
    fn register_url_scheme_as_web_ui(scheme: &str);
    fn register_url_scheme_as_web_ui_untrusted(scheme: &str);
    fn register_url_scheme_as_isolated_app(scheme: &str);
    fn register_url_scheme_as_code_cache_with_hashing(scheme: &str);
    fn register_url_scheme_as_web_ui_bundled_bytecode(scheme: &str);
    fn register_url_scheme_as_direct_launch(scheme: &str);
    fn lock_scheme_registries();
}
