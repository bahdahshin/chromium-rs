// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/url_checker/url_checker_delegate.h`.
//!
//! `UrlCheckerDelegate` is the interface that the URL checker and the
//! resource throttles use for the operations that embedders handle in their
//! own way. C++ has `base::RefCountedThreadSafe<UrlCheckerDelegate>`; here
//! the delegate is shared with `Rc` or `Arc` by the caller, and every method
//! takes `&self`, so an implementation that changes state uses interior
//! mutability. The C++ comment says that the methods are called only on the
//! IO thread. The Rust trait does not enforce that.
//!
//! The `content::WebContents*` that C++ passes as a `WebContents::Getter` or
//! a `RepeatingCallback<WebContents*()>` is the associated type
//! [`UrlCheckerDelegate::WebContents`]. A null pointer is `None`. The C++
//! `security_interstitials::UnsafeResource` holds a
//! `safe_browsing::ThreatMetadata`. The Rust `UnsafeResource` in
//! `components_prefs_s2` takes the metadata as a type parameter, so the trait
//! names it as the associated type [`UrlCheckerDelegate::ThreatMetadata`].
//! `SafeBrowsingDatabaseManager` and `BaseUIManager` are associated types too,
//! because this crate does not port them.

use chromium_base::token::UnguessableToken;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders;
use chromium_proto::components::safe_browsing::core::common::proto::csd::ClientSafeBrowsingReportRequest;
use components_prefs_s2::unsafe_resource::UnsafeResource;
use components_safe_browsing_s4::sb_protocol_manager_util::SbThreatTypeSet;
use url_s2::gurl::GURL;

/// The getter that C++ calls `WebContents::OnceGetter`, or the
/// `base::RepeatingCallback<content::WebContents*()>`. It returns `None` when
/// C++ returns a null pointer.
pub type WebContentsGetter<'a, W> = &'a dyn Fn() -> Option<W>;

/// `UrlCheckerDelegate`: the operations that differ between embedders.
pub trait UrlCheckerDelegate {
    /// The handle for `content::WebContents`.
    type WebContents;
    /// The `M` of `security_interstitials::UnsafeResource<M>`.
    type ThreatMetadata;
    /// `SafeBrowsingDatabaseManager`.
    type DatabaseManager: ?Sized;
    /// `BaseUIManager`.
    type UiManager: ?Sized;

    /// Destroys NoStatePrefetch contents if necessary. The getter is a
    /// `WebContents::OnceGetter`, which runs at most once.
    fn maybe_destroy_no_state_prefetch_contents(
        &self,
        web_contents_getter: Box<dyn FnOnce() -> Option<Self::WebContents> + '_>,
    );

    /// Starts displaying the SafeBrowsing interstitial page.
    fn start_displaying_blocking_page_helper(
        &self,
        resource: &UnsafeResource<Self::ThreatMetadata>,
        method: &str,
        headers: &HttpRequestHeaders,
        has_user_gesture: bool,
    );

    /// An allowlisted URL is considered safe and therefore won't be checked
    /// with the SafeBrowsing database.
    fn is_url_allowlisted(&self, url: &GURL) -> bool;

    /// Sets the Safe Browsing allowlist domains. If the url being checked
    /// matches one of the domains in `allowlist_domains`, it is considered
    /// safe and therefore won't be checked with the SafeBrowsing database. If
    /// the current platform doesn't support the allowlist policy, this
    /// function does nothing.
    fn set_policy_allowlist_domains(&self, allowlist_domains: &[String]);

    /// Returns true if the entire request won't be checked, including the
    /// original URL and redirects.
    ///
    /// If neither `render_process_id` nor `render_frame_token` is a sentinel
    /// value, they identify the frame making the request. Otherwise
    /// `frame_tree_node_id` is used. `frame_tree_node_id` can also be a
    /// sentinel value, if a request is not associated with a frame. The
    /// meaning of these ids and their sentinel values is in
    /// `content::RenderFrameHost`.
    fn should_skip_request_check(
        &self,
        original_url: &GURL,
        frame_tree_node_id: i32,
        render_process_id: i32,
        render_frame_token: Option<&UnguessableToken>,
        originated_from_service_worker: bool,
    ) -> bool;

    /// Notifies the SafeBrowsing Trigger Manager that a suspicious site has
    /// been detected. The getter says which tab the site was detected on.
    fn notify_suspicious_site_detected(
        &self,
        web_contents_getter: WebContentsGetter<'_, Self::WebContents>,
    );

    /// Displays the suspicious site warning and lets the user decide to
    /// continue or not.
    fn show_suspicious_site_warning(
        &self,
        resource: &UnsafeResource<Self::ThreatMetadata>,
        web_contents_getter: WebContentsGetter<'_, Self::WebContents>,
    );

    /// Sends a CSBRR through the UI manager to report the discrepancy info
    /// from URL real-time and hash real-time lookups.
    fn send_url_real_time_and_hash_real_time_discrepancy_report(
        &self,
        report: Box<ClientSafeBrowsingReportRequest>,
        web_contents_getter: WebContentsGetter<'_, Self::WebContents>,
    );

    /// Returns whether the user has enhanced protection enabled, which decides
    /// whether suspicious site warnings are shown.
    fn are_suspicious_site_warnings_allowed(
        &self,
        web_contents_getter: WebContentsGetter<'_, Self::WebContents>,
    ) -> bool;

    /// Returns whether the user has enhanced protection enabled, which decides
    /// whether the background HPRT lookups can be sent.
    fn are_background_hash_real_time_sample_lookups_allowed(
        &self,
        web_contents_getter: WebContentsGetter<'_, Self::WebContents>,
    ) -> bool;

    /// The threat types that are checked.
    fn get_threat_types(&self) -> &SbThreatTypeSet;

    /// The database manager. `None` if there is none (a null pointer in C++).
    fn get_database_manager(&self) -> Option<&Self::DatabaseManager>;

    /// The UI manager. `None` if there is none (a null pointer in C++).
    fn get_ui_manager(&self) -> Option<&Self::UiManager>;
}
