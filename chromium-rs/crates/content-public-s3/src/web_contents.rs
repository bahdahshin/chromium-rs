// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/web_contents.{h,cc}`: a tab, or any other page,
//! with its frames, navigation, focus, audio and the rest of its state.
//!
//! The class is an interface. Its implementation, `WebContentsImpl`, is in
//! another slice, so [`WebContents`] is a trait. Its methods take `&self`, and
//! the implementation uses cells where it must change state.
//!
//! The C++ nested types `CreateParams` and `ScopedIgnoreInputEvents` are here as
//! structs of this module, with the constructors of `web_contents.cc`.
//!
//! The types that other slices define are associated types of the trait, named
//! after the C++ type. Pointers that can be null are `Option`s, and the
//! callbacks of `base` are `Box<dyn FnOnce>` (`OnceCallback`) or `Rc<dyn Fn>`
//! (`RepeatingCallback`).

use crate::base_stand_ins::{CallbackListSubscription, ScopedClosureRunner};
use crate::web_contents_user_data::WebContentsUserDataHost;
use chromium_base::time::{Time, TimeDelta, TimeTicks};
use chromium_base::token::{Token, UnguessableToken};
use chromium_mojom::services::network::public::mojom::web_sandbox_flags::WebSandboxFlags;
use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
use content_public_s1::frame_tree_node_id::FrameTreeNodeId;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use content_public_s1::prefetch_handle::PrefetchHandle;
use content_public_s1::prefetch_priority::PrefetchPriority;
use content_public_s1::preload_pipeline_info::PreloadPipelineInfo;
use content_public_s1::preloading::{PreloadingHoldbackStatus, PreloadingPredictor, UrlMatchType};
use content_public_s2::browser_context::BrowserContext;
use content_public_s2::invalidate_type::InvalidateTypes;
use content_public_s2::navigation_entry::NavigationEntry;
use content_public_s2::navigation_handle::NavigationHandle;
use content_public_s2::navigation_ui_data::NavigationUIData;
use content_public_s2::preloading_trigger_type::PreloadingTriggerType;
use content_public_s2::referrer::Referrer;
use content_public_s2::save_page_type::SavePageType;
use content_public_s2::visibility::Visibility;
use content_public_s2::web_contents_capability_type::WebContentsCapabilityType;
use net_base_s3::load_states::LoadStateWithParam;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use std::panic::Location;
use std::rc::{Rc, Weak};
use ui_base_s1::page_transition_types::PageTransition;
use ui_color_s1::ax_mode::AXMode;
use ui_gfx_s1::geometry::{PointF, Size};
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `WebContents::UniqueToken`: `base::TokenType<WebContentsTokenTag>`.
pub type UniqueToken = Token;

/// `WebContents::PrivilegedParams`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrivilegedParams {
    /// `feature_id`.
    pub feature_id: i32,
    /// `disallow_service_worker_control`.
    pub disallow_service_worker_control: bool,
    /// `disallow_shared_workers`.
    pub disallow_shared_workers: bool,
}

/// `WebContents::CreateParams::RendererInitializationState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RendererInitializationState {
    /// `kNoRendererProcess`.
    NoRendererProcess,
    /// `kOkayToHaveRendererProcess`, the default.
    OkayToHaveRendererProcess,
    /// `kInitializeAndWarmupRendererProcess`.
    InitializeAndWarmupRendererProcess,
}

/// `WebContents::AXTreeSnapshotPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxTreeSnapshotPolicy {
    /// `kAll`.
    All,
    /// `kSameOriginDirectDescendants`.
    SameOriginDirectDescendants,
}

/// `WebContents::CreateParams`: what a new `WebContents` is made with.
///
/// The fields are the members of the C++ struct, with its defaults in
/// [`CreateParams::new`]. The C++ `base::Location` is a `std::panic::Location`.
/// A null `gfx::NativeView` is `None`. The `opener_id` is the default
/// `GlobalRenderFrameHostId`, which is invalid.
pub struct CreateParams<'a, W: WebContents + ?Sized> {
    /// `browser_context`.
    pub browser_context: &'a W::BrowserContext,
    /// `site_instance`.
    pub site_instance: Option<Rc<W::SiteInstance>>,
    /// `opener_id`.
    pub opener_id: GlobalRenderFrameHostId,
    /// `opener_suppressed`.
    pub opener_suppressed: bool,
    /// `opened_by_another_window`.
    pub opened_by_another_window: bool,
    /// `main_frame_name`.
    pub main_frame_name: String,
    /// `initial_popup_url`.
    pub initial_popup_url: GURL,
    /// `initially_hidden`.
    pub initially_hidden: bool,
    /// `initially_hidden_but_painting`.
    pub initially_hidden_but_painting: bool,
    /// `is_never_composited`.
    pub is_never_composited: bool,
    /// `initially_use_platform_autofill`.
    pub initially_use_platform_autofill: bool,
    /// `guest_delegate`, a `raw_ptr` that is not owned.
    pub guest_delegate: Option<&'a W::BrowserPluginGuestDelegate>,
    /// `context`, the native view that the contents are made in.
    pub context: Option<W::NativeView>,
    /// `renderer_initiated_creation`.
    pub renderer_initiated_creation: bool,
    /// `desired_renderer_state`.
    pub desired_renderer_state: RendererInitializationState,
    /// `starting_sandbox_flags`.
    pub starting_sandbox_flags: WebSandboxFlags,
    /// `last_active_time_ticks`.
    pub last_active_time_ticks: TimeTicks,
    /// `last_active_time`.
    pub last_active_time: Time,
    /// `creator_location`.
    pub creator_location: &'static Location<'static>,
    /// `enable_wake_locks`.
    pub enable_wake_locks: bool,
    /// `picture_in_picture_options`.
    pub picture_in_picture_options: Option<W::PictureInPictureWindowOptions>,
    /// `preview_mode`.
    pub preview_mode: bool,
    /// `target_network`.
    pub target_network: NetworkHandle,
    /// `privileged_params`.
    pub privileged_params: Option<PrivilegedParams>,
    /// `disallow_service_worker_control`.
    pub disallow_service_worker_control: bool,
    /// `disallow_shared_workers`.
    pub disallow_shared_workers: bool,
    /// `is_for_initial_webui`.
    pub is_for_initial_webui: bool,
}

impl<'a, W: WebContents + ?Sized> CreateParams<'a, W> {
    /// `CreateParams(BrowserContext*, base::Location)`: no site instance.
    pub fn new(
        context: &'a W::BrowserContext,
        creator_location: &'static Location<'static>,
    ) -> Self {
        Self::with_site(context, None, creator_location)
    }

