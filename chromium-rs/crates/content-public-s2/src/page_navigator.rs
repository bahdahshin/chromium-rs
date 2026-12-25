// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/page_navigator.h` and `.cc`: the parameters of
//! opening a URL, and the interface that opens it.
//!
//! The C++ `OpenURLParams` also has the source `SiteInstance`, the POST body,
//! the blob URL loader factory and the triggering event info. Those types are
//! not in the crates of this port, so these fields are not here; see `lib.rs`.

use crate::initiator_navigation_state::InitiatorNavigationState;
use crate::navigation_handle::NavigationHandle;
use crate::navigation_ui_data::CloneableNavigationUIDataPtr;
use crate::referrer::{Referrer, ReferrerDeps};
use crate::reload_type::ReloadType;
use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::LocalFrameToken;
use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
use content_public_s1::content_constants::INVALID_CHILD_PROCESS_UNIQUE_ID;
use content_public_s1::frame_tree_node_id::FrameTreeNodeId;
use content_public_s1::global_routing_id::ROUTING_ID_NONE;
use std::rc::Rc;
use ui_base_s1::page_transition_types::PageTransition;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `content::OpenURLParams`: what to open, and where it came from.
#[derive(Clone)]
pub struct OpenURLParams {
    /// `url`.
    pub url: GURL,
    /// `referrer`.
    pub referrer: Referrer,
    /// `initiator_frame_token`.
    pub initiator_frame_token: Option<LocalFrameToken>,
    /// `initiator_process_id`.
    pub initiator_process_id: i32,
    /// `initiator_origin`.
    pub initiator_origin: Option<Origin>,
    /// `initiator_base_url`.
    pub initiator_base_url: Option<GURL>,
    /// `initiator_navigation_state`.
    pub initiator_navigation_state: Option<Rc<dyn InitiatorNavigationState>>,
    /// `should_ignore_initiator_policies_for_inheritance`.
    pub should_ignore_initiator_policies_for_inheritance: bool,
    /// `redirect_chain`.
    pub redirect_chain: Vec<GURL>,
    /// `extra_headers`.
    pub extra_headers: String,
    /// `frame_tree_node_id`.
    pub frame_tree_node_id: FrameTreeNodeId,
    /// `source_render_frame_id`.
    pub source_render_frame_id: i32,
    /// `source_render_process_id`.
    pub source_render_process_id: i32,
    /// `disposition`.
    pub disposition: WindowOpenDisposition,
    /// `transition`.
    pub transition: PageTransition,
    /// `is_renderer_initiated`.
    pub is_renderer_initiated: bool,
    /// `should_replace_current_entry`.
    pub should_replace_current_entry: bool,
    /// `user_gesture`.
    pub user_gesture: bool,
    /// `started_by_ad`.
    pub started_by_ad: bool,
    /// `started_from_context_menu`.
    pub started_from_context_menu: bool,
    /// `is_service_worker_open_window`.
    pub is_service_worker_open_window: bool,
    /// `href_translate`.
    pub href_translate: String,
    /// `reload_type`.
    pub reload_type: ReloadType,
    /// `is_pdf`.
    pub is_pdf: bool,
    /// `has_rel_opener`.
    pub has_rel_opener: bool,
    /// `internal_scroll_to_text_fragment`.
    pub internal_scroll_to_text_fragment: Option<String>,
    /// `navigation_ui_data`.
    pub navigation_ui_data: CloneableNavigationUIDataPtr,
}

impl OpenURLParams {
    /// The member defaults that every constructor of the C++ class has.
    fn with_defaults(
        url: GURL,
        referrer: Referrer,
        frame_tree_node_id: FrameTreeNodeId,
        disposition: WindowOpenDisposition,
        transition: PageTransition,
        is_renderer_initiated: bool,
    ) -> Self {
        Self {
            url,
            referrer,
            initiator_frame_token: None,
            initiator_process_id: INVALID_CHILD_PROCESS_UNIQUE_ID,
            initiator_origin: None,
            initiator_base_url: None,
            initiator_navigation_state: None,
            should_ignore_initiator_policies_for_inheritance: false,
            redirect_chain: Vec::new(),
            extra_headers: String::new(),
            frame_tree_node_id,
            source_render_frame_id: ROUTING_ID_NONE,
            source_render_process_id: INVALID_CHILD_PROCESS_UNIQUE_ID,
            disposition,
            transition,
            is_renderer_initiated,
            should_replace_current_entry: false,
            user_gesture: !is_renderer_initiated,
            started_by_ad: false,
            started_from_context_menu: false,
            is_service_worker_open_window: false,
            href_translate: String::new(),
            reload_type: ReloadType::NONE,
            is_pdf: false,
            has_rel_opener: false,
            internal_scroll_to_text_fragment: None,
            navigation_ui_data: CloneableNavigationUIDataPtr::new(),
        }
    }

    /// `OpenURLParams(url, referrer, disposition, transition, is_renderer_initiated)`.
    pub fn new(
        url: GURL,
        referrer: Referrer,
        disposition: WindowOpenDisposition,
        transition: PageTransition,
        is_renderer_initiated: bool,
    ) -> Self {
        Self::with_defaults(
            url,
            referrer,
            FrameTreeNodeId::default(),
            disposition,
            transition,
            is_renderer_initiated,
        )
    }

