// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/web_contents_observer.{h,cc}`: an object that
//! watches one `WebContents`, and gets its events.
//!
//! The C++ class has about 130 virtual event methods, each with an empty body.
//! Here they are the methods of [`WebContentsObserver`], with empty default
//! bodies. The state (the contents that the observer watches) is
//! [`WebContentsObserverBase`], which the observer keeps as a field.
//!
//! The trait is generic over the contents type `W`. The types of the events
//! that belong to the contents (frames, pages, widgets, and the rest) are
//! `W`'s associated types, and the events of other slices are associated types
//! of [`WebContentsObserver`].
//!
//! The events take `&self`. The implementation keeps its state in cells, so an
//! event can run while the observer is in the contents' list.

use crate::base_stand_ins::ObserverId;
use crate::web_contents::WebContents;
use chromium_base::time::TimeTicks;
use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
use components_viz_s1::vertical_scroll_direction::VerticalScrollDirection;
use content_public_s1::allow_service_worker_result::AllowServiceWorkerResult;
use content_public_s1::frame_tree_node_id::FrameTreeNodeId;
use content_public_s2::global_request_id::GlobalRequestID;
use content_public_s2::navigation_entry::NavigationEntry;
use content_public_s2::navigation_handle::NavigationHandle;
use content_public_s2::referrer::Referrer;
use content_public_s2::visibility::Visibility;
use content_public_s2::web_contents_capability_type::WebContentsCapabilityType;
use std::rc::{Rc, Weak};
use ui_base_s1::page_transition_types::PageTransition;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;

/// What a `WebContents` provides to its observers: `WebContentsImpl::AddObserver`
/// and `RemoveObserver`. The list is in `WebContentsImpl`, which is in another
/// slice.
pub trait ObservableWebContents {
    /// `AddObserver(WebContentsObserver*)`.
    fn add_observer(&self, observer: ObserverId);

    /// `RemoveObserver(WebContentsObserver*)`.
    fn remove_observer(&self, observer: ObserverId);
}

/// `WebContentsObserver::web_contents_`, with the constructors, `Observe`,
/// `ResetWebContents`, `web_contents()` and the destructor of the C++ class.
///
/// The contents are a `Weak` pointer, as the C++ pointer is not owned. The
/// observer adds itself to the contents when it observes them, and removes
/// itself when it stops observing or is dropped.
pub struct WebContentsObserverBase<W: ObservableWebContents + ?Sized> {
    id: ObserverId,
    web_contents: Option<Weak<W>>,
}

impl<W: ObservableWebContents + ?Sized> WebContentsObserverBase<W> {
    /// `WebContentsObserver()`: observes nothing yet.
    pub fn new() -> Self {
        Self {
            id: ObserverId::next(),
            web_contents: None,
        }
    }

    /// `WebContentsObserver(WebContents*)`: observes `web_contents`.
    pub fn with_web_contents(web_contents: &Rc<W>) -> Self {
        let mut base = Self::new();
        base.observe(Some(web_contents));
        base
    }

    /// `web_contents() const`: the contents that are observed, or `None` when
    /// there are none, or they are gone.
    pub fn web_contents(&self) -> Option<Rc<W>> {
        self.web_contents.as_ref().and_then(Weak::upgrade)
    }

    /// `Observe(WebContents*)`: stops observing the current contents, and
    /// starts observing `web_contents`. It does nothing when they are the
    /// same.
    pub fn observe(&mut self, web_contents: Option<&Rc<W>>) {
        let same = match (&self.web_contents, web_contents) {
            (None, None) => true,
            (Some(current), Some(new)) => Weak::ptr_eq(current, &Rc::downgrade(new)),
            _ => false,
        };
        if same {
            return;
        }
        if let Some(current) = self.web_contents() {
            current.remove_observer(self.id);
        }
        self.web_contents = web_contents.map(Rc::downgrade);
        if let Some(new) = web_contents {
            new.add_observer(self.id);
        }
    }