    /// `CreateParams(BrowserContext*, scoped_refptr<SiteInstance>,
    /// base::Location)`.
    pub fn with_site(
        context: &'a W::BrowserContext,
        site: Option<Rc<W::SiteInstance>>,
        creator_location: &'static Location<'static>,
    ) -> Self {
        Self {
            browser_context: context,
            site_instance: site,
            opener_id: GlobalRenderFrameHostId::default(),
            opener_suppressed: false,
            opened_by_another_window: false,
            main_frame_name: String::new(),
            initial_popup_url: GURL::default(),
            initially_hidden: false,
            initially_hidden_but_painting: false,
            is_never_composited: false,
            initially_use_platform_autofill: false,
            guest_delegate: None,
            context: None,
            renderer_initiated_creation: false,
            desired_renderer_state: RendererInitializationState::OkayToHaveRendererProcess,
            starting_sandbox_flags: WebSandboxFlags::kNone,
            last_active_time_ticks: TimeTicks::default(),
            last_active_time: Time::default(),
            creator_location,
            enable_wake_locks: true,
            picture_in_picture_options: None,
            preview_mode: false,
            target_network: INVALID_NETWORK_HANDLE,
            privileged_params: None,
            disallow_service_worker_control: false,
            disallow_shared_workers: false,
            is_for_initial_webui: false,
        }
    }
}

/// `WebContents::CreateParams`, the copy constructor. The C++ `= default`, and
/// the destructor, are the derived `Clone` and `Drop`.
impl<'a, W: WebContents + ?Sized> Clone for CreateParams<'a, W> {
    fn clone(&self) -> Self {
        Self {
            browser_context: self.browser_context,
            site_instance: self.site_instance.clone(),
            opener_id: self.opener_id,
            opener_suppressed: self.opener_suppressed,
            opened_by_another_window: self.opened_by_another_window,
            main_frame_name: self.main_frame_name.clone(),
            initial_popup_url: self.initial_popup_url.clone(),
            initially_hidden: self.initially_hidden,
            initially_hidden_but_painting: self.initially_hidden_but_painting,
            is_never_composited: self.is_never_composited,
            initially_use_platform_autofill: self.initially_use_platform_autofill,
            guest_delegate: self.guest_delegate,
            context: self.context.clone(),
            renderer_initiated_creation: self.renderer_initiated_creation,
            desired_renderer_state: self.desired_renderer_state,
            starting_sandbox_flags: self.starting_sandbox_flags,
            last_active_time_ticks: self.last_active_time_ticks,
            last_active_time: self.last_active_time,
            creator_location: self.creator_location,
            enable_wake_locks: self.enable_wake_locks,
            picture_in_picture_options: self.picture_in_picture_options.clone(),
            preview_mode: self.preview_mode,
            target_network: self.target_network,
            privileged_params: self.privileged_params,
            disallow_service_worker_control: self.disallow_service_worker_control,
            disallow_shared_workers: self.disallow_shared_workers,
            is_for_initial_webui: self.is_for_initial_webui,
        }
    }
}

/// `WebContents::ScopedIgnoreInputEvents`: while it lives, the contents ignore
/// input events. Dropping it runs the callback, which ends the ignoring. The
/// move operations of C++ are the moves of Rust.
pub struct ScopedIgnoreInputEvents {
    /// Runs the callback when dropped. Its `Drop` does the work.
    on_destruction_cb: ScopedClosureRunner,
}

impl ScopedIgnoreInputEvents {
    /// `ScopedIgnoreInputEvents(base::OnceClosure)`. It is private in C++,
    /// where only `WebContentsImpl` makes one.
    pub fn new(on_destruction_cb: Box<dyn FnOnce()>) -> Self {
        Self {
            on_destruction_cb: ScopedClosureRunner::new(on_destruction_cb),
        }
    }

    /// Whether the callback will still run when this is dropped. Stands in for
    /// reading the `ScopedClosureRunner` in C++.
    pub fn is_active(&self) -> bool {
        self.on_destruction_cb.is_set()
    }
}

/// `WebContents::ScopedIgnoreInputEvents::operator=(ScopedIgnoreInputEvents&&)`
/// is the move assignment, which Rust has. The C++ destructor is `Drop`, on
/// the `ScopedClosureRunner` field.
impl std::fmt::Debug for ScopedIgnoreInputEvents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScopedIgnoreInputEvents")
            .finish_non_exhaustive()
    }
}

/// `WebContents::AXTreeSnapshotCallback`: a `OnceCallback` that gets the tree.
pub type AxTreeSnapshotCallback<U> = Box<dyn FnOnce(&mut U)>;

/// `WebContents::AccessibilityEventCallback`: a `RepeatingCallback` that gets
/// each event as a string.
pub type AccessibilityEventCallback = Rc<dyn Fn(&str)>;

/// `WebContents::ImageDownloadCallback`: gets the ID, the HTTP status code, the
/// image URL, the bitmaps and their sizes.
pub type ImageDownloadCallback<B> = Box<dyn FnOnce(i32, i32, &GURL, &[B], &[Size])>;

/// `WebContents::WebInputEventAuditCallback`: a `RepeatingCallback` that says
/// whether an input event is allowed.
pub type WebInputEventAuditCallback<E> = Rc<dyn Fn(&E) -> bool>;

/// The `url_match_predicate` of `StartPrerendering`.
pub type UrlMatchPredicate = Rc<dyn Fn(&GURL, Option<&UrlMatchType>) -> bool>;

/// The `prerender_navigation_handle_callback` of `StartPrerendering`.
pub type PrerenderNavigationHandleCallback = Rc<dyn Fn(&mut dyn NavigationHandle)>;

/// `WebContents::FocusSelectionBoundsChangedCallback`: a `RepeatingCallback`
/// that gets the widget view.
pub type FocusSelectionBoundsChangedCallback<V> = Rc<dyn Fn(&V)>;