    /// `OpenURLParams(url, referrer, disposition, transition, is_renderer_initiated,
    /// started_from_context_menu)`.
    pub fn new_with_context_menu(
        url: GURL,
        referrer: Referrer,
        disposition: WindowOpenDisposition,
        transition: PageTransition,
        is_renderer_initiated: bool,
        started_from_context_menu: bool,
    ) -> Self {
        let mut params = Self::new(
            url,
            referrer,
            disposition,
            transition,
            is_renderer_initiated,
        );
        params.started_from_context_menu = started_from_context_menu;
        params
    }

    /// `OpenURLParams(url, referrer, frame_tree_node_id, disposition, transition,
    /// is_renderer_initiated)`.
    pub fn new_with_frame(
        url: GURL,
        referrer: Referrer,
        frame_tree_node_id: FrameTreeNodeId,
        disposition: WindowOpenDisposition,
        transition: PageTransition,
        is_renderer_initiated: bool,
    ) -> Self {
        Self::with_defaults(
            url,
            referrer,
            frame_tree_node_id,
            disposition,
            transition,
            is_renderer_initiated,
        )
    }

    /// `OpenURLParams::FromNavigationHandle(NavigationHandle*)`. The handle must
    /// have a redirect chain, which it has after a navigation starts.
    ///
    /// # Panics
    ///
    /// Panics in debug builds when the redirect chain is empty, as the C++
    /// `DCHECK` does. In release builds the C++ `pop_back` of an empty chain is
    /// undefined, and here nothing is removed.
    pub fn from_navigation_handle<D: ReferrerDeps>(
        deps: &D,
        handle: &dyn NavigationHandle,
    ) -> Self {
        let mut params = Self::with_defaults(
            handle.get_url().clone(),
            Referrer::from_blink(deps, handle.get_referrer()),
            handle.get_frame_tree_node_id(),
            WindowOpenDisposition::kCurrentTab,
            handle.get_page_transition(),
            handle.is_renderer_initiated(),
        );
        params.initiator_origin = handle.get_initiator_origin().cloned();
        params.initiator_base_url = handle.get_initiator_base_url().cloned();
        params.initiator_navigation_state = handle.get_initiator_navigation_state();
        params.user_gesture = handle.has_user_gesture();
        params.started_from_context_menu = handle.was_started_from_context_menu();
        params.href_translate = handle.get_href_translate().to_string();
        params.reload_type = handle.get_reload_type();
        if handle.is_in_outermost_main_frame() {
            if let Some(ui_data) = handle.get_navigation_ui_data() {
                params.navigation_ui_data = CloneableNavigationUIDataPtr::from_box(
                    ui_data.maybe_create_for_redispatched_navigation(),
                );
            }
        }
        let mut redirect_chain = handle.get_redirect_chain().to_vec();
        debug_assert!(!redirect_chain.is_empty(), "DCHECK(redirect_chain.size())");
        redirect_chain.pop();
        params.redirect_chain = redirect_chain;
        params
    }

    /// `CreateBrowserInitiated(...)`.
    pub fn create_browser_initiated(
        url: GURL,
        disposition: WindowOpenDisposition,
        transition: PageTransition,
        referrer: Referrer,
        started_from_context_menu: bool,
        frame_tree_node_id: FrameTreeNodeId,
    ) -> Self {
        let mut params = Self::new_with_frame(
            url,
            referrer,
            frame_tree_node_id,
            disposition,
            transition,
            false,
        );
        params.started_from_context_menu = started_from_context_menu;
        params
    }

    /// `CreateRendererInitiated(...)`.
    pub fn create_renderer_initiated(
        url: GURL,
        disposition: WindowOpenDisposition,
        transition: PageTransition,
        referrer: Referrer,
        initiator_navigation_state: Option<Rc<dyn InitiatorNavigationState>>,
        started_from_context_menu: bool,
        frame_tree_node_id: FrameTreeNodeId,
    ) -> Self {
        let mut params = Self::new_with_frame(
            url,
            referrer,
            frame_tree_node_id,
            disposition,
            transition,
            true,
        );
        params.started_from_context_menu = started_from_context_menu;
        params.initiator_navigation_state = initiator_navigation_state;
        params
    }
}

/// The callback that `OpenURL` runs with the navigation handle.
pub type NavigationHandleCallback = Box<dyn FnOnce(&dyn NavigationHandle)>;

/// `content::PageNavigator`: opens a URL in a page. `WebContents` is the type
/// of the page, which is in the embedder.
pub trait PageNavigator {
    /// The `WebContents` that `OpenURL` returns.
    type WebContents;

    /// `OpenURL(params, navigation_handle_callback)`. The callback gets the
    /// navigation handle, once the navigation has one.
    fn open_url(
        &self,
        params: &OpenURLParams,
        navigation_handle_callback: NavigationHandleCallback,
    ) -> Option<Self::WebContents>;
}
