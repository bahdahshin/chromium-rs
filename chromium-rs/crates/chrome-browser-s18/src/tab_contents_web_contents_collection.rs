// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/tab_contents/web_contents_collection.h` and
//! `web_contents_collection.cc`.
//!
//! [`WebContentsCollection`] forwards the events of many `WebContents` to one
//! [`WebContentsCollectionObserver`], and tells which contents each event came
//! from. For every watched contents it keeps one [`ForwardingWebContentsObserver`],
//! which observes that contents through [`WebContentsObserverBase`].
//!
//! Differences from the C++:
//!
//! - The C++ `ForwardingWebContentsObserver` is a `content::WebContentsObserver`
//!   subclass that the contents call. Here its event methods are plain methods,
//!   which the event dispatcher of the contents calls with the forwarder that
//!   [`WebContentsCollection::forwarder`] returns. The forwarder stays in the
//!   contents' observer list through [`WebContentsObserverBase`], so the
//!   registration and removal are the same as in C++.
//! - A forwarder that a caller still holds after [`WebContentsCollection::stop_observing`]
//!   stays registered with its contents, and keeps forwarding the events it is
//!   called with, until the caller drops it. The C++ forwarder is deleted at
//!   that point.
//! - The forwarder reaches the collection through a `Weak` pointer, and the
//!   collection reaches its observer through a `Weak` pointer too. The C++
//!   observer "must outlive" the collection. If it is dropped earlier, the Rust
//!   collection makes no more calls to it.
//! - The `destroyed` event removes the forwarder from the map. A caller that
//!   runs an event must therefore hold an `Rc` to the forwarder while the event
//!   runs, as the C++ `this` pointer keeps the object alive.
//! - The map is keyed by the address of the contents, as in the C++ map. A
//!   forwarder holds a `Weak` to its contents, so that address is not reused
//!   while the forwarder exists.
//! - The collection is generic over the contents type `W`, which needs only
//!   [`ObservableWebContents`], and over the termination status type `S` of
//!   `RenderProcessGone`. The C++ uses `content::WebContents` and
//!   `base::TerminationStatus`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use content_public_s2::navigation_handle::NavigationHandle;
use content_public_s3::web_contents_observer::{ObservableWebContents, WebContentsObserverBase};

/// `WebContentsCollection::Observer`. Every method has an empty default, as in
/// the C++ class.
///
/// `W` is the contents type and `S` is `base::TerminationStatus`.
pub trait WebContentsCollectionObserver<W: ObservableWebContents + ?Sized, S> {
    /// `WebContentsDestroyed(content::WebContents*)`.
    fn web_contents_destroyed(&self, _web_contents: &W) {}

    /// `RenderProcessGone(content::WebContents*, base::TerminationStatus)`.
    fn render_process_gone(&self, _web_contents: &W, _status: S) {}

    /// `DidFinishNavigation(content::WebContents*, content::NavigationHandle*)`.
    fn did_finish_navigation(
        &self,
        _web_contents: &W,
        _navigation_handle: &mut dyn NavigationHandle,
    ) {
    }

    /// `DidStartLoading(content::WebContents*)`.
    fn did_start_loading(&self, _web_contents: &W) {}
}

/// The contents of an event, and the observer that the event goes to.
type Observed<W, S> = (Rc<W>, Rc<dyn WebContentsCollectionObserver<W, S>>);

/// The state that the collection and its forwarders share: the observer and
/// the map of forwarders. The C++ collection holds these as members.
struct Shared<W: ObservableWebContents + ?Sized, S> {
    observer: Weak<dyn WebContentsCollectionObserver<W, S>>,
    /// `web_contents_observers_`: the forwarders, by the address of their
    /// contents.
    forwarders: RefCell<BTreeMap<usize, Rc<ForwardingWebContentsObserver<W, S>>>>,
}

/// `WebContentsCollection::ForwardingWebContentsObserver`: observes one
/// contents and forwards its events to the collection's observer.
pub struct ForwardingWebContentsObserver<W: ObservableWebContents + ?Sized, S> {
    /// The observed contents, and the registration with them.
    base: WebContentsObserverBase<W>,
    /// `collection_` of the C++ class. The observer is reached through it.
    shared: Weak<Shared<W, S>>,
}