/// `content::WebContents`.
///
/// The methods are the pure virtual methods of the C++ class. Its static
/// functions are associated functions with `where Self: Sized`. The C++
/// overloads that differ only in `const` are one method.
///
/// Callbacks: `base::OnceCallback<R(A)>` is `Box<dyn FnOnce(A) -> R>`, and
/// `base::RepeatingCallback` is `Rc<dyn Fn>`. `base::FunctionRef` is
/// `&mut dyn FnMut`.
///
/// `WebContents` is a `WebContentsUserDataHost`, because the C++ class is a
/// `SupportsUserData`.
pub trait WebContents: WebContentsUserDataHost {
    /// `content::BrowserContext`.
    type BrowserContext: BrowserContext + ?Sized;
    /// `content::SiteInstance`.
    type SiteInstance: content_public_s4::site_instance::SiteInstance + ?Sized;
    /// `content::BrowserPluginGuestDelegate`.
    type BrowserPluginGuestDelegate: ?Sized;
    /// `gfx::NativeView`.
    type NativeView: Clone;
    /// `gfx::NativeWindow`.
    type NativeWindow;
    /// `content::WebContentsDelegate`.
    type WebContentsDelegate: ?Sized;
    /// `content::NavigationController`.
    type NavigationController: ?Sized;
    /// `content::SurfaceEmbedConnector`.
    type SurfaceEmbedConnector: ?Sized;
    /// `content::RenderFrameHost`.
    type RenderFrameHost: ?Sized;
    /// `content::RenderViewHost`.
    type RenderViewHost: ?Sized;
    /// `content::RenderWidgetHost`.
    type RenderWidgetHost: ?Sized;
    /// `content::RenderWidgetHostView`.
    type RenderWidgetHostView: content_public_s2::render_widget_host_view::RenderWidgetHostView
        + ?Sized;
    /// `content::Page`.
    type Page: ?Sized;
    /// `content::WebUI`.
    type WebUi: ?Sized;
    /// `content::ScreenOrientationDelegate`.
    type ScreenOrientationDelegate: ?Sized;
    /// `content::BackForwardTransitionAnimationManager`.
    type BackForwardTransitionAnimationManager: ?Sized;
    /// `content::PreloadingAttempt`.
    type PreloadingAttempt: ?Sized;
    /// `content::PrerenderHandle`.
    type PrerenderHandle: ?Sized;
    /// `content::GuestPageHolder`.
    type GuestPageHolder: ?Sized;
    /// `content::FrameEvictionOptOutClient`, the owner of the key.
    type FrameEvictionOptOutClient: ?Sized;
    /// `content::UnownedInnerWebContentsClient`, the owner of the key.
    type UnownedInnerWebContentsClient: ?Sized;
    /// `ui::ColorProvider`.
    type ColorProvider: ui_color_s1::color_variant::ColorProvider + ?Sized;
    /// `ui::ColorProviderKey::ColorMode`.
    type ColorMode;
    /// `ui::ColorProviderSource`.
    type ColorProviderSource: ?Sized;
    /// `ui::AXTreeUpdate`.
    type AxTreeUpdate;
    /// `ui::AXNode`.
    type AxNode: ?Sized;
    /// `ui::AXPropertyFilter`.
    type AxPropertyFilter;
    /// `ui::AXApiType::Type`.
    type AxApiType: Copy;
    /// `ui::AXTreeID`.
    type AxTreeId: Copy;
    /// `ui::AXNodeID`.
    type AxNodeId: Copy;
    /// `blink::web_pref::WebPreferences`.
    type WebPreferences;
    /// `blink::RendererPreferences`.
    type RendererPreferences;
    /// `blink::UserAgentOverride`.
    type UserAgentOverride: Clone;
    /// `blink::mojom::PictureInPictureWindowOptions`.
    type PictureInPictureWindowOptions: Clone;
    /// `blink::mojom::FindOptionsPtr`, the options of a find request.
    type FindOptions;
    /// `blink::mojom::FaviconURLPtr`.
    type FaviconUrl;
    /// `blink::mojom::PointerLockResult`.
    type PointerLockResult;
    /// `blink::mojom::MediaStreamType`.
    type MediaStreamType;
    /// `blink::mojom::PreferredColorScheme`, as `InferredColorSchemeUpdated`
    /// names it.
    type PreferredColorScheme;
    /// `blink::mojom::ViewportIntersectionState`.
    type ViewportIntersectionState;
    /// `blink::mojom::FrameVisibility`.
    type FrameVisibility;
    /// `blink::mojom::CaptureHandleConfig`.
    type CaptureHandleConfig;
    /// `blink::mojom::FaviconUpdateReason`.
    type FaviconUpdateReason;
    /// `blink::mojom::ConsoleMessageLevel`.
    type ConsoleMessageLevel;
    /// `blink::WebInputEvent`.
    type WebInputEvent: ?Sized;
    /// `blink::mojom::ImageDownloadCallback` argument `SkBitmap`.
    type Bitmap;
    /// `cc::BrowserControlsState`.
    type BrowserControlsState: Copy;
    /// `cc::BrowserControlsAnimationParams`.
    type BrowserControlsAnimationParams;
    /// `cc::BrowserControlsOffsetTagModifications`.
    type BrowserControlsOffsetTagModifications;
    /// `perfetto::Track`.
    type PerfettoTrack: ?Sized;
    /// `perfetto::TracedValue`.
    type TracedValue;
    /// `base::ReadOnlySharedMemoryRegion`, for V8 compile hints.
    type ReadOnlySharedMemoryRegion;
    /// `base::Location`, when the contents owner is recorded.
    type OwnerLocation;
    /// `content::ContextMenuParams`.
    type ContextMenuParams: ?Sized;
    /// `content::DropData`.
    type DropData: ?Sized;
    /// `content::MHTMLGenerationParams`.
    type MhtmlGenerationParams;
    /// `content::GlobalDOMNodeId`.
    type GlobalDomNodeId;
    /// `net::HttpNoVarySearchData`.
    type HttpNoVarySearchData;
    /// `net::HttpRequestHeaders`.
    type HttpRequestHeaders;
    /// `blink::mojom::Referrer`, as the prerender entry point takes it.
    type MojomReferrer;
    /// `content::SkColor`, the C++ `uint32_t`.
    type SkColorValue: Copy;
    /// `device::mojom::WakeLockContext`.
    type WakeLockContext: ?Sized;
    /// `base::TerminationStatus`.
    type TerminationStatus: Copy;
    /// `UniqueToken`, `GetUniqueToken() const`.
    fn get_unique_token(&self) -> &UniqueToken;

    /// `GetTracingTrack() const`.
    fn get_tracing_track(&self) -> &Self::PerfettoTrack;

    /// `GetDelegate()`.
    fn get_delegate(&self) -> Option<&Self::WebContentsDelegate>;

    /// `SetDelegate(WebContentsDelegate*)`.
    fn set_delegate(&self, delegate: Option<Rc<Self::WebContentsDelegate>>);

    /// `GetSurfaceEmbedConnector() const`.
    fn get_surface_embed_connector(&self) -> Option<&Self::SurfaceEmbedConnector>;

    /// `GetController()`, and `GetController() const`: one method in Rust.
    fn get_controller(&self) -> &Self::NavigationController;

    /// `GetBrowserContext()`.
    fn get_browser_context(&self) -> &Self::BrowserContext;

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<Self>
    where
        Self: Sized;

    /// `IsNeverComposited()`.
    fn is_never_composited(&self) -> bool;

    /// `GetURL()`.
    fn get_url(&self) -> &GURL;

    /// `GetVisibleURL()`.
    fn get_visible_url(&self) -> &GURL;

    /// `GetLastCommittedURL() const`.
    fn get_last_committed_url(&self) -> &GURL;

    /// `GetPrimaryMainFrame()`, and `GetPrimaryMainFrame() const`: one method.
    fn get_primary_main_frame(&self) -> Option<&Self::RenderFrameHost>;

    /// `GetPrimaryPage()`.
    fn get_primary_page(&self) -> &Self::Page;

    /// `GetFocusedFrame()`.
    fn get_focused_frame(&self) -> Option<&Self::RenderFrameHost>;

