// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/renderer/render_frame_observer.{h,cc}`: an object that
//! watches one `RenderFrame` in the renderer.
//!
//! The C++ class is a base class with virtual event methods. Here the events
//! are the methods of [`RenderFrameObserver`], with default bodies where the C++
//! ones are empty, and the state (the frame it watches) is
//! [`RenderFrameObserverBase`], which the observer keeps as a field.
//!
//! The events take `&self`. The implementation keeps its state in cells, so
//! that an event can run while the observer is in the frame's list.

use crate::base_stand_ins::ObserverId;
use chromium_mojom::bindings::{Handle, InterfaceEndpointHandle};
use std::rc::{Rc, Weak};
use ui_base_s1::page_transition_types::PageTransition;
use ui_color_s1::ax_mode::AXMode;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

/// What a `RenderFrame` provides to its observers: `AddObserver` and
/// `RemoveObserver`, which keep the list of observers of the frame. The list is
/// in `RenderFrameImpl`, which is not in this slice.
pub trait ObservableRenderFrame {
    /// `RenderFrameImpl::AddObserver(RenderFrameObserver*)`.
    fn add_observer(&self, observer: ObserverId);

    /// `RenderFrameImpl::RemoveObserver(RenderFrameObserver*)`.
    fn remove_observer(&self, observer: ObserverId);
}

/// `RenderFrameObserver::render_frame_`, with the constructor, `Dispose`,
/// `render_frame()` and `RenderFrameGone()` of the C++ class.
///
/// The frame is held as a `Weak` pointer, so the observer does not keep it
/// alive. The C++ destructor calls `Dispose()`, and so does the `Drop` here.
pub struct RenderFrameObserverBase<F: ObservableRenderFrame + ?Sized> {
    id: ObserverId,
    render_frame: Option<Weak<F>>,
}

impl<F: ObservableRenderFrame + ?Sized> RenderFrameObserverBase<F> {
    /// `RenderFrameObserver(RenderFrame*)`: when `render_frame` is set, the
    /// observer adds itself to the observers of the frame.
    pub fn new(render_frame: Option<&Rc<F>>) -> Self {
        let id = ObserverId::next();
        match render_frame {
            Some(frame) => {
                frame.add_observer(id);
                Self {
                    id,
                    render_frame: Some(Rc::downgrade(frame)),
                }
            }
            None => Self {
                id,
                render_frame: None,
            },
        }
    }

    /// `render_frame() const`: the frame, or `None` after `Dispose()` or
    /// `RenderFrameGone()`.
    pub fn render_frame(&self) -> Option<Rc<F>> {
        self.render_frame.as_ref().and_then(Weak::upgrade)
    }

    /// `Dispose()`: removes the observer from the frame and forgets the frame.
    /// It is safe to call more than once.
    pub fn dispose(&mut self) {
        if let Some(frame) = self.render_frame() {
            frame.remove_observer(self.id);
        }
        self.render_frame = None;
    }

    /// `RenderFrameGone()`: forgets the frame, without removing the observer,
    /// because the frame is going away and has no list to remove it from.
    pub fn render_frame_gone(&mut self) {
        self.render_frame = None;
    }
}

impl<F: ObservableRenderFrame + ?Sized> Drop for RenderFrameObserverBase<F> {
    fn drop(&mut self) {
        self.dispose();
    }
}

/// `content::RenderFrameObserver`: the events of one render frame.
pub trait RenderFrameObserver {
    /// The `RenderFrame` type, as the frame implementation names it.
    type RenderFrame: ObservableRenderFrame + ?Sized;

    /// `blink::WebDocumentLoader`.
    type DocumentLoader: ?Sized;
    /// `blink::WebElement`.
    type Element: ?Sized;
    /// `blink::WebFormElement`.
    type FormElement: ?Sized;
    /// `v8::Local<v8::Context>`.
    type V8Context;
    /// `blink::WebNavigationType`.
    type NavigationType;
    /// `blink::WebMeaningfulLayout`.
    type MeaningfulLayout;
    /// `blink::DetachReason`.
    type DetachReason;
    /// `blink::WebWorkerFetchContext`.
    type WorkerFetchContext: ?Sized;
    /// `network::mojom::RequestDestination`.
    type RequestDestination;
    /// `network::mojom::URLResponseHead`.
    type ResponseHead: ?Sized;
    /// `network::URLLoaderCompletionStatus`.
    type LoaderCompletionStatus: ?Sized;
    /// `blink::mojom::ScrollType`.
    type ScrollType;

    /// The base that holds the frame.
    fn base(&self) -> &RenderFrameObserverBase<Self::RenderFrame>;

    /// `OnDestruct()`: the frame is being deleted, and the observer must
    /// delete itself.
    fn on_destruct(&self);