    /// `ResetWebContents()`: forgets the contents, and removes the observer
    /// from them.
    pub fn reset_web_contents(&mut self) {
        if let Some(current) = self.web_contents() {
            current.remove_observer(self.id);
        }
        self.web_contents = None;
    }
}

impl<W: ObservableWebContents + ?Sized> Default for WebContentsObserverBase<W> {
    fn default() -> Self {
        Self::new()
    }
}

impl<W: ObservableWebContents + ?Sized> Drop for WebContentsObserverBase<W> {
    /// `~WebContentsObserver()`: removes the observer from the contents.
    fn drop(&mut self) {
        self.reset_web_contents();
    }
}

/// `WebContentsObserver::MediaPlayerInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaPlayerInfo {
    /// `has_video`.
    pub has_video: bool,
    /// `has_audio`.
    pub has_audio: bool,
}

impl MediaPlayerInfo {
    /// `MediaPlayerInfo(bool, bool)`.
    pub fn new(has_video: bool, has_audio: bool) -> Self {
        Self {
            has_video,
            has_audio,
        }
    }
}

/// `WebContentsObserver::MediaStoppedReason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaStoppedReason {
    /// `kUnspecified`.
    #[default]
    Unspecified,
    /// `kReachedEndOfStream`.
    ReachedEndOfStream,
}

/// `WebContentsObserver::AudioContextId`, `std::pair<RenderFrameHost*, int>`.
pub struct AudioContextId<'a, R: ?Sized> {
    /// `first`: the frame of the audio context.
    pub render_frame_host: &'a R,
    /// `second`: the ID of the audio context in that frame.
    pub id: i32,
}

/// `content::WebContentsObserver` for the contents type `W`.
///
/// The C++ class derives from `base::CheckedObserver`, which checks that the
/// observer is not used after it is destroyed. Rust's ownership does that.
pub trait WebContentsObserver<W: WebContents + ObservableWebContents + ?Sized> {
    /// `content::RenderProcessHost`.
    type RenderProcessHost: ?Sized;
    /// `content::MediaSession`.
    type MediaSession: ?Sized;
    /// `content::MediaPlayerId`.
    type MediaPlayerId;
    /// `RenderFrameHost::LifecycleState`.
    type LifecycleState: Copy;
    /// `network::mojom::RequestDestination`.
    type RequestDestination: Copy;
    /// `network::mojom::CookieAccessDetails`, `content::CookieAccessDetails`.
    type CookieAccessDetails;
    /// `content::TrustTokenAccessDetails`.
    type TrustTokenAccessDetails;
    /// `network::mojom::SharedDictionaryAccessDetails`.
    type SharedDictionaryAccessDetails;
    /// `net::device_bound_sessions::SessionAccess`.
    type DeviceBoundSessionAccess;
    /// `blink::mojom::StorageTypeAccessed`.
    type StorageTypeAccessed;
    /// `content::LoadCommittedDetails`.
    type LoadCommittedDetails;
    /// `content::PrunedDetails`.
    type PrunedDetails;
    /// `content::EntryChangedDetails`.
    type EntryChangedDetails;
    /// `content::FocusedNodeDetails`.
    type FocusedNodeDetails;
    /// `blink::mojom::ResourceLoadInfo`.
    type ResourceLoadInfo;
    /// `blink::mojom::ViewportFit`.
    type ViewportFit: Copy;
    /// `ui::mojom::VirtualKeyboardMode`.
    type VirtualKeyboardMode: Copy;
    /// `ui::AXUpdatesAndEvents`.
    type AxUpdatesAndEvents;
    /// `ui::AXLocationAndScrollUpdates`.
    type AxLocationAndScrollUpdates;
    /// `blink::mojom::PreferredColorScheme`, when it is optional.
    type PreferredColorScheme: Copy;

    /// The base that holds the contents.
    fn base(&self) -> &WebContentsObserverBase<W>;

    /// `RenderFrameCreated(RenderFrameHost*)`.
    fn render_frame_created(&self, _render_frame_host: &W::RenderFrameHost) {}

    /// `RenderFrameDeleted(RenderFrameHost*)`.
    fn render_frame_deleted(&self, _render_frame_host: &W::RenderFrameHost) {}