    /// `IsPrerenderedFrame(FrameTreeNodeId)`.
    fn is_prerendered_frame(&self, frame_tree_node_id: FrameTreeNodeId) -> bool;

    /// `UnsafeFindFrameByFrameTreeNodeId(FrameTreeNodeId)`.
    fn unsafe_find_frame_by_frame_tree_node_id(
        &self,
        frame_tree_node_id: FrameTreeNodeId,
    ) -> Option<&Self::RenderFrameHost>;

    /// `ForEachRenderFrameHostWithAction(base::FunctionRef<FrameIterationAction(RenderFrameHost*)>)`.
    /// The `FrameIterationAction` is `RenderFrameHost::FrameIterationAction`.
    fn for_each_render_frame_host_with_action(
        &self,
        on_frame: &mut dyn FnMut(&Self::RenderFrameHost) -> Self::FrameIterationAction,
    );

    /// `ForEachRenderFrameHost(base::FunctionRef<void(RenderFrameHost*)>)`.
    fn for_each_render_frame_host(&self, on_frame: &mut dyn FnMut(&Self::RenderFrameHost));

    /// `GetRenderViewHost()`.
    fn get_render_view_host(&self) -> Option<&Self::RenderViewHost>;

    /// `GetRenderWidgetHostView()`.
    fn get_render_widget_host_view(&self) -> Option<&Self::RenderWidgetHostView>;

    /// `GetTopLevelRenderWidgetHostView()`.
    fn get_top_level_render_widget_host_view(&self) -> Option<&Self::RenderWidgetHostView>;

    /// `FindWidgetAtPoint(const gfx::PointF&)`.
    fn find_widget_at_point(&self, point: &PointF) -> Option<&Self::RenderWidgetHost>;

    /// `GetPopupWidgets()`.
    fn get_popup_widgets(&self) -> Vec<&Self::RenderWidgetHostView>;

    /// `RequestAXTreeSnapshot(AXTreeSnapshotCallback, ui::AXMode, size_t,
    /// base::TimeDelta, AXTreeSnapshotPolicy)`.
    fn request_ax_tree_snapshot(
        &self,
        callback: AxTreeSnapshotCallback<Self::AxTreeUpdate>,
        ax_mode: AXMode,
        max_nodes: usize,
        timeout: TimeDelta,
        policy: AxTreeSnapshotPolicy,
    );

    /// `ClosePage()`.
    fn close_page(&self);

    /// `GetThemeColor()`.
    fn get_theme_color(&self) -> Option<Self::SkColorValue>;

    /// `GetBackgroundColor()`.
    fn get_background_color(&self) -> Option<Self::SkColorValue>;

    /// `SetPageBaseBackgroundColor(std::optional<SkColor>)`.
    fn set_page_base_background_color(&self, color: Option<Self::SkColorValue>);

    /// `SetColorProviderSource(ui::ColorProviderSource*)`.
    fn set_color_provider_source(&self, source: Option<Rc<Self::ColorProviderSource>>);

    /// `GetColorProvider() const`.
    fn get_color_provider(&self) -> &Self::ColorProvider;

    /// `GetColorMode() const`.
    fn get_color_mode(&self) -> Self::ColorMode;

    /// `GetWebUI()`.
    fn get_web_ui(&self) -> Option<&Self::WebUi>;

    /// `SetUserAgentOverride(const blink::UserAgentOverride&, bool)`.
    fn set_user_agent_override(
        &self,
        ua_override: Self::UserAgentOverride,
        override_in_new_tabs: bool,
    );

    /// `GetUserAgentOverride()`.
    fn get_user_agent_override(&self) -> &Self::UserAgentOverride;

    /// `SetAlwaysSendSubresourceNotifications()`.
    fn set_always_send_subresource_notifications(&self);

    /// `GetSendSubresourceNotification()`.
    fn get_send_subresource_notification(&self) -> bool;

    /// `IsWebContentsOnlyAccessibilityModeForTesting()`.
    fn is_web_contents_only_accessibility_mode_for_testing(&self) -> bool;

    /// `IsFullAccessibilityModeForTesting()`.
    fn is_full_accessibility_mode_for_testing(&self) -> bool;

    /// `GetAccessibilityMode()`.
    fn get_accessibility_mode(&self) -> AXMode;

    /// `NotifyAccessibilityParentChanged()`.
    fn notify_accessibility_parent_changed(&self);

    /// `ResetAccessibility()`.
    fn reset_accessibility(&self);

    /// `GetAccessibilityRootNode()`.
    fn get_accessibility_root_node(&self) -> Option<&Self::AxNode>;

    /// `DumpAccessibilityTree(bool, std::vector<ui::AXPropertyFilter>)`.
    fn dump_accessibility_tree(
        &self,
        internal: bool,
        property_filters: Vec<Self::AxPropertyFilter>,
    ) -> String;

    /// `DumpAccessibilityTree(ui::AXApiType::Type, std::vector<ui::AXPropertyFilter>)`.
    fn dump_accessibility_tree_for_api_type(
        &self,
        api_type: Self::AxApiType,
        property_filters: Vec<Self::AxPropertyFilter>,
    ) -> String;

    /// `RecordAccessibilityEvents(bool, std::optional<AccessibilityEventCallback>)`.
    /// The callback gets each event as a string.
    fn record_accessibility_events(
        &self,
        start_recording: bool,
        callback: Option<AccessibilityEventCallback>,
    );

    /// `RecordAccessibilityEvents(ui::AXApiType::Type, bool, std::optional<AccessibilityEventCallback>)`.
    fn record_accessibility_events_for_api_type(
        &self,
        api_type: Self::AxApiType,
        start_recording: bool,
        callback: Option<AccessibilityEventCallback>,
    );

    /// `GetTitle()`.
    fn get_title(&self) -> &str;

    /// `UpdateTitleForEntry(NavigationEntry*, const std::u16string&)`. The
    /// title is `&[u16]`, which can hold unpaired surrogates.
    fn update_title_for_entry(&self, entry: &dyn NavigationEntry, title: &[u16]);

    /// `GetApplicationTitle()`.
    fn get_application_title(&self) -> Option<&[u16]>;

    /// `GetSiteInstance()`.
    fn get_site_instance(&self) -> Option<&Self::SiteInstance>;

    /// `IsLoading()`.
    fn is_loading(&self) -> bool;

    /// `IsLoadingExcludingAdSubframes() const`.
    fn is_loading_excluding_ad_subframes(&self) -> bool;

    /// `GetLoadProgress()`.
    fn get_load_progress(&self) -> f64;

    /// `ShouldShowLoadingUI()`.
    fn should_show_loading_ui(&self) -> bool;

    /// `IsDocumentOnLoadCompletedInPrimaryMainFrame()`.
    fn is_document_on_load_completed_in_primary_main_frame(&self) -> bool;

    /// `IsWaitingForResponse()`.
    fn is_waiting_for_response(&self) -> bool;

    /// `HasUncommittedNavigationInPrimaryMainFrame()`.
    fn has_uncommitted_navigation_in_primary_main_frame(&self) -> bool;

