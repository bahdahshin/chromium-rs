// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/renderer/render_frame.h`: the frame of a page in the
//! renderer process, as the embedder and the content layer see it.
//!
//! The class is an interface: its methods are pure virtual, and the
//! implementation, `RenderFrameImpl`, is in another slice. So it is a trait.
//! The types that the Blink layer defines are associated types of the trait.

use chromium_mojom::bindings::Handle;
use chromium_mojom::third_party::blink::public::mojom::devtools::console_message::ConsoleMessageLevel;
use content_public_s2::bindings_policy::BindingsPolicySet;
use std::rc::Rc;
use ui_color_s1::ax_mode::AXMode;
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

/// `RenderFrame::DidStartResponseCallback`: a `RepeatingCallback` that gets the
/// final response URL, the request ID, the response head, the destination and
/// whether it is an ad resource.
pub type DidStartResponseCallback<H, D> = Rc<dyn Fn(&SchemeHostPort, i32, &H, D, bool)>;

/// `RenderFrame::DidCompleteResponseCallback`: gets the request ID and the
/// completion status.
pub type DidCompleteResponseCallback<S> = Rc<dyn Fn(i32, &S)>;

/// `RenderFrame::DidCancelResponseCallback`: gets the request ID.
pub type DidCancelResponseCallback = Rc<dyn Fn(i32)>;

/// `content::RenderFrame`.
///
/// Methods that return a C++ pointer that can be null return an `Option`.
/// Methods that take `std::u16string` take `&[u16]`, because a UTF-16 string
/// can hold unpaired surrogates, which `&str` cannot. The static functions
/// are required methods with no default, because the implementation owns
/// the frames.
pub trait RenderFrame {
    /// `blink::WebView` of the frame.
    type WebView: ?Sized;
    /// `blink::WebLocalFrame`.
    type WebLocalFrame: ?Sized;
    /// `RenderAccessibility`.
    type RenderAccessibility: ?Sized;
    /// `blink::web_pref::WebPreferences`.
    type WebPreferences;
    /// `blink::BrowserInterfaceBrokerProxy`.
    type BrowserInterfaceBrokerProxy: ?Sized;
    /// `blink::AssociatedInterfaceRegistry`.
    type AssociatedInterfaceRegistry: ?Sized;
    /// `blink::AssociatedInterfaceProvider`.
    type AssociatedInterfaceProvider: ?Sized;
    /// `blink::TaskType`.
    type TaskType;
    /// `base::SingleThreadTaskRunner`, as the embedder's task runner.
    type TaskRunner: ?Sized;
    /// `RenderFrameMediaPlaybackOptions`.
    type MediaPlaybackOptions;
    /// `blink::scheduler::WebAgentGroupScheduler`.
    type AgentGroupScheduler: ?Sized;
    /// `network::mojom::URLResponseHead`.
    type ResponseHead: ?Sized;
    /// `network::mojom::RequestDestination`.
    type RequestDestination;
    /// `network::URLLoaderCompletionStatus`.
    type LoaderCompletionStatus: ?Sized;

    /// `RenderFrame::FromWebFrame(blink::WebLocalFrame*)`: the frame of a Blink
    /// frame, or `None`.
    fn from_web_frame(web_frame: &Self::WebLocalFrame) -> Option<&Self>
    where
        Self: Sized;

    /// `RenderFrame::ForEach(RenderFrameVisitor*)`: calls `visitor` for each
    /// frame of the renderer.
    fn for_each(visitor: &mut dyn FnMut(&Self))
    where
        Self: Sized;

    /// `GetMainRenderFrame()`.
    fn get_main_render_frame(&self) -> Option<&Self>;

    /// `GetRenderAccessibility()`.
    fn get_render_accessibility(&self) -> Option<&Self::RenderAccessibility>;

    /// `GetWebView()`, and `GetWebView() const`: Rust has no overload on
    /// `self`, so there is one method.
    fn get_web_view(&self) -> Option<&Self::WebView>;

    /// `GetWebFrame()`, and `GetWebFrame() const`: one method in Rust.
    fn get_web_frame(&self) -> Option<&Self::WebLocalFrame>;

