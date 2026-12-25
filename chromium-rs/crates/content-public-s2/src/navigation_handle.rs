// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/navigation_handle.h` and `.cc`: the handle of one
//! navigation, which the embedder uses to read it and to change some of it.
//!
//! This is the part of the interface that uses types of this port. The
//! methods that return or take the embedder objects of other slices
//! (`WebContents`, `RenderFrameHost`, `SiteInstance`, `NavigationEntry`,
//! `ProcessSelectionUserData`, the commit-deferring condition, the Java
//! handle, the content settings and the runtime feature state) are not here.
//! They are listed in `lib.rs`. Getters take `&self`. Setters take `&mut self`,
//! because the getters return references to the stored values.

use crate::frame_type::FrameType;
use crate::global_request_id::GlobalRequestID;
use crate::initiator_navigation_state::InitiatorNavigationState;
use crate::navigation_discard_reason::NavigationDiscardReason;
use crate::navigation_handle_timing::NavigationHandleTiming;
use crate::navigation_ui_data::NavigationUIData;
use crate::preloading_trigger_type::PreloadingTriggerType;
use crate::prerender_host_id::PrerenderHostId;
use crate::reload_type::ReloadType;
use crate::restore_type::RestoreType;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::token::UnguessableToken;
use chromium_mojom::services::network::public::mojom::device_bound_sessions::DeviceBoundSessionUsage;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::source_location::SourceLocation;
use chromium_mojom::services::network::public::mojom::ssl_info::SSLInfo;
use chromium_mojom::services::network::public::mojom::web_sandbox_flags::WebSandboxFlags;
use chromium_mojom::third_party::blink::public::mojom::loader::referrer::Referrer as BlinkReferrer;
use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::{
    LocalFrameToken, ToolInvocationToken,
};
use content_public_s1::child_process_id::ChildProcessId;
use content_public_s1::error_navigation_trigger::ErrorNavigationTrigger;
use content_public_s1::frame_tree_node_id::FrameTreeNodeId;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::Error;
use net_base_s4::isolation_info::IsolationInfo;
use services_metrics_s1::ukm_source_id::SourceId;
use std::rc::Rc;
use ui_base_s1::page_transition_types::PageTransition;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `content::NavigationHandle`. The embedder gets it for a navigation.
pub trait NavigationHandle {
    /// `GetNavigationId()`.
    fn get_navigation_id(&self) -> i64;
    /// `GetNextPageUkmSourceId()`.
    fn get_next_page_ukm_source_id(&self) -> SourceId;
    /// `GetURL()`.
    fn get_url(&self) -> &GURL;
    /// `IsInMainFrame()`.
    fn is_in_main_frame(&self) -> bool;
    /// `IsInPrimaryMainFrame()`.
    fn is_in_primary_main_frame(&self) -> bool;
    /// `GetScriptToolInvocationId()`.
    fn get_script_tool_invocation_id(&self) -> Option<&ToolInvocationToken>;
    /// `IsInOutermostMainFrame()`.
    fn is_in_outermost_main_frame(&self) -> bool;
    /// `IsInPrerenderedMainFrame()`.
    fn is_in_prerendered_main_frame(&self) -> bool;
    /// `IsPrerenderedPageActivation()`.
    fn is_prerendered_page_activation(&self) -> bool;
    /// `GetPrerenderHostId()`.
    fn get_prerender_host_id(&self) -> PrerenderHostId;
    /// `IsInFencedFrameTree()`.
    fn is_in_fenced_frame_tree(&self) -> bool;
    /// `IsGuestViewMainFrame()`.
    fn is_guest_view_main_frame(&self) -> bool;
    /// `GetNavigatingFrameType()`.
    fn get_navigating_frame_type(&self) -> FrameType;
    /// `IsRendererInitiated()`.
    fn is_renderer_initiated(&self) -> bool;
    /// `IsSameOrigin()`.
    fn is_same_origin(&self) -> bool;
    /// `GetFrameTreeNodeId()`.
    fn get_frame_tree_node_id(&self) -> FrameTreeNodeId;
    /// `NavigationStart()`.
    fn navigation_start(&self) -> TimeTicks;
    /// `NavigationInputStart()`.
    fn navigation_input_start(&self) -> TimeTicks;
    /// `GetNavigationHandleTiming()`.
    fn get_navigation_handle_timing(&self) -> &NavigationHandleTiming;
    /// `WasStartedFromContextMenu()`.
    fn was_started_from_context_menu(&self) -> bool;
    /// `GetSearchableFormURL()`.
    fn get_searchable_form_url(&self) -> &GURL;
    /// `GetSearchableFormEncoding()`.
    fn get_searchable_form_encoding(&self) -> &str;
    /// `GetReloadType()`.
    fn get_reload_type(&self) -> ReloadType;
    /// `GetRestoreType()`.
    fn get_restore_type(&self) -> RestoreType;
    /// `GetBaseURLForDataURL()`.
    fn get_base_url_for_data_url(&self) -> &GURL;
    /// `IsPost()`.
    fn is_post(&self) -> bool;
    /// `GetRequestMethod()`.
    fn get_request_method(&self) -> String;
    /// `GetReferrer()`.
    fn get_referrer(&self) -> &BlinkReferrer;
    /// `SetReferrer(blink::mojom::ReferrerPtr)`.
    fn set_referrer(&mut self, referrer: BlinkReferrer);
    /// `HasUserGesture()`.
    fn has_user_gesture(&self) -> bool;
    /// `StartedWithTransientActivation()`.
    fn started_with_transient_activation(&self) -> bool;
    /// `StartedByAd()`.
    fn started_by_ad(&self) -> bool;
    /// `GetSourceLocation()`.
    fn get_source_location(&self) -> &SourceLocation;
    /// `GetPageTransition()`.
    fn get_page_transition(&self) -> PageTransition;
    /// `GetNavigationUIData()`: `None` when there is no data.
    fn get_navigation_ui_data(&self) -> Option<&dyn NavigationUIData>;
    /// `IsExternalProtocol()`.
    fn is_external_protocol(&self) -> bool;
    /// `IsServedFromBackForwardCache()`.
    fn is_served_from_back_forward_cache(&self) -> bool;
    /// `IsPageActivation()`.
    fn is_page_activation(&self) -> bool;
    /// `IsNavigatingFromInitialEmptyDocument()`.
    fn is_navigating_from_initial_empty_document(&self) -> bool;
    /// `IsBlockedByConnectionAllowlist()`.
    fn is_blocked_by_connection_allowlist(&self) -> bool;
    /// `GetNetErrorCode()`.
    fn get_net_error_code(&self) -> Error;
    /// `GetNetExtendedErrorCode()`.
    fn get_net_extended_error_code(&self) -> i32;
    /// `GetErrorNavigationTrigger()`.
    fn get_error_navigation_trigger(&self) -> Option<ErrorNavigationTrigger>;
    /// `GetPreviousRenderFrameHostId()`.
    fn get_previous_render_frame_host_id(&self) -> GlobalRenderFrameHostId;
    /// `GetExpectedRenderProcessHostId()`.
    fn get_expected_render_process_host_id(&self) -> ChildProcessId;
    /// `IsSameDocument()`.
    fn is_same_document(&self) -> bool;
    /// `GetSameDocumentMetricsToken()`.
    fn get_same_document_metrics_token(&self) -> Option<UnguessableToken>;
    /// `IsHistory()`.
    fn is_history(&self) -> bool;
    /// `WasServerRedirect()`.
    fn was_server_redirect(&self) -> bool;
    /// `GetRedirectChain()`.
    fn get_redirect_chain(&self) -> &[GURL];
    /// `HasCommitted()`.
    fn has_committed(&self) -> bool;
    /// `IsErrorPage()`.
    fn is_error_page(&self) -> bool;
    /// `HasSubframeNavigationEntryCommitted()`.
    fn has_subframe_navigation_entry_committed(&self) -> bool;
    /// `DidReplaceEntry()`.
    fn did_replace_entry(&self) -> bool;
    /// `GetIgnoredDuplicateNavigationCount()`.
    fn get_ignored_duplicate_navigation_count(&self) -> usize;
    /// `ShouldUpdateHistory()`.
    fn should_update_history(&self) -> bool;
    /// `GetPreviousPrimaryMainFrameURL()`.
    fn get_previous_primary_main_frame_url(&self) -> &GURL;
    /// `GetSocketAddress()`.
    fn get_socket_address(&self) -> IPEndPoint;
    /// `GetRequestHeaders()`.
    fn get_request_headers(&self) -> &HttpRequestHeaders;
    /// `RemoveRequestHeader(std::string_view)`.
    fn remove_request_header(&mut self, header_name: &str);
    /// `SetRequestHeader(std::string_view, std::string_view)`.
    fn set_request_header(&mut self, header_name: &str, header_value: &str);
    /// `GetResponseHeaders()`: `None` for a null pointer.
    fn get_response_headers(&self) -> Option<&HttpResponseHeaders>;
    /// `GetDeviceBoundSessionUsage()`.
    fn get_device_bound_session_usage(&self) -> DeviceBoundSessionUsage;
    /// `GetSSLInfo()`.
    fn get_ssl_info(&self) -> Option<&SSLInfo>;
    /// `GetIsolationInfo()`.
    fn get_isolation_info(&self) -> IsolationInfo;
    /// `GetGlobalRequestID()`.
    fn get_global_request_id(&self) -> &GlobalRequestID;
    /// `IsDownload()`.
    fn is_download(&self) -> bool;
    /// `IsFormSubmission()`.
    fn is_form_submission(&self) -> bool;
    /// `WasInitiatedByLinkClick()`.
    fn was_initiated_by_link_click(&self) -> bool;
    /// `IsSignedExchangeInnerResponse()`.
    fn is_signed_exchange_inner_response(&self) -> bool;
    /// `HasPrefetchedAlternativeSubresourceSignedExchange()`.
    fn has_prefetched_alternative_subresource_signed_exchange(&self) -> bool;
    /// `WasResponseCached()`.
    fn was_response_cached(&self) -> bool;
    /// `NetworkAccessed()`.
    fn network_accessed(&self) -> bool;
    /// `GetHrefTranslate()`.
    fn get_href_translate(&self) -> &str;
    /// `GetInitiatorFrameToken()`.
    fn get_initiator_frame_token(&self) -> Option<&LocalFrameToken>;
    /// `GetScriptInjectorHost()`.
    fn get_script_injector_host(&self) -> &str;
    /// `GetInitiatorProcessId()`.
    fn get_initiator_process_id(&self) -> ChildProcessId;
    /// `GetInitiatorOrigin()`.
    fn get_initiator_origin(&self) -> Option<&Origin>;
    /// `GetInitiatorBaseUrl()`.
    fn get_initiator_base_url(&self) -> Option<&GURL>;
    /// `GetInitiatorNavigationState()`.
    fn get_initiator_navigation_state(&self) -> Option<Rc<dyn InitiatorNavigationState>>;
    /// `GetDnsAliases()`.
    fn get_dns_aliases(&self) -> &[String];
    /// `IsSameProcess()`.
    fn is_same_process(&self) -> bool;
    /// `SetIsOverridingUserAgent(bool)`.
    fn set_is_overriding_user_agent(&mut self, override_ua: bool);
    /// `SetSilentlyIgnoreErrors()`.
    fn set_silently_ignore_errors(&mut self);
    /// `SetVisitedLinkSalt(uint64_t)`.
    fn set_visited_link_salt(&mut self, salt: u64);
    /// `SandboxFlagsInitiator()`.
    fn sandbox_flags_initiator(&self) -> WebSandboxFlags;
    /// `SandboxFlagsInherited()`.
    fn sandbox_flags_inherited(&self) -> WebSandboxFlags;
    /// `SandboxFlagsToCommit()`.
    fn sandbox_flags_to_commit(&self) -> WebSandboxFlags;
    /// `IsWaitingToCommit()`.
    fn is_waiting_to_commit(&self) -> bool;
    /// `WasResourceHintsReceived()`.
    fn was_resource_hints_received(&self) -> bool;
    /// `IsPdf()`.
    fn is_pdf(&self) -> bool;
    /// `SetNavigationTimeout(base::TimeDelta)`.
    fn set_navigation_timeout(&mut self, timeout: TimeDelta) -> bool;
    /// `CancelNavigationTimeout()`.
    fn cancel_navigation_timeout(&mut self);
    /// `SetAllowCookiesFromBrowser(bool)`.
    fn set_allow_cookies_from_browser(&mut self, allow_cookies_from_browser: bool);
    /// `GetPrerenderTriggerType()`.
    fn get_prerender_trigger_type(&self) -> PreloadingTriggerType;
    /// `GetPrerenderHistogramSuffix()`.
    fn get_prerender_histogram_suffix(&self) -> String;
    /// `IsPrerenderHostReused()`.
    fn is_prerender_host_reused(&self) -> bool;
    /// `GetOriginToCommit()`.
    fn get_origin_to_commit(&self) -> Option<Origin>;
    /// `IsDeferredForTesting()`.
    fn is_deferred_for_testing(&self) -> bool;
    /// `ExistingDocumentWasDiscarded()`.
    fn existing_document_was_discarded(&self) -> bool;
    /// `SetIsAdTagged()`.
    fn set_is_ad_tagged(&mut self);
    /// `SetIsAdTaggedByHostFilter()`.
    fn set_is_ad_tagged_by_host_filter(&mut self);
    /// `IsAdTaggedByHostFilter()`.
    fn is_ad_tagged_by_host_filter(&self) -> bool;
    /// `GetNavigationDiscardReason()`.
    fn get_navigation_discard_reason(&self) -> Option<NavigationDiscardReason>;
    /// `NeedsUrlLoader()`.
    fn needs_url_loader(&self) -> bool;
    /// `IsInitialWebUINavigation()`.
    fn is_initial_web_ui_navigation(&self) -> bool;
    /// `ForceEnableOriginTrials(const std::vector<std::string>&)`.
    fn force_enable_origin_trials(&mut self, trials: &[String]);
}