    /// `GetLoadState()`.
    fn get_load_state(&self) -> &LoadStateWithParam;

    /// `GetLoadStateHost()`.
    fn get_load_state_host(&self) -> &[u16];

    /// `GetUploadSize()`.
    fn get_upload_size(&self) -> u64;

    /// `GetUploadPosition()`.
    fn get_upload_position(&self) -> u64;

    /// `GetEncoding()`.
    fn get_encoding(&self) -> &str;

    /// `Discard(base::OnceClosure)`.
    fn discard(&self, on_discarded_cb: Box<dyn FnOnce()>);

    /// `WasDiscarded()`.
    fn was_discarded(&self) -> bool;

    /// `SetWasDiscarded(bool)`.
    fn set_was_discarded(&self, was_discarded: bool);

    /// `AboutToBeDiscarded(WebContents*)`.
    fn about_to_be_discarded(&self, new_contents: Option<&Self>)
    where
        Self: Sized;

    /// `NotifyWasDiscarded()`.
    fn notify_was_discarded(&self);

    /// `IncrementCapturerCount(const gfx::Size&, bool, bool, bool)`.
    fn increment_capturer_count(
        &self,
        capture_size: &Size,
        stay_hidden: bool,
        stay_awake: bool,
        is_activity: bool,
    ) -> ScopedClosureRunner;

    /// `IsBeingCaptured()`.
    fn is_being_captured(&self) -> bool;

    /// `IsBeingVisiblyCaptured()`.
    fn is_being_visibly_captured(&self) -> bool;

    /// `KeepPageVisible()`.
    fn keep_page_visible(&self) -> ScopedClosureRunner;

    /// `IsAudioMuted()`.
    fn is_audio_muted(&self) -> bool;

    /// `SetAudioMuted(bool)`.
    fn set_audio_muted(&self, mute: bool);

    /// `IsCurrentlyAudible()`.
    fn is_currently_audible(&self) -> bool;

    /// `IsCapabilityActive(WebContentsCapabilityType)`.
    fn is_capability_active(&self, capability_type: WebContentsCapabilityType) -> bool;

    /// `HasFileSystemAccessHandles()`.
    fn has_file_system_access_handles(&self) -> bool;

    /// `HasPictureInPictureVideo()`.
    fn has_picture_in_picture_video(&self) -> bool;

    /// `HasPictureInPictureDocument()`.
    fn has_picture_in_picture_document(&self) -> bool;

    /// `IsCrashed()`.
    fn is_crashed(&self) -> bool;

    /// `GetCrashedStatus()`.
    fn get_crashed_status(&self) -> Self::TerminationStatus;

    /// `GetCrashedErrorCode()`.
    fn get_crashed_error_code(&self) -> i32;

    /// `IsBeingDestroyed()`.
    fn is_being_destroyed(&self) -> bool;

    /// `ShouldIgnoreUnresponsiveRenderer()`.
    fn should_ignore_unresponsive_renderer(&self) -> bool;

    /// `IsPrivileged()`.
    fn is_privileged(&self) -> bool;

    /// `BoostBackgroundExecution()`.
    fn boost_background_execution(&self);

    /// `NotifyNavigationStateChanged(InvalidateTypes)`.
    fn notify_navigation_state_changed(&self, changed_flags: InvalidateTypes);

    /// `OnAudioStateChanged()`.
    fn on_audio_state_changed(&self);

    /// `MarkAudible()`.
    fn mark_audible(&self) -> ScopedClosureRunner;

    /// `GetLastActiveTimeTicks()`.
    fn get_last_active_time_ticks(&self) -> TimeTicks;

    /// `GetLastActiveTime()`.
    fn get_last_active_time(&self) -> Time;

    /// `WasShown()`.
    fn was_shown(&self);

    /// `WasHidden()`.
    fn was_hidden(&self);

    /// `WasOccluded()`.
    fn was_occluded(&self);

    /// `GetVisibility()`.
    fn get_visibility(&self) -> Visibility;

    /// `UpdateWebContentsVisibility(Visibility)`.
    fn update_web_contents_visibility(&self, visibility: Visibility);

    /// `OptOutFrameEviction(base::PassKey<FrameEvictionOptOutClient>)`.
    fn opt_out_frame_eviction(
        &self,
        key: crate::base_stand_ins::PassKey<Self::FrameEvictionOptOutClient>,
    );

    /// `NeedToFireBeforeUnloadOrUnloadEvents()`.
    fn need_to_fire_before_unload_or_unload_events(&self) -> bool;

    /// `NeedToFireBeforeUnload()`.
    fn need_to_fire_before_unload(&self) -> bool;

    /// `DispatchBeforeUnload(bool)`.
    fn dispatch_before_unload(&self, auto_cancel: bool);

    /// `AttachInnerWebContents(std::unique_ptr<WebContents>, RenderFrameHost*, bool)`.
    fn attach_inner_web_contents(
        &self,
        inner_web_contents: Box<Self>,
        render_frame_host: &Self::RenderFrameHost,
        is_full_page: bool,
    ) where
        Self: Sized;

    /// `AttachUnownedInnerWebContents(base::PassKey<UnownedInnerWebContentsClient>,
    /// WebContents*, RenderFrameHost*)`.
    fn attach_unowned_inner_web_contents(
        &self,
        key: crate::base_stand_ins::PassKey<Self::UnownedInnerWebContentsClient>,
        inner_web_contents: &Self,
        render_frame_host: &Self::RenderFrameHost,
    ) where
        Self: Sized;

    /// `DetachUnownedInnerWebContents(base::PassKey<UnownedInnerWebContentsClient>,
    /// WebContents*)`.
    fn detach_unowned_inner_web_contents(
        &self,
        key: crate::base_stand_ins::PassKey<Self::UnownedInnerWebContentsClient>,
        inner_web_contents: &Self,
    ) where
        Self: Sized;

    /// `AttachGuestPage(std::unique_ptr<GuestPageHolder>, RenderFrameHost*)`.
    fn attach_guest_page(
        &self,
        guest_page: Box<Self::GuestPageHolder>,
        outer_render_frame_host: &Self::RenderFrameHost,
    );

    /// `IsInnerWebContentsForGuest()`.
    fn is_inner_web_contents_for_guest(&self) -> bool;

    /// `GetOuterWebContentsFrame()`.
    fn get_outer_web_contents_frame(&self) -> Option<&Self::RenderFrameHost>;

    /// `GetOuterWebContents()`.
    fn get_outer_web_contents(&self) -> Option<&Self>;

    /// `GetOutermostWebContents()`.
    fn get_outermost_web_contents(&self) -> Option<&Self>;

    /// `GetInnerWebContents()`.
    fn get_inner_web_contents(&self) -> Vec<&Self>;

    /// `GetResponsibleWebContents()`.
    fn get_responsible_web_contents(&self) -> Option<&Self>;