    /// `GetBlinkPreferences()`.
    fn get_blink_preferences(&self) -> &Self::WebPreferences;

    /// `ExecuteJavaScript(const std::u16string&)`.
    fn execute_java_script(&self, javascript: &[u16]);

    /// `IsMainFrame()`.
    fn is_main_frame(&self) -> bool;

    /// `IsInFencedFrameTree() const`.
    fn is_in_fenced_frame_tree(&self) -> bool;

    /// `IsHidden()`.
    fn is_hidden(&self) -> bool;

    /// `BindLocalInterface(const std::string&, mojo::ScopedMessagePipeHandle)`.
    fn bind_local_interface(&self, interface_name: &str, interface_pipe: Handle);

    /// `GetBrowserInterfaceBroker()`.
    fn get_browser_interface_broker(&self) -> &Self::BrowserInterfaceBrokerProxy;

    /// `GetAssociatedInterfaceRegistry()`.
    fn get_associated_interface_registry(&self) -> Option<&Self::AssociatedInterfaceRegistry>;

    /// `GetRemoteAssociatedInterfaces()`.
    fn get_remote_associated_interfaces(&self) -> Option<&Self::AssociatedInterfaceProvider>;

    /// `AddMessageToConsole(blink::mojom::ConsoleMessageLevel, const
    /// std::string&)`.
    fn add_message_to_console(&self, level: ConsoleMessageLevel, message: &str);

    /// `IsPasting()`.
    fn is_pasting(&self) -> bool;

    /// `LoadHTMLStringForTesting(std::string_view, const GURL&, const
    /// std::string&, const GURL&, bool)`.
    fn load_html_string_for_testing(
        &self,
        html: &str,
        base_url: &GURL,
        text_encoding: &str,
        unreachable_url: &GURL,
        replace_current_item: bool,
    );

    /// `IsRequestingNavigation()`.
    fn is_requesting_navigation(&self) -> bool;

    /// `GetTaskRunner(blink::TaskType)`.
    fn get_task_runner(&self, task_type: Self::TaskType) -> Rc<Self::TaskRunner>;

    /// `GetEnabledBindings()`.
    fn get_enabled_bindings(&self) -> BindingsPolicySet;

    /// `SetAccessibilityModeForTest(ui::AXMode)`.
    fn set_accessibility_mode_for_test(&self, new_mode: AXMode);

    /// `GetRenderFrameMediaPlaybackOptions()`.
    fn get_render_frame_media_playback_options(&self) -> &Self::MediaPlaybackOptions;

    /// `SetRenderFrameMediaPlaybackOptions(const RenderFrameMediaPlaybackOptions&)`.
    fn set_render_frame_media_playback_options(&self, opts: &Self::MediaPlaybackOptions);

    /// `SetAllowsCrossBrowsingInstanceFrameLookup()`.
    fn set_allows_cross_browsing_instance_frame_lookup(&self);

    /// `ConvertViewportToWindow(const gfx::Rect&)`.
    fn convert_viewport_to_window(&self, rect: &Rect) -> Rect;

    /// `GetDeviceScaleFactor()`.
    fn get_device_scale_factor(&self) -> f32;

    /// `GetAgentGroupScheduler()`.
    fn get_agent_group_scheduler(&self) -> &Self::AgentGroupScheduler;

    /// `SetDidStartResponseCallback(DidStartResponseCallback)`. The callback
    /// is a `RepeatingCallback`, so it is an `Rc<dyn Fn>` here.
    fn set_did_start_response_callback(
        &self,
        callback: DidStartResponseCallback<Self::ResponseHead, Self::RequestDestination>,
    );

    /// `SetDidCompleteResponseCallback(DidCompleteResponseCallback)`.
    fn set_did_complete_response_callback(
        &self,
        callback: DidCompleteResponseCallback<Self::LoaderCompletionStatus>,
    );

    /// `SetDidCancelResponseCallback(DidCancelResponseCallback)`.
    fn set_did_cancel_response_callback(&self, callback: DidCancelResponseCallback);
}