impl<W: ObservableWebContents + ?Sized, S> ForwardingWebContentsObserver<W, S> {
    /// `ForwardingWebContentsObserver(web_contents, observer, collection)`.
    fn new(web_contents: &Rc<W>, shared: &Rc<Shared<W, S>>) -> Rc<Self> {
        Rc::new(Self {
            base: WebContentsObserverBase::with_web_contents(web_contents),
            shared: Rc::downgrade(shared),
        })
    }

    /// `web_contents()`: the contents this forwarder observes, or `None` once
    /// they are gone.
    pub fn web_contents(&self) -> Option<Rc<W>> {
        self.base.web_contents()
    }

    /// `WebContentsDestroyed()`. Removes this forwarder from the collection,
    /// then notifies the observer. The forwarder may be dropped by the removal,
    /// so the caller holds an `Rc` to it while this runs.
    pub fn web_contents_destroyed(&self) {
        let (Some(web_contents), Some(shared)) = (self.web_contents(), self.shared.upgrade())
        else {
            return;
        };
        shared.web_contents_destroyed(&web_contents);
    }

    /// `PrimaryMainFrameRenderProcessGone(base::TerminationStatus)`.
    pub fn primary_main_frame_render_process_gone(&self, status: S) {
        if let Some((web_contents, observer)) = self.observed() {
            observer.render_process_gone(&web_contents, status);
        }
    }

    /// `DidFinishNavigation(content::NavigationHandle*)`.
    pub fn did_finish_navigation(&self, navigation_handle: &mut dyn NavigationHandle) {
        if let Some((web_contents, observer)) = self.observed() {
            observer.did_finish_navigation(&web_contents, navigation_handle);
        }
    }

    /// `DidStartLoading()`.
    pub fn did_start_loading(&self) {
        if let Some((web_contents, observer)) = self.observed() {
            observer.did_start_loading(&web_contents);
        }
    }

    /// The contents and the live observer, for one event. `None` when the
    /// contents are gone, the collection is gone, or the observer is gone.
    fn observed(&self) -> Option<Observed<W, S>> {
        let web_contents = self.web_contents()?;
        let shared = self.shared.upgrade()?;
        let observer = shared.observer.upgrade()?;
        Some((web_contents, observer))
    }
}

impl<W: ObservableWebContents + ?Sized, S> Shared<W, S> {
    /// `WebContentsCollection::WebContentsDestroyed`. The forwarder is removed
    /// before the observer is called, so that `RemoveObserver()` in the
    /// observer's callback does not use the removed forwarder.
    fn web_contents_destroyed(&self, web_contents: &Rc<W>) {
        // The removed forwarder is dropped at the end of this statement, after
        // the map borrow has ended.
        let removed = self.forwarders.borrow_mut().remove(&key(web_contents));
        drop(removed);
        if let Some(observer) = self.observer.upgrade() {
            observer.web_contents_destroyed(web_contents);
        }
    }
}

/// `WebContentsCollection`: watches many contents and forwards their events to
/// one observer.
pub struct WebContentsCollection<W: ObservableWebContents + ?Sized, S> {
    shared: Rc<Shared<W, S>>,
}

/// The address of the contents, used as the key of the map.
fn key<W: ?Sized>(web_contents: &Rc<W>) -> usize {
    Rc::as_ptr(web_contents).cast::<()>() as usize
}

impl<W: ObservableWebContents + ?Sized, S> WebContentsCollection<W, S> {
    /// `WebContentsCollection(Observer* observer)`. The observer must outlive
    /// the collection; it is held weakly.
    pub fn new(observer: &Rc<dyn WebContentsCollectionObserver<W, S>>) -> Self {
        Self {
            shared: Rc::new(Shared {
                observer: Rc::downgrade(observer),
                forwarders: RefCell::new(BTreeMap::new()),
            }),
        }
    }

    /// `StartObserving(content::WebContents*)`: starts forwarding the events of
    /// `web_contents` to the observer. Does nothing if it is already observed.
    pub fn start_observing(&self, web_contents: &Rc<W>) {
        let key = key(web_contents);
        if self.shared.forwarders.borrow().contains_key(&key) {
            return;
        }
        // The C++ CHECKs that the emplace inserted the element. The key was
        // absent just above, so the insert adds it.
        let forwarder = ForwardingWebContentsObserver::new(web_contents, &self.shared);
        self.shared.forwarders.borrow_mut().insert(key, forwarder);
    }