    /// `DidChangeVisibleSecurityState()`.
    fn did_change_visible_security_state(&self);

    /// `SyncRendererPrefs()`.
    fn sync_renderer_prefs(&self);

    /// `Stop()`.
    fn stop(&self);

    /// `SetPageFrozen(bool)`.
    fn set_page_frozen(&self, frozen: bool);

    /// `Clone()`. The Rust name avoids `Clone::clone`.
    fn clone_web_contents(&self) -> Box<Self>
    where
        Self: Sized;

    /// `ReloadFocusedFrame()`.
    fn reload_focused_frame(&self);

    /// `Undo()`.
    fn undo(&self);

    /// `Redo()`.
    fn redo(&self);

    /// `Cut()`.
    fn cut(&self);

    /// `Copy()`.
    fn copy(&self);

    /// `CopyToFindPboard()`.
    fn copy_to_find_pboard(&self);

    /// `CenterSelection()`.
    fn center_selection(&self);

    /// `Paste()`.
    fn paste(&self);

    /// `PasteAndMatchStyle()`.
    fn paste_and_match_style(&self);

    /// `Delete()`.
    fn delete(&self);

    /// `SelectAll()`.
    fn select_all(&self);

    /// `CollapseSelection()`.
    fn collapse_selection(&self);

    /// `ScrollToTopOfDocument()`.
    fn scroll_to_top_of_document(&self);

    /// `ScrollToBottomOfDocument()`.
    fn scroll_to_bottom_of_document(&self);

    /// `AdjustSelectionByCharacterOffset(int, int, bool)`.
    fn adjust_selection_by_character_offset(
        &self,
        start_adjust: i32,
        end_adjust: i32,
        show_selection_menu: bool,
    );

    /// `GetTextSelectionBounds(RenderFrameHost*) const`.
    fn get_text_selection_bounds(&self, render_frame_host: &Self::RenderFrameHost) -> Option<Rect>;

    /// `GetFocusSelectionBounds(RenderFrameHost*) const`.
    fn get_focus_selection_bounds(&self, render_frame_host: &Self::RenderFrameHost)
        -> Option<Rect>;

    /// `RegisterFocusSelectionBoundsChanged(FocusSelectionBoundsChangedCallback)`.
    /// The callback is a `RepeatingCallback<void(RenderWidgetHostView*)>`.
    fn register_focus_selection_bounds_changed(
        &self,
        callback: FocusSelectionBoundsChangedCallback<Self::RenderWidgetHostView>,
    ) -> CallbackListSubscription;

    /// `Replace(const std::u16string&)`.
    fn replace(&self, word: &[u16]);

    /// `ReplaceMisspelling(const std::u16string&)`.
    fn replace_misspelling(&self, word: &[u16]);

    /// `NotifyContextMenuClosed(const ContextMenuParams&)`.
    fn notify_context_menu_closed(&self, params: &Self::ContextMenuParams);

    /// `ExecuteCustomContextMenuCommand(int, const ContextMenuParams&)`.
    fn execute_custom_context_menu_command(&self, action: i32, params: &Self::ContextMenuParams);

    /// `GetNativeView()`.
    fn get_native_view(&self) -> Self::NativeView;

    /// `GetContentNativeView()`.
    fn get_content_native_view(&self) -> Self::NativeView;

    /// `GetTopLevelNativeWindow()`.
    fn get_top_level_native_window(&self) -> Self::NativeWindow;

    /// `GetContainerBounds()`.
    fn get_container_bounds(&self) -> Rect;

    /// `GetViewBounds()`.
    fn get_view_bounds(&self) -> Rect;

    /// `Resize(const gfx::Rect&)`.
    fn resize(&self, new_bounds: &Rect);

    /// `GetSize()`.
    fn get_size(&self) -> Size;

    /// `GetDropData()`.
    fn get_drop_data(&self) -> Option<&Self::DropData>;

    /// `Focus()`.
    fn focus(&self);

    /// `SetInitialFocus()`.
    fn set_initial_focus(&self);

    /// `StoreFocus()`.
    fn store_focus(&self);

    /// `RestoreFocus()`.
    fn restore_focus(&self);

    /// `FocusThroughTabTraversal(bool)`.
    fn focus_through_tab_traversal(&self, reverse: bool);

    /// `ContainsOrIsFocusedWebContents()`.
    fn contains_or_is_focused_web_contents(&self) -> bool;

    /// `IsSavable()`.
    fn is_savable(&self) -> bool;

    /// `OnSavePage()`.
    fn on_save_page(&self);

    /// `SavePage(const base::FilePath&, const base::FilePath&, SavePageType)`.
    fn save_page(
        &self,
        main_file: &std::path::Path,
        dir_path: &std::path::Path,
        save_type: SavePageType,
    ) -> bool;

    /// `SaveFrame(const GURL&, const Referrer&, RenderFrameHost*)`.
    fn save_frame(&self, url: &GURL, referrer: &Referrer, rfh: &Self::RenderFrameHost);

    /// `SaveFrameWithHeaders(const GURL&, const Referrer&, const std::string&,
    /// const std::u16string&, RenderFrameHost*, bool)`.
    fn save_frame_with_headers(
        &self,
        url: &GURL,
        referrer: &Referrer,
        headers: &str,
        suggested_filename: &[u16],
        rfh: &Self::RenderFrameHost,
        is_subresource: bool,
    );

    /// `GenerateMHTML(const MHTMLGenerationParams&, base::OnceCallback<void(int64_t)>)`.
    fn generate_mhtml(&self, params: &Self::MhtmlGenerationParams, callback: Box<dyn FnOnce(i64)>);

    /// `GetContentsMimeType()`.
    fn get_contents_mime_type(&self) -> &str;

    /// `GetMutableRendererPrefs()`.
    fn get_mutable_renderer_prefs(&self) -> &Self::RendererPreferences;

    /// `Close()`.
    fn close(&self);

    /// `SetClosedByUserGesture(bool)`.
    fn set_closed_by_user_gesture(&self, value: bool);

    /// `GetClosedByUserGesture()`.
    fn get_closed_by_user_gesture(&self) -> bool;

    /// `GetMinimumZoomPercent()`.
    fn get_minimum_zoom_percent(&self) -> i32;

    /// `GetMaximumZoomPercent()`.
    fn get_maximum_zoom_percent(&self) -> i32;

    /// `SetPageScale(float)`.
    fn set_page_scale(&self, page_scale_factor: f32);

    /// `SetIgnoreZoomGestures(bool)`.
    fn set_ignore_zoom_gestures(&self, ignore: bool);

    /// `GetPreferredSize() const`.
    fn get_preferred_size(&self) -> Size;

    /// `GotResponseToPointerLockRequest(blink::mojom::PointerLockResult)`.
    fn got_response_to_pointer_lock_request(&self, result: Self::PointerLockResult) -> bool;

    /// `GotPointerLockPermissionResponse(bool)`.
    fn got_pointer_lock_permission_response(&self, allowed: bool);