    /// `DidStartNavigation(const GURL&, optional<WebNavigationType>)`.
    fn did_start_navigation(&self, _url: &GURL, _navigation_type: Option<Self::NavigationType>) {}

    /// `ReadyToCommitNavigation(WebDocumentLoader*)`.
    fn ready_to_commit_navigation(&self, _document_loader: &Self::DocumentLoader) {}

    /// `DidCreateNewDocument()`.
    fn did_create_new_document(&self) {}

    /// `DidCreateDocumentElement()`.
    fn did_create_document_element(&self) {}

    /// `DidCommitProvisionalLoad(ui::PageTransition)`.
    fn did_commit_provisional_load(&self, _transition: PageTransition) {}

    /// `DidFailProvisionalLoad()`.
    fn did_fail_provisional_load(&self) {}

    /// `DidFinishLoad()`.
    fn did_finish_load(&self) {}

    /// `DidDispatchDOMContentLoadedEvent()`.
    fn did_dispatch_dom_content_loaded_event(&self) {}

    /// `DidHandleOnloadEvents()`.
    fn did_handle_onload_events(&self) {}

    /// `DidCreateScriptContext(v8::Local<v8::Context>, int32_t)`.
    fn did_create_script_context(&self, _context: &Self::V8Context, _world_id: i32) {}

    /// `WillReleaseScriptContext(v8::Local<v8::Context>, int32_t)`.
    fn will_release_script_context(&self, _context: &Self::V8Context, _world_id: i32) {}

    /// `DidClearWindowObject()`.
    fn did_clear_window_object(&self) {}

    /// `DidChangeScrollOffset(blink::mojom::ScrollType)`.
    fn did_change_scroll_offset(&self, _scroll_type: Self::ScrollType) {}

    /// `WillSubmitForm(const blink::WebFormElement&)`.
    fn will_submit_form(&self, _form: &Self::FormElement) {}

    /// `DidFinishSameDocumentNavigation()`.
    fn did_finish_same_document_navigation(&self) {}

    /// `WillDetach(blink::DetachReason)`.
    fn will_detach(&self, _detach_reason: Self::DetachReason) {}

    /// `DidMeaningfulLayout(blink::WebMeaningfulLayout)`.
    fn did_meaningful_layout(&self, _layout_type: Self::MeaningfulLayout) {}

    /// `DidStartResponse(const url::SchemeHostPort&, int, const
    /// URLResponseHead&, RequestDestination, bool)`.
    fn did_start_response(
        &self,
        _final_response_url: &SchemeHostPort,
        _request_id: i32,
        _response_head: &Self::ResponseHead,
        _request_destination: Self::RequestDestination,
        _is_ad_resource: bool,
    ) {
    }

    /// `DidCompleteResponse(int, const URLLoaderCompletionStatus&)`.
    fn did_complete_response(&self, _request_id: i32, _status: &Self::LoaderCompletionStatus) {}

    /// `DidCancelResponse(int)`.
    fn did_cancel_response(&self, _request_id: i32) {}

    /// `DidReceiveTransferSizeUpdate(int, base::ByteSize)`.
    fn did_receive_transfer_size_update(
        &self,
        _resource_id: i32,
        _received_data_length: chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize,
    ) {
    }

    /// `FocusedElementChanged(const blink::WebElement&)`.
    fn focused_element_changed(&self, _element: &Self::Element) {}

    /// `AccessibilityModeChanged(const ui::AXMode&)`.
    fn accessibility_mode_changed(&self, _mode: &AXMode) {}

    /// `WillCreateWorkerFetchContext(blink::WebWorkerFetchContext*)`.
    fn will_create_worker_fetch_context(&self, _worker_fetch_context: &Self::WorkerFetchContext) {}

    /// `OnOverlayPopupAdDetected(bool)`.
    fn on_overlay_popup_ad_detected(&self, _is_prestitial: bool) {}

    /// `OnLargeStickyAdDetected()`.
    fn on_large_sticky_ad_detected(&self) {}

    /// `OnInterfaceRequestForFrame(const std::string&,
    /// mojo::ScopedMessagePipeHandle*)`. The handle is taken out when the
    /// observer takes the pipe, so it is `&mut Option`.
    fn on_interface_request_for_frame(
        &self,
        _interface_name: &str,
        _interface_pipe: &mut Option<Handle>,
    ) {
    }

    /// `OnAssociatedInterfaceRequestForFrame(const std::string&,
    /// mojo::ScopedInterfaceEndpointHandle*)`. Returns `false` unless the
    /// observer takes the handle, as in the C++ `.cc`.
    fn on_associated_interface_request_for_frame(
        &self,
        _interface_name: &str,
        _handle: &mut Option<InterfaceEndpointHandle>,
    ) -> bool {
        false
    }
}