    /// `RenderFrameHostChanged(RenderFrameHost*, RenderFrameHost*)`.
    fn render_frame_host_changed(
        &self,
        _old_host: Option<&W::RenderFrameHost>,
        _new_host: Option<&W::RenderFrameHost>,
    ) {
    }

    /// `PrimaryPageChanged(Page&)`.
    fn primary_page_changed(&self, _page: &W::Page) {}

    /// `PrimaryPageWillBeDeactivated(Page&)`.
    fn primary_page_will_be_deactivated(&self, _page: &W::Page) {}

    /// `FrameDeleted(FrameTreeNodeId)`.
    fn frame_deleted(&self, _frame_tree_node_id: FrameTreeNodeId) {}

    /// `RenderFrameHostStateChanged(RenderFrameHost*, LifecycleState, LifecycleState)`.
    fn render_frame_host_state_changed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _old_state: Self::LifecycleState,
        _new_state: Self::LifecycleState,
    ) {
    }

    /// `CaptureTargetChanged()`.
    fn capture_target_changed(&self) {}

    /// `OnCaptureHandleConfigUpdate(const blink::mojom::CaptureHandleConfig&)`.
    fn on_capture_handle_config_update(&self, _config: &W::CaptureHandleConfig) {}

    /// `OnCapturedSurfaceControl()`.
    fn on_captured_surface_control(&self) {}

    /// `RenderViewReady()`.
    fn render_view_ready(&self) {}

    /// `RenderViewDeleted(RenderViewHost*)`.
    fn render_view_deleted(&self, _render_view_host: &W::RenderViewHost) {}

    /// `PrimaryMainFrameRenderProcessGone(base::TerminationStatus)`.
    fn primary_main_frame_render_process_gone(&self, _status: W::TerminationStatus) {}

    /// `RenderViewHostChanged(RenderViewHost*, RenderViewHost*)`.
    fn render_view_host_changed(
        &self,
        _old_host: Option<&W::RenderViewHost>,
        _new_host: Option<&W::RenderViewHost>,
    ) {
    }

    /// `OnRendererUnresponsive(RenderProcessHost*)`.
    fn on_renderer_unresponsive(&self, _render_process_host: &Self::RenderProcessHost) {}

    /// `OnRendererResponsive(RenderProcessHost*)`.
    fn on_renderer_responsive(&self, _render_process_host: &Self::RenderProcessHost) {}

    /// `DidStartNavigation(NavigationHandle*)`.
    fn did_start_navigation(&self, _navigation_handle: &mut dyn NavigationHandle) {}

    /// `DidRedirectNavigation(NavigationHandle*)`.
    fn did_redirect_navigation(&self, _navigation_handle: &mut dyn NavigationHandle) {}

    /// `ReadyToCommitNavigation(NavigationHandle*)`.
    fn ready_to_commit_navigation(&self, _navigation_handle: &mut dyn NavigationHandle) {}

    /// `DidFinishNavigation(NavigationHandle*)`.
    fn did_finish_navigation(&self, _navigation_handle: &mut dyn NavigationHandle) {}

    /// `DidUpdateNavigationHandleTiming(NavigationHandle*)`.
    fn did_update_navigation_handle_timing(&self, _navigation_handle: &mut dyn NavigationHandle) {}

    /// `DidActivatePreviewedPage(base::TimeTicks)`.
    fn did_activate_previewed_page(&self, _activation_time: TimeTicks) {}

    /// `DidStartLoading()`.
    fn did_start_loading(&self) {}

    /// `DidStopLoading()`.
    fn did_stop_loading(&self) {}

    /// `LoadProgressChanged(double)`.
    fn load_progress_changed(&self, _progress: f64) {}

    /// `DidReceiveFindReply(int, int, const gfx::Rect&, int, bool)`.
    fn did_receive_find_reply(
        &self,
        _request_id: i32,
        _number_of_matches: i32,
        _selection_rect: &Rect,
        _active_match_ordinal: i32,
        _final_update: bool,
    ) {
    }

    /// `PrimaryMainDocumentElementAvailable()`.
    fn primary_main_document_element_available(&self) {}

    /// `DocumentOnLoadCompletedInPrimaryMainFrame()`.
    fn document_on_load_completed_in_primary_main_frame(&self) {}

    /// `DomOperationResponse(RenderFrameHost*, const std::string&)`.
    fn dom_operation_response(&self, _render_frame_host: &W::RenderFrameHost, _json_string: &str) {}

    /// `DOMContentLoaded(RenderFrameHost*)`.
    fn dom_content_loaded(&self, _render_frame_host: &W::RenderFrameHost) {}

    /// `ScriptToolsReadyStateChanged(RenderFrameHost*)`.
    fn script_tools_ready_state_changed(&self, _render_frame_host: &W::RenderFrameHost) {}

    /// `OnDocumentUsedWebOtp(RenderFrameHost*)`.
    fn on_document_used_web_otp(&self, _render_frame_host: &W::RenderFrameHost) {}

    /// `DidFinishLoad(RenderFrameHost*, const GURL&)`.
    fn did_finish_load(&self, _render_frame_host: &W::RenderFrameHost, _validated_url: &GURL) {}

    /// `DidFailLoad(RenderFrameHost*, const GURL&, int)`.
    fn did_fail_load(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _validated_url: &GURL,
        _error_code: i32,
    ) {
    }

    /// `DidChangeVisibleSecurityState()`.
    fn did_change_visible_security_state(&self) {}

    /// `DidLoadResourceFromMemoryCache(RenderFrameHost*, const GURL&,
    /// const std::string&, network::mojom::RequestDestination)`.
    fn did_load_resource_from_memory_cache(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _url: &GURL,
        _mime_type: &str,
        _request_destination: Self::RequestDestination,
    ) {
    }

    /// `ResourceLoadComplete(RenderFrameHost*, const GlobalRequestID&, const
    /// GURL&, const blink::mojom::ResourceLoadInfo&)`.
    fn resource_load_complete(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _request_id: &GlobalRequestID,
        _original_url: &GURL,
        _resource_load_info: &Self::ResourceLoadInfo,
    ) {
    }

    /// `OnCookiesAccessed(RenderFrameHost*, const CookieAccessDetails&)`.
    fn on_cookies_accessed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _details: &Self::CookieAccessDetails,
    ) {
    }

    /// `OnCookiesAccessed(NavigationHandle*, const CookieAccessDetails&)`.
    fn on_cookies_accessed_for_navigation(
        &self,
        _navigation_handle: &mut dyn NavigationHandle,
        _details: &Self::CookieAccessDetails,
    ) {
    }

    /// `OnTrustTokensAccessed(RenderFrameHost*, const TrustTokenAccessDetails&)`.
    fn on_trust_tokens_accessed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _details: &Self::TrustTokenAccessDetails,
    ) {
    }

    /// `OnTrustTokensAccessed(NavigationHandle*, const TrustTokenAccessDetails&)`.
    fn on_trust_tokens_accessed_for_navigation(
        &self,
        _navigation_handle: &mut dyn NavigationHandle,
        _details: &Self::TrustTokenAccessDetails,
    ) {
    }

    /// `OnSharedDictionaryAccessed(RenderFrameHost*, const SharedDictionaryAccessDetails&)`.
    fn on_shared_dictionary_accessed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _details: &Self::SharedDictionaryAccessDetails,
    ) {
    }

    /// `OnSharedDictionaryAccessed(NavigationHandle*, const SharedDictionaryAccessDetails&)`.
    fn on_shared_dictionary_accessed_for_navigation(
        &self,
        _navigation_handle: &mut dyn NavigationHandle,
        _details: &Self::SharedDictionaryAccessDetails,
    ) {
    }

    /// `OnDeviceBoundSessionAccessed(RenderFrameHost*, const SessionAccess&)`.
    fn on_device_bound_session_accessed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _access: &Self::DeviceBoundSessionAccess,
    ) {
    }

    /// `OnDeviceBoundSessionAccessed(NavigationHandle*, const SessionAccess&)`.
    fn on_device_bound_session_accessed_for_navigation(
        &self,
        _navigation_handle: &mut dyn NavigationHandle,
        _access: &Self::DeviceBoundSessionAccess,
    ) {
    }

    /// `NotifyStorageAccessed(RenderFrameHost*, blink::mojom::StorageTypeAccessed, bool)`.
    fn notify_storage_accessed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _storage_type: Self::StorageTypeAccessed,
        _blocked: bool,
    ) {
    }

    /// `NavigationEntryCommitted(const LoadCommittedDetails&)`.
    fn navigation_entry_committed(&self, _load_details: &Self::LoadCommittedDetails) {}

    /// `NavigationListPruned(const PrunedDetails&)`.
    fn navigation_list_pruned(&self, _pruned_details: &Self::PrunedDetails) {}

    /// `NavigationEntriesDeleted()`.
    fn navigation_entries_deleted(&self) {}

    /// `NavigationEntryChanged(const EntryChangedDetails&)`.
    fn navigation_entry_changed(&self, _change_details: &Self::EntryChangedDetails) {}

    /// `DidOpenRequestedURL(WebContents*, RenderFrameHost*, const GURL&, const
    /// Referrer&, WindowOpenDisposition, PageTransition, bool, bool)`.
    #[allow(clippy::too_many_arguments)]
    fn did_open_requested_url(
        &self,
        _new_contents: &W,
        _source_render_frame_host: &W::RenderFrameHost,
        _url: &GURL,
        _referrer: &Referrer,
        _disposition: WindowOpenDisposition,
        _transition: PageTransition,
        _started_from_context_menu: bool,
        _renderer_initiated: bool,
    ) {
    }

    /// `DidFirstVisuallyNonEmptyPaint()`.
    fn did_first_visually_non_empty_paint(&self) {}

    /// `NavigationStopped()`.
    fn navigation_stopped(&self) {}

    /// `DidGetUserInteraction(const blink::WebInputEvent&)`.
    fn did_get_user_interaction(&self, _event: &W::WebInputEvent) {}

    /// `DidGetIgnoredUIEvent()`.
    fn did_get_ignored_ui_event(&self) {}

    /// `OnVisibilityWillChange(Visibility)`.
    fn on_visibility_will_change(&self, _visibility: Visibility) {}

    /// `OnVisibilityChanged(Visibility)`.
    fn on_visibility_changed(&self, _visibility: Visibility) {}

    /// `PrimaryMainFrameWasResized(bool)`.
    fn primary_main_frame_was_resized(&self, _width_changed: bool) {}

    /// `FrameNameChanged(RenderFrameHost*, const std::string&)`.
    fn frame_name_changed(&self, _render_frame_host: &W::RenderFrameHost, _name: &str) {}

    /// `InferredColorSchemeUpdated(std::optional<PreferredColorScheme>)`.
    fn inferred_color_scheme_updated(&self, _color_scheme: Option<Self::PreferredColorScheme>) {}

    /// `FrameReceivedUserActivation(RenderFrameHost*)`.
    fn frame_received_user_activation(&self, _render_frame_host: &W::RenderFrameHost) {}

    /// `WebAuthnAssertionRequestSucceeded(RenderFrameHost*)`.
    fn web_authn_assertion_request_succeeded(&self, _render_frame_host: &W::RenderFrameHost) {}

    /// `OnFedCmFederatedLogin(bool)`.
    fn on_fed_cm_federated_login(&self, _success: bool) {}

    /// `FrameDisplayStateChanged(RenderFrameHost*, bool)`.
    fn frame_display_state_changed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _is_display_none: bool,
    ) {
    }

    /// `FrameSizeChanged(RenderFrameHost*, const gfx::Size&)`.
    fn frame_size_changed(&self, _render_frame_host: &W::RenderFrameHost, _frame_size: &Size) {}

    /// `TitleWasSet(NavigationEntry*)`.
    fn title_was_set(&self, _entry: &dyn NavigationEntry) {}

    /// `TitleWasSetForMainFrame(RenderFrameHost*)`.
    fn title_was_set_for_main_frame(&self, _render_frame_host: &W::RenderFrameHost) {}

    /// `ViewportFitChanged(blink::mojom::ViewportFit)`.
    fn viewport_fit_changed(&self, _value: Self::ViewportFit) {}

    /// `SafeAreaConstraintChanged(bool)`.
    fn safe_area_constraint_changed(&self, _has_constraint: bool) {}

    /// `VirtualKeyboardModeChanged(ui::mojom::VirtualKeyboardMode)`.
    fn virtual_keyboard_mode_changed(&self, _mode: Self::VirtualKeyboardMode) {}

    /// `InnerWebContentsCreated(WebContents*)`.
    fn inner_web_contents_created(&self, _inner_web_contents: &W) {}

    /// `InnerWebContentsAttached(WebContents*, RenderFrameHost*)`.
    fn inner_web_contents_attached(
        &self,
        _inner_web_contents: &W,
        _render_frame_host: &W::RenderFrameHost,
    ) {
    }

    /// `SurfaceEmbedChildWebContentsAttached(WebContents*, RenderFrameHost*)`.
    fn surface_embed_child_web_contents_attached(
        &self,
        _inner_web_contents: &W,
        _embedder_render_frame_host: &W::RenderFrameHost,
    ) {
    }

    /// `SurfaceEmbedChildWebContentsDetached(WebContents*)`.
    fn surface_embed_child_web_contents_detached(&self, _inner_web_contents: &W) {}

    /// `DidCloneToNewWebContents(WebContents*, WebContents*)`.
    fn did_clone_to_new_web_contents(&self, _old_web_contents: &W, _new_web_contents: &W) {}

    /// `WebContentsDestroyed()`.
    fn web_contents_destroyed(&self) {}

    /// `UserAgentOverrideSet(const blink::UserAgentOverride&)`.
    fn user_agent_override_set(&self, _ua_override: &W::UserAgentOverride) {}

    /// `DidUpdateFaviconURL(RenderFrameHost*, const std::vector<FaviconURLPtr>&,
    /// FaviconUpdateReason)`.
    fn did_update_favicon_url(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _candidates: &[W::FaviconUrl],
        _reason: W::FaviconUpdateReason,
    ) {
    }

    /// `OnAudioStateChanged(bool)`.
    fn on_audio_state_changed(&self, _audible: bool) {}

    /// `OnFrameAudioStateChanged(RenderFrameHost*, bool)`.
    fn on_frame_audio_state_changed(&self, _rfh: &W::RenderFrameHost, _audible: bool) {}

    /// `OnRemoteSubframeViewportIntersectionStateChanged(RenderFrameHost*,
    /// const blink::mojom::ViewportIntersectionState&)`.
    fn on_remote_subframe_viewport_intersection_state_changed(
        &self,
        _rfh: &W::RenderFrameHost,
        _viewport_intersection_state: &W::ViewportIntersectionState,
    ) {
    }

    /// `OnFrameVisibilityChanged(RenderFrameHost*, blink::mojom::FrameVisibility)`.
    fn on_frame_visibility_changed(
        &self,
        _rfh: &W::RenderFrameHost,
        _visibility: W::FrameVisibility,
    ) {
    }

    /// `OnFrameIsCapturingMediaStreamChanged(RenderFrameHost*, bool)`.
    fn on_frame_is_capturing_media_stream_changed(
        &self,
        _rfh: &W::RenderFrameHost,
        _is_capturing_media_stream: bool,
    ) {
    }

    /// `OnCapabilityTypesChanged(WebContentsCapabilityType, bool)`.
    fn on_capability_types_changed(
        &self,
        _capability_type: WebContentsCapabilityType,
        _used: bool,
    ) {
    }

    /// `DidUpdateAudioMutingState(bool)`.
    fn did_update_audio_muting_state(&self, _muted: bool) {}

    /// `DidToggleFullscreenModeForTab(bool, bool)`.
    fn did_toggle_fullscreen_mode_for_tab(
        &self,
        _entered_fullscreen: bool,
        _will_cause_resize: bool,
    ) {
    }

    /// `DidAcquireFullscreen(RenderFrameHost*)`.
    fn did_acquire_fullscreen(&self, _rfh: &W::RenderFrameHost) {}

    /// `DidChangeVerticalScrollDirection(viz::VerticalScrollDirection)`.
    fn did_change_vertical_scroll_direction(&self, _scroll_direction: VerticalScrollDirection) {}

    /// `BeforeFormRepostWarningShow()`.
    fn before_form_repost_warning_show(&self) {}

    /// `BeforeUnloadFired(bool)`.
    fn before_unload_fired(&self, _proceed: bool) {}

    /// `BeforeUnloadDialogCancelled()`.
    fn before_unload_dialog_cancelled(&self) {}

    /// `AXTreeIDForMainFrameHasChanged()`.
    fn ax_tree_id_for_main_frame_has_changed(&self) {}

    /// `AccessibilityEventReceived(const ui::AXUpdatesAndEvents&)`.
    fn accessibility_event_received(&self, _details: &Self::AxUpdatesAndEvents) {}

    /// `AccessibilityLocationChangesReceived(const ui::AXTreeID&,
    /// ui::AXLocationAndScrollUpdates&)`.
    fn accessibility_location_changes_received(
        &self,
        _tree_id: W::AxTreeId,
        _details: &mut Self::AxLocationAndScrollUpdates,
    ) {
    }

    /// `DidChangeThemeColor()`.
    fn did_change_theme_color(&self) {}

    /// `OnBackgroundColorChanged()`.
    fn on_background_color_changed(&self) {}

    /// `OnColorProviderChanged()`.
    fn on_color_provider_changed(&self) {}

    /// `OnDidAddMessageToConsole(RenderFrameHost*, blink::mojom::ConsoleMessageLevel,
    /// const std::u16string&, int32_t, const std::u16string&, const
    /// std::optional<std::u16string>&)`.
    #[allow(clippy::too_many_arguments)]
    fn on_did_add_message_to_console(
        &self,
        _source_frame: &W::RenderFrameHost,
        _log_level: W::ConsoleMessageLevel,
        _message: &[u16],
        _line_no: i32,
        _source_id: &[u16],
        _untrusted_stack_trace: Option<&[u16]>,
    ) {
    }

    /// `MediaStartedPlaying(const MediaPlayerInfo&, const MediaPlayerId&)`.
    fn media_started_playing(&self, _video_type: &MediaPlayerInfo, _id: &Self::MediaPlayerId) {}

    /// `MediaStoppedPlaying(const MediaPlayerInfo&, const MediaPlayerId&,
    /// MediaStoppedReason)`.
    fn media_stopped_playing(
        &self,
        _video_type: &MediaPlayerInfo,
        _id: &Self::MediaPlayerId,
        _reason: MediaStoppedReason,
    ) {
    }

    /// `MediaMetadataChanged(const MediaPlayerInfo&, const MediaPlayerId&)`.
    fn media_metadata_changed(&self, _video_type: &MediaPlayerInfo, _id: &Self::MediaPlayerId) {}

    /// `MediaResized(const gfx::Size&, const MediaPlayerId&)`.
    fn media_resized(&self, _size: &Size, _id: &Self::MediaPlayerId) {}

    /// `MediaEffectivelyFullscreenChanged(bool)`.
    fn media_effectively_fullscreen_changed(&self, _is_fullscreen: bool) {}

    /// `MediaPictureInPictureChanged(bool)`.
    fn media_picture_in_picture_changed(&self, _is_picture_in_picture: bool) {}

    /// `MediaMutedStatusChanged(const MediaPlayerId&, bool)`.
    fn media_muted_status_changed(&self, _id: &Self::MediaPlayerId, _muted: bool) {}

    /// `MediaDestroyed(const MediaPlayerId&)`.
    fn media_destroyed(&self, _id: &Self::MediaPlayerId) {}

    /// `MediaSessionCreated(MediaSession*)`.
    fn media_session_created(&self, _media_session: &Self::MediaSession) {}

    /// `OnPageScaleFactorChanged(float)`.
    fn on_page_scale_factor_changed(&self, _page_scale_factor: f32) {}

    /// `OnPaste()`.
    fn on_paste(&self) {}

    /// `OnTextCopiedToClipboard(RenderFrameHost*, const std::u16string&)`.
    fn on_text_copied_to_clipboard(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _copied_text: &[u16],
    ) {
    }

    /// `OnTextSelectionChanged(RenderFrameHost*, std::u16string_view)`.
    fn on_text_selection_changed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _selected_text: &[u16],
    ) {
    }

    /// `DidStartDrag(RenderFrameHost*, const DropData&)`.
    fn did_start_drag(&self, _source_rfh: &W::RenderFrameHost, _drop_data: &W::DropData) {}

    /// `OnWebContentsFocused(RenderWidgetHost*)`.
    fn on_web_contents_focused(&self, _render_widget_host: &W::RenderWidgetHost) {}

    /// `OnWebContentsLostFocus(RenderWidgetHost*)`.
    fn on_web_contents_lost_focus(&self, _render_widget_host: &W::RenderWidgetHost) {}

    /// `OnFocusChangedInPage(const FocusedNodeDetails&)`.
    fn on_focus_changed_in_page(&self, _details: &Self::FocusedNodeDetails) {}

    /// `DidUpdateWebManifestURL(RenderFrameHost*, const GURL&)`.
    fn did_update_web_manifest_url(
        &self,
        _target_frame: &W::RenderFrameHost,
        _manifest_url: &GURL,
    ) {
    }

    /// `AudioContextPlaybackStarted(const AudioContextId&)`.
    fn audio_context_playback_started(
        &self,
        _audio_context_id: &AudioContextId<'_, W::RenderFrameHost>,
    ) {
    }

    /// `AudioContextPlaybackStopped(const AudioContextId&)`.
    fn audio_context_playback_stopped(
        &self,
        _audio_context_id: &AudioContextId<'_, W::RenderFrameHost>,
    ) {
    }

    /// `OnServiceWorkerAccessed(RenderFrameHost*, const GURL&, AllowServiceWorkerResult)`.
    fn on_service_worker_accessed(
        &self,
        _render_frame_host: &W::RenderFrameHost,
        _scope: &GURL,
        _allowed: AllowServiceWorkerResult,
    ) {
    }

    /// `OnServiceWorkerAccessed(NavigationHandle*, const GURL&, AllowServiceWorkerResult)`.
    fn on_service_worker_accessed_for_navigation(
        &self,
        _navigation_handle: &mut dyn NavigationHandle,
        _scope: &GURL,
        _allowed: AllowServiceWorkerResult,
    ) {
    }

    /// `AboutToBeDiscarded(WebContents*)`.
    fn about_to_be_discarded(&self, _new_contents: &W) {}

    /// `WasDiscarded()`.
    fn was_discarded(&self) {}

    /// `KeyboardLockRequested()`.
    fn keyboard_lock_requested(&self) {}

    /// `PointerLockRequested()`.
    fn pointer_lock_requested(&self) {}

    /// `VibrationRequested()`.
    fn vibration_requested(&self) {}

    /// `OnFirstContentfulPaintInPrimaryMainFrame(base::TimeTicks)`.
    fn on_first_contentful_paint_in_primary_main_frame(&self, _presentation_time: TimeTicks) {}

    /// `OnLargestContentfulPaintInPrimaryMainFrame(base::TimeTicks)`.
    fn on_largest_contentful_paint_in_primary_main_frame(&self, _presentation_time: TimeTicks) {}

    /// `OnKeepAliveRequestCreated(const network::ResourceRequest&, RenderFrameHost*)`.
    fn on_keep_alive_request_created(
        &self,
        _resource_request: &Self::ResourceRequest,
        _initiator_rfh: &W::RenderFrameHost,
    ) {
    }

    /// `network::ResourceRequest`.
    type ResourceRequest;
}