    /// `DropPointerLockForTesting()`.
    fn drop_pointer_lock_for_testing(&self);

    /// `GotResponseToKeyboardLockRequest(bool)`.
    fn got_response_to_keyboard_lock_request(&self, allowed: bool) -> bool;

    /// `DiscardKeyboardLockRequest()`.
    fn discard_keyboard_lock_request(&self);

    /// `FocusLocationBarByDefault()`.
    fn focus_location_bar_by_default(&self) -> bool;

    /// `HasOpener()`.
    fn has_opener(&self) -> bool;

    /// `GetOpener()`.
    fn get_opener(&self) -> Option<&Self::RenderFrameHost>;

    /// `HasLiveOriginalOpenerChain()`.
    fn has_live_original_opener_chain(&self) -> bool;

    /// `GetFirstWebContentsInLiveOriginalOpenerChain()`.
    fn get_first_web_contents_in_live_original_opener_chain(&self) -> Option<&Self>;

    /// `GetWakeLockContext()`.
    fn get_wake_lock_context(&self) -> Option<&Self::WakeLockContext>;

    /// `DownloadImage(const GURL&, bool, const gfx::Size&, uint32_t, bool,
    /// ImageDownloadCallback)`. The callback gets the id, the HTTP status, the
    /// image URL, the bitmaps and their sizes.
    fn download_image(
        &self,
        url: &GURL,
        is_favicon: bool,
        preferred_size: &Size,
        max_bitmap_size: u32,
        bypass_cache: bool,
        callback: ImageDownloadCallback<Self::Bitmap>,
    ) -> i32;

    /// `DownloadImageFromAxNode(ui::AXTreeID, ui::AXNodeID, const gfx::Size&,
    /// uint32_t, bool, ImageDownloadCallback)`.
    fn download_image_from_ax_node(
        &self,
        tree_id: Self::AxTreeId,
        node_id: Self::AxNodeId,
        preferred_size: &Size,
        max_bitmap_size: u32,
        bypass_cache: bool,
        callback: ImageDownloadCallback<Self::Bitmap>,
    ) -> i32;

    /// `DownloadImageInFrame(const GlobalRenderFrameHostId&, const GURL&, bool,
    /// const gfx::Size&, uint32_t, bool, ImageDownloadCallback)`.
    #[allow(clippy::too_many_arguments)]
    fn download_image_in_frame(
        &self,
        initiator_frame_routing_id: GlobalRenderFrameHostId,
        url: &GURL,
        is_favicon: bool,
        preferred_size: &Size,
        max_bitmap_size: u32,
        bypass_cache: bool,
        callback: ImageDownloadCallback<Self::Bitmap>,
    ) -> i32;

    /// `Find(const std::u16string&, blink::mojom::FindOptionsPtr, bool,
    /// base::FunctionRef<void(int)>)`.
    fn find(
        &self,
        search_text: &[u16],
        options: Self::FindOptions,
        skip_delay: bool,
        on_request_id: &mut dyn FnMut(i32),
    );

    /// `StopFinding(StopFindAction)`. The action is one of the
    /// `STOP_FIND_ACTION_*` constants of `content_public_s2::stop_find_action`.
    fn stop_finding(&self, action: i32);

    /// `WasEverAudible()`.
    fn was_ever_audible(&self) -> bool;

    /// `IsFullscreen()`.
    fn is_fullscreen(&self) -> bool;

    /// `GetOrCreateWebPreferences()`.
    fn get_or_create_web_preferences(&self) -> &Self::WebPreferences;

    /// `NotifyPreferencesChanged()`.
    fn notify_preferences_changed(&self);

    /// `SetWebPreferences(const blink::web_pref::WebPreferences&)`.
    fn set_web_preferences(&self, prefs: Self::WebPreferences);

    /// `OnWebPreferencesChanged()`.
    fn on_web_preferences_changed(&self);

    /// `ExitFullscreen(bool)`.
    fn exit_fullscreen(&self, will_cause_resize: bool);

    /// `ForSecurityDropFullscreen(int64_t)`.
    fn for_security_drop_fullscreen(&self, display_id: i64) -> Option<ScopedClosureRunner>;

    /// `ResumeLoadingCreatedWebContents()`.
    fn resume_loading_created_web_contents(&self);

    /// `SetIsOverlayContent(bool)`.
    fn set_is_overlay_content(&self, is_overlay_content: bool);

    /// `GetCurrentlyPlayingVideoCount() const`.
    fn get_currently_playing_video_count(&self) -> i32;

    /// `GetFullscreenVideoSize()`.
    fn get_fullscreen_video_size(&self) -> Option<Size>;

    /// `ClearFocusedElement()`.
    fn clear_focused_element(&self);

    /// `IsFocusedElementEditable()`.
    fn is_focused_element_editable(&self) -> bool;

    /// `IsShowingContextMenu()`.
    fn is_showing_context_menu(&self) -> bool;

    /// `SetShowingContextMenu(bool)`.
    fn set_showing_context_menu(&self, showing: bool);

    /// `ShowInterestInElement(const GlobalDOMNodeId&)`.
    fn show_interest_in_element(&self, node_id: &Self::GlobalDomNodeId);

    /// `CompletedFirstVisuallyNonEmptyPaint()`.
    fn completed_first_visually_non_empty_paint(&self) -> bool;

    /// `HasRecentInteraction()`.
    fn has_recent_interaction(&self) -> bool;

    /// `GetLastInteractionTimeTicks()`.
    fn get_last_interaction_time_ticks(&self) -> TimeTicks;

    /// `IgnoreInputEvents(std::optional<WebInputEventAuditCallback>)`. The
    /// audit callback is a `RepeatingCallback<bool(const WebInputEvent&)>`.
    fn ignore_input_events(
        &self,
        audit_callback: Option<WebInputEventAuditCallback<Self::WebInputEvent>>,
    ) -> ScopedIgnoreInputEvents;

    /// `ShouldIgnoreInputEventsForTesting()`.
    fn should_ignore_input_events_for_testing(&self) -> bool;

    /// `GetAudioGroupId()`.
    fn get_audio_group_id(&self) -> UnguessableToken;

    /// `GetFaviconURLs() const`.
    fn get_favicon_urls(&self) -> &[Self::FaviconUrl];

    /// `UpdateWindowControlsOverlay(const gfx::Rect&)`.
    fn update_window_controls_overlay(&self, bounding_rect: &Rect);

    /// `GetWindowsControlsOverlayRect() const`.
    fn get_windows_controls_overlay_rect(&self) -> Rect;

    /// `HasActiveEffectivelyFullscreenVideo()`.
    fn has_active_effectively_fullscreen_video(&self) -> bool;

    /// `WriteIntoTrace(perfetto::TracedValue)`.
    fn write_into_trace(&self, context: Self::TracedValue);

    /// `GetCreatorLocation()`.
    fn get_creator_location(&self) -> &'static Location<'static>;

