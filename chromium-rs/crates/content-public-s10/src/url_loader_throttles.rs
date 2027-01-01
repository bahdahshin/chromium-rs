// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/url_loader_throttles.h`.
//!
//! The functions are declared in the header and defined in a `.cc` file outside
//! this slice. They are a trait that the embedder implements.

use std::rc::Rc;

use content_public_s1::frame_tree_node_id::FrameTreeNodeId;
use services_network_s6::resource_request::ResourceRequest;
use third_party_blink_s1::url_loader_throttle::URLLoaderThrottle;

/// The content-browser URL loader throttle functions.
pub trait ContentBrowserURLLoaderThrottles {
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::NavigationUIData`.
    type NavigationUiData: ?Sized;

    /// `CreateContentBrowserURLLoaderThrottles(...)`. `wc_getter` is the
    /// `RepeatingCallback<WebContents*()>`, and `navigation_id` is the
    /// `std::optional<int64_t>`.
    #[allow(clippy::too_many_arguments)]
    fn create_content_browser_url_loader_throttles(
        &self,
        request: &ResourceRequest,
        browser_context: &Self::BrowserContext,
        wc_getter: &dyn Fn() -> Option<Rc<Self::WebContents>>,
        navigation_ui_data: Option<&Self::NavigationUiData>,
        frame_tree_node_id: FrameTreeNodeId,
        navigation_id: Option<i64>,
        include_variations_throttle: bool,
    ) -> Vec<Box<dyn URLLoaderThrottle>>;

    /// `CreateContentBrowserURLLoaderThrottlesForKeepAlive(...)`.
    fn create_content_browser_url_loader_throttles_for_keep_alive(
        &self,
        browser_context: &Self::BrowserContext,
        frame_tree_node_id: FrameTreeNodeId,
    ) -> Vec<Box<dyn URLLoaderThrottle>>;
}