    /// `StopObserving(content::WebContents*)`: the observer receives no more
    /// events from `web_contents`.
    pub fn stop_observing(&self, web_contents: &Rc<W>) {
        // Dropped after the map borrow has ended, as dropping a forwarder
        // unregisters it from its contents.
        let removed = self
            .shared
            .forwarders
            .borrow_mut()
            .remove(&key(web_contents));
        drop(removed);
    }

    /// The forwarder of `web_contents`, if it is observed. The event dispatcher
    /// of the contents calls the events of the forwarder through this.
    pub fn forwarder(
        &self,
        web_contents: &Rc<W>,
    ) -> Option<Rc<ForwardingWebContentsObserver<W, S>>> {
        self.shared
            .forwarders
            .borrow()
            .get(&key(web_contents))
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use content_public_s3::base_stand_ins::ObserverId;
    use std::cell::Cell;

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
    use content_public_s2::frame_type::FrameType;
    use content_public_s2::global_request_id::GlobalRequestID;
    use content_public_s2::initiator_navigation_state::InitiatorNavigationState;
    use content_public_s2::navigation_discard_reason::NavigationDiscardReason;
    use content_public_s2::navigation_handle_timing::NavigationHandleTiming;
    use content_public_s2::navigation_ui_data::NavigationUIData;
    use content_public_s2::preloading_trigger_type::PreloadingTriggerType;
    use content_public_s2::prerender_host_id::PrerenderHostId;
    use content_public_s2::reload_type::ReloadType;
    use content_public_s2::restore_type::RestoreType;
    use net_base_s2::ip_endpoint::IPEndPoint;
    use net_base_s2::net_error_list::Error;
    use net_base_s4::isolation_info::IsolationInfo;
    use services_metrics_s1::ukm_source_id::SourceId;
    use ui_base_s1::page_transition_types::PageTransition;
    use url_s2::gurl::GURL;
    use url_s3::origin::Origin;

    /// A `NavigationHandle` that answers `get_navigation_id` with its number.
    /// The forwarder passes the handle on without calling it, so the other
    /// methods are never called in these tests.
    struct FakeNavigation {
        id: i64,
    }

    impl NavigationHandle for FakeNavigation {
        fn get_navigation_id(&self) -> i64 {
            self.id
        }
        fn get_next_page_ukm_source_id(&self) -> SourceId {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_url(&self) -> &GURL {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_in_main_frame(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_in_primary_main_frame(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_script_tool_invocation_id(&self) -> Option<&ToolInvocationToken> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_in_outermost_main_frame(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_in_prerendered_main_frame(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_prerendered_page_activation(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_prerender_host_id(&self) -> PrerenderHostId {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_in_fenced_frame_tree(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_guest_view_main_frame(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_navigating_frame_type(&self) -> FrameType {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_renderer_initiated(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_same_origin(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_frame_tree_node_id(&self) -> FrameTreeNodeId {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn navigation_start(&self) -> TimeTicks {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn navigation_input_start(&self) -> TimeTicks {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_navigation_handle_timing(&self) -> &NavigationHandleTiming {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn was_started_from_context_menu(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_searchable_form_url(&self) -> &GURL {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_searchable_form_encoding(&self) -> &str {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_reload_type(&self) -> ReloadType {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_restore_type(&self) -> RestoreType {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_base_url_for_data_url(&self) -> &GURL {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_post(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_request_method(&self) -> String {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_referrer(&self) -> &BlinkReferrer {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_referrer(&mut self, _referrer: BlinkReferrer) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn has_user_gesture(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn started_with_transient_activation(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn started_by_ad(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_source_location(&self) -> &SourceLocation {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_page_transition(&self) -> PageTransition {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_navigation_ui_data(&self) -> Option<&dyn NavigationUIData> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_external_protocol(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_served_from_back_forward_cache(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_page_activation(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_navigating_from_initial_empty_document(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_blocked_by_connection_allowlist(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_net_error_code(&self) -> Error {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_net_extended_error_code(&self) -> i32 {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_error_navigation_trigger(&self) -> Option<ErrorNavigationTrigger> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_previous_render_frame_host_id(&self) -> GlobalRenderFrameHostId {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_expected_render_process_host_id(&self) -> ChildProcessId {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_same_document(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_same_document_metrics_token(&self) -> Option<UnguessableToken> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_history(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn was_server_redirect(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_redirect_chain(&self) -> &[GURL] {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn has_committed(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_error_page(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn has_subframe_navigation_entry_committed(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn did_replace_entry(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_ignored_duplicate_navigation_count(&self) -> usize {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn should_update_history(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_previous_primary_main_frame_url(&self) -> &GURL {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_socket_address(&self) -> IPEndPoint {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_request_headers(&self) -> &HttpRequestHeaders {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn remove_request_header(&mut self, _header_name: &str) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_request_header(&mut self, _header_name: &str, _header_value: &str) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_response_headers(&self) -> Option<&HttpResponseHeaders> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_device_bound_session_usage(&self) -> DeviceBoundSessionUsage {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_ssl_info(&self) -> Option<&SSLInfo> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_isolation_info(&self) -> IsolationInfo {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_global_request_id(&self) -> &GlobalRequestID {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_download(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_form_submission(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn was_initiated_by_link_click(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_signed_exchange_inner_response(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn has_prefetched_alternative_subresource_signed_exchange(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn was_response_cached(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn network_accessed(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_href_translate(&self) -> &str {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_initiator_frame_token(&self) -> Option<&LocalFrameToken> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_script_injector_host(&self) -> &str {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_initiator_process_id(&self) -> ChildProcessId {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_initiator_origin(&self) -> Option<&Origin> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_initiator_base_url(&self) -> Option<&GURL> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_initiator_navigation_state(&self) -> Option<Rc<dyn InitiatorNavigationState>> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_dns_aliases(&self) -> &[String] {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_same_process(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_is_overriding_user_agent(&mut self, _override_ua: bool) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_silently_ignore_errors(&mut self) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_visited_link_salt(&mut self, _salt: u64) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn sandbox_flags_initiator(&self) -> WebSandboxFlags {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn sandbox_flags_inherited(&self) -> WebSandboxFlags {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn sandbox_flags_to_commit(&self) -> WebSandboxFlags {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_waiting_to_commit(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn was_resource_hints_received(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_pdf(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_navigation_timeout(&mut self, _timeout: TimeDelta) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn cancel_navigation_timeout(&mut self) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_allow_cookies_from_browser(&mut self, _allow_cookies_from_browser: bool) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_prerender_trigger_type(&self) -> PreloadingTriggerType {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_prerender_histogram_suffix(&self) -> String {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_prerender_host_reused(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_origin_to_commit(&self) -> Option<Origin> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_deferred_for_testing(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn existing_document_was_discarded(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_is_ad_tagged(&mut self) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn set_is_ad_tagged_by_host_filter(&mut self) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_ad_tagged_by_host_filter(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn get_navigation_discard_reason(&self) -> Option<NavigationDiscardReason> {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn needs_url_loader(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn is_initial_web_ui_navigation(&self) -> bool {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
        fn force_enable_origin_trials(&mut self, _trials: &[String]) {
            unreachable!("the navigation handle fake only answers get_navigation_id")
        }
    }

    /// A `WebContents` that keeps the observers registered with it, as
    /// `WebContentsImpl::AddObserver` and `RemoveObserver` do. `name` tells the
    /// contents apart in the events.
    struct FakeContents {
        name: usize,
        observers: RefCell<Vec<ObserverId>>,
    }

    impl FakeContents {
        fn new(name: usize) -> Rc<Self> {
            Rc::new(Self {
                name,
                observers: RefCell::new(Vec::new()),
            })
        }

        fn observer_count(&self) -> usize {
            self.observers.borrow().len()
        }
    }

    impl ObservableWebContents for FakeContents {
        fn add_observer(&self, observer: ObserverId) {
            let mut observers = self.observers.borrow_mut();
            assert!(
                !observers.contains(&observer),
                "an observer was added twice"
            );
            observers.push(observer);
        }

        fn remove_observer(&self, observer: ObserverId) {
            let mut observers = self.observers.borrow_mut();
            assert!(
                observers.contains(&observer),
                "an observer was removed but was not added"
            );
            observers.retain(|o| *o != observer);
        }
    }

    /// The events that the observer of the tests receives. The contents are
    /// given by their `name`.
    #[derive(Debug, PartialEq)]
    enum Event {
        Destroyed(usize),
        RenderProcessGone(usize, i32),
        DidFinishNavigation(usize, i64),
        DidStartLoading(usize),
    }

    /// The observer of the tests. It records the events in order.
    #[derive(Default)]
    struct TestObserver {
        events: RefCell<Vec<Event>>,
        /// The collection's state, set by [`setup`].
        shared: RefCell<Option<Weak<Shared<FakeContents, i32>>>>,
        /// At the `destroyed` event: whether the forwarder of the contents was
        /// still in the map, and whether the map could be borrowed mutably.
        destroyed_state: Cell<Option<(bool, bool)>>,
    }

    impl WebContentsCollectionObserver<FakeContents, i32> for TestObserver {
        fn web_contents_destroyed(&self, web_contents: &FakeContents) {
            let address = std::ptr::from_ref(web_contents).cast::<()>() as usize;
            let shared = self.shared.borrow().as_ref().and_then(Weak::upgrade);
            if let Some(shared) = shared {
                let present = shared.forwarders.borrow().contains_key(&address);
                let borrowable = shared.forwarders.try_borrow_mut().is_ok();
                self.destroyed_state.set(Some((present, borrowable)));
            }
            self.events
                .borrow_mut()
                .push(Event::Destroyed(web_contents.name));
        }

        fn render_process_gone(&self, web_contents: &FakeContents, status: i32) {
            self.events
                .borrow_mut()
                .push(Event::RenderProcessGone(web_contents.name, status));
        }

        fn did_finish_navigation(
            &self,
            web_contents: &FakeContents,
            navigation_handle: &mut dyn NavigationHandle,
        ) {
            self.events.borrow_mut().push(Event::DidFinishNavigation(
                web_contents.name,
                navigation_handle.get_navigation_id(),
            ));
        }

        fn did_start_loading(&self, web_contents: &FakeContents) {
            self.events
                .borrow_mut()
                .push(Event::DidStartLoading(web_contents.name));
        }
    }

    struct Setup {
        observer: Rc<TestObserver>,
        /// Keeps the observer alive: the collection holds it weakly.
        _keep_observer: Rc<dyn WebContentsCollectionObserver<FakeContents, i32>>,
        collection: WebContentsCollection<FakeContents, i32>,
    }

    fn setup() -> Setup {
        let observer = Rc::new(TestObserver::default());
        let keep_observer: Rc<dyn WebContentsCollectionObserver<FakeContents, i32>> =
            observer.clone();
        let collection = WebContentsCollection::new(&keep_observer);
        *observer.shared.borrow_mut() = Some(Rc::downgrade(&collection.shared));
        Setup {
            observer,
            _keep_observer: keep_observer,
            collection,
        }
    }

    fn events(setup: &Setup) -> Vec<Event> {
        std::mem::take(&mut *setup.observer.events.borrow_mut())
    }

    #[test]
    fn start_observing_registers_once_and_is_idempotent() {
        let setup = setup();
        let contents = FakeContents::new(1);
        setup.collection.start_observing(&contents);
        let first = setup.collection.forwarder(&contents).expect("observed");
        setup.collection.start_observing(&contents);
        let second = setup.collection.forwarder(&contents).expect("observed");
        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(contents.observer_count(), 1);
    }

    #[test]
    fn start_observing_gives_each_contents_its_own_forwarder() {
        let setup = setup();
        let a = FakeContents::new(1);
        let b = FakeContents::new(2);
        setup.collection.start_observing(&a);
        setup.collection.start_observing(&b);
        let forwarder_a = setup.collection.forwarder(&a).expect("observed");
        let forwarder_b = setup.collection.forwarder(&b).expect("observed");
        assert!(!Rc::ptr_eq(&forwarder_a, &forwarder_b));
        assert_eq!(a.observer_count(), 1);
        assert_eq!(b.observer_count(), 1);
        assert!(Rc::ptr_eq(&forwarder_a.web_contents().expect("alive"), &a));
        assert!(Rc::ptr_eq(&forwarder_b.web_contents().expect("alive"), &b));
        forwarder_b.did_start_loading();
        assert_eq!(events(&setup), vec![Event::DidStartLoading(2)]);
    }

    #[test]
    fn forwarder_is_none_before_start_observing() {
        let setup = setup();
        let contents = FakeContents::new(1);
        assert!(setup.collection.forwarder(&contents).is_none());
        assert_eq!(contents.observer_count(), 0);
    }

    #[test]
    fn stop_observing_removes_the_forwarder_and_the_registration() {
        let setup = setup();
        let contents = FakeContents::new(1);
        setup.collection.start_observing(&contents);
        setup.collection.stop_observing(&contents);
        assert!(setup.collection.forwarder(&contents).is_none());
        assert_eq!(contents.observer_count(), 0);
    }

    #[test]
    fn stop_observing_unobserved_contents_does_nothing() {
        let setup = setup();
        let contents = FakeContents::new(1);
        setup.collection.stop_observing(&contents);
        assert_eq!(contents.observer_count(), 0);
        assert!(events(&setup).is_empty());
    }

    #[test]
    fn start_observing_after_stop_registers_again() {
        let setup = setup();
        let contents = FakeContents::new(1);
        setup.collection.start_observing(&contents);
        let first = setup.collection.forwarder(&contents).expect("observed");
        setup.collection.stop_observing(&contents);
        // The caller's handle keeps the forwarder registered, so drop it first.
        drop(first);
        assert_eq!(contents.observer_count(), 0);
        setup.collection.start_observing(&contents);
        assert!(setup.collection.forwarder(&contents).is_some());
        assert_eq!(contents.observer_count(), 1);
    }

    #[test]
    fn forwards_render_process_gone_with_its_contents() {
        let setup = setup();
        let contents = FakeContents::new(7);
        setup.collection.start_observing(&contents);
        let forwarder = setup.collection.forwarder(&contents).expect("observed");
        forwarder.primary_main_frame_render_process_gone(11);
        assert_eq!(events(&setup), vec![Event::RenderProcessGone(7, 11)]);
    }

    #[test]
    fn forwards_did_finish_navigation_with_the_same_handle() {
        let setup = setup();
        let contents = FakeContents::new(7);
        setup.collection.start_observing(&contents);
        let forwarder = setup.collection.forwarder(&contents).expect("observed");
        let mut navigation = FakeNavigation { id: 42 };
        forwarder.did_finish_navigation(&mut navigation);
        assert_eq!(events(&setup), vec![Event::DidFinishNavigation(7, 42)]);
    }

    #[test]
    fn forwards_did_start_loading_with_its_contents() {
        let setup = setup();
        let contents = FakeContents::new(7);
        setup.collection.start_observing(&contents);
        let forwarder = setup.collection.forwarder(&contents).expect("observed");
        forwarder.did_start_loading();
        assert_eq!(events(&setup), vec![Event::DidStartLoading(7)]);
    }

    #[test]
    fn destroyed_removes_the_forwarder_before_the_observer_is_called() {
        let setup = setup();
        let contents = FakeContents::new(3);
        setup.collection.start_observing(&contents);
        let forwarder = setup.collection.forwarder(&contents).expect("observed");
        forwarder.web_contents_destroyed();
        // The observer saw the map without the forwarder, and the map was not
        // borrowed while the observer ran.
        assert_eq!(setup.observer.destroyed_state.get(), Some((false, true)));
        assert_eq!(events(&setup), vec![Event::Destroyed(3)]);
        assert!(setup.collection.forwarder(&contents).is_none());
        // The forwarder was removed from the map, and the caller's handle is
        // the last one. Dropping it removes the registration.
        assert_eq!(contents.observer_count(), 1);
        drop(forwarder);
        assert_eq!(contents.observer_count(), 0);
    }

    #[test]
    fn a_dropped_observer_receives_no_events() {
        let setup = setup();
        let contents = FakeContents::new(5);
        setup.collection.start_observing(&contents);
        let forwarder = setup.collection.forwarder(&contents).expect("observed");
        let weak_observer = Rc::downgrade(&setup.observer);
        let Setup {
            observer,
            _keep_observer,
            collection: _,
        } = setup;
        drop(_keep_observer);
        drop(observer);
        assert!(weak_observer.upgrade().is_none());
        // The collection holds the observer weakly, so these calls reach nobody
        // and do not panic.
        forwarder.primary_main_frame_render_process_gone(1);
        forwarder.did_start_loading();
        forwarder.web_contents_destroyed();
    }
}