    /// `GetPictureInPictureOptions() const`.
    fn get_picture_in_picture_options(&self) -> Option<&Self::PictureInPictureWindowOptions>;

    /// `UpdateBrowserControlsState(cc::BrowserControlsState, cc::BrowserControlsState,
    /// bool, const std::optional<cc::BrowserControlsOffsetTagModifications>&)`.
    fn update_browser_controls_state(
        &self,
        constraints: Self::BrowserControlsState,
        current: Self::BrowserControlsState,
        animate: bool,
        offset_tag_modifications: Option<&Self::BrowserControlsOffsetTagModifications>,
    );

    /// `StartBrowserControlsAnimation(const cc::BrowserControlsAnimationParams&)`.
    fn start_browser_controls_animation(&self, params: &Self::BrowserControlsAnimationParams);

    /// `SetSupportsDraggableRegions(bool)`.
    fn set_supports_draggable_regions(&self, supports_draggable_regions: bool);

    /// `SetV8CompileHints(base::ReadOnlySharedMemoryRegion)`.
    fn set_v8_compile_hints(&self, data: Self::ReadOnlySharedMemoryRegion);

    /// `SetTabSwitchStartTime(base::TimeTicks, bool, bool, bool)`.
    fn set_tab_switch_start_time(
        &self,
        start_time: TimeTicks,
        destination_is_loaded: bool,
        had_saved_frame_at_start: bool,
        destination_is_frozen: bool,
    );

    /// `StartPrefetch(...)`.
    #[allow(clippy::too_many_arguments)]
    fn start_prefetch(
        &self,
        prefetch_url: &GURL,
        use_prefetch_proxy: bool,
        embedder_histogram_suffix: &str,
        referrer: &Self::MojomReferrer,
        referring_origin: Option<&Origin>,
        no_vary_search_hint: Option<Self::HttpNoVarySearchData>,
        priority: Option<PrefetchPriority>,
        preload_pipeline_info: Option<Rc<PreloadPipelineInfo>>,
        attempt: Weak<Self::PreloadingAttempt>,
        holdback_status_override: PreloadingHoldbackStatus,
        ttl: Option<TimeDelta>,
        should_ignore_saver_modes: bool,
        is_ahead_of_imminent_navigation: bool,
    ) -> Option<Box<dyn PrefetchHandle>>;

    /// `StartPrerendering(...)`. The URL match predicate and the navigation
    /// handle callback are closures, and the handle is the embedder's.
    #[allow(clippy::too_many_arguments)]
    fn start_prerendering(
        &self,
        prerendering_url: &GURL,
        trigger_type: PreloadingTriggerType,
        embedder_histogram_suffix: &str,
        additional_headers: Self::HttpRequestHeaders,
        no_vary_search_hint: Option<Self::HttpNoVarySearchData>,
        page_transition: PageTransition,
        should_warm_up_compositor: bool,
        should_prepare_paint_tree: bool,
        holdback_status_override: PreloadingHoldbackStatus,
        preload_pipeline_info: Option<Rc<PreloadPipelineInfo>>,
        preloading_attempt: Option<&Self::PreloadingAttempt>,
        url_match_predicate: UrlMatchPredicate,
        prerender_navigation_handle_callback: PrerenderNavigationHandleCallback,
        allow_reuse: bool,
        navigation_ui_data: Option<Box<dyn NavigationUIData>>,
    ) -> Option<Box<Self::PrerenderHandle>>;

    /// `CancelAllPrerendering()`.
    fn cancel_all_prerendering(&self);

    /// `IsAllowedToStartPrerendering()`.
    fn is_allowed_to_start_prerendering(&self) -> bool;

    /// `BackNavigationLikely(PreloadingPredictor, WindowOpenDisposition)`.
    fn back_navigation_likely(
        &self,
        predictor: PreloadingPredictor,
        disposition: WindowOpenDisposition,
    );

    /// `CreateDisallowCustomCursorScope(int)`.
    fn create_disallow_custom_cursor_scope(&self, max_dimension_dips: i32) -> ScopedClosureRunner;

    /// `SetOverscrollNavigationEnabled(bool)`.
    fn set_overscroll_navigation_enabled(&self, enabled: bool);

    /// `SetOwnerLocationForDebug(std::optional<base::Location>)`.
    fn set_owner_location_for_debug(&self, owner_location: Option<Self::OwnerLocation>);

    /// `GetMediaCaptureRawDeviceIdsOpened(blink::mojom::MediaStreamType,
    /// base::OnceCallback<void(std::vector<std::string>)>)`.
    fn get_media_capture_raw_device_ids_opened(
        &self,
        media_type: Self::MediaStreamType,
        callback: Box<dyn FnOnce(Vec<String>)>,
    );

    /// `GetBackForwardTransitionAnimationManager()`.
    fn get_back_forward_transition_animation_manager(
        &self,
    ) -> Option<&Self::BackForwardTransitionAnimationManager>;

    /// `GetTargetNetwork()`.
    fn get_target_network(&self) -> NetworkHandle;

    /// `GetOriginalWindowOpenDisposition() const`.
    fn get_original_window_open_disposition(&self) -> WindowOpenDisposition;

    /// `IsForInitialWebUI() const`.
    fn is_for_initial_web_ui(&self) -> bool;

    /// `FrameIterationAction`: `RenderFrameHost::FrameIterationAction`.
    type FrameIterationAction;

    /// `WebContents::Create(const CreateParams&)`. Implemented by
    /// `WebContentsImpl`, which is in another slice.
    fn create(params: CreateParams<'_, Self>) -> Box<Self>
    where
        Self: Sized;

    /// `WebContents::CreateWithSessionStorage(const CreateParams&,
    /// const SessionStorageNamespaceHandleMap&)`.
    fn create_with_session_storage(
        params: CreateParams<'_, Self>,
        session_storage_namespace_map: &crate::session_storage_namespace_handle::SessionStorageNamespaceHandleMap,
    ) -> Box<Self>
    where
        Self: Sized;

    /// `WebContents::FromRenderViewHost(RenderViewHost*)`.
    fn from_render_view_host(rvh: &Self::RenderViewHost) -> Option<Rc<Self>>
    where
        Self: Sized;

    /// `WebContents::FromRenderFrameHost(RenderFrameHost*)`.
    fn from_render_frame_host(rfh: &Self::RenderFrameHost) -> Option<Rc<Self>>
    where
        Self: Sized;

    /// `WebContents::FromFrameTreeNodeId(FrameTreeNodeId)`.
    fn from_frame_tree_node_id(frame_tree_node_id: FrameTreeNodeId) -> Option<Rc<Self>>
    where
        Self: Sized;

    /// `WebContents::SetScreenOrientationDelegate(ScreenOrientationDelegate*)`.
    fn set_screen_orientation_delegate(delegate: Option<Rc<Self::ScreenOrientationDelegate>>)
    where
        Self: Sized;
}
