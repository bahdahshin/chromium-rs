// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/download_item_utils.h`.
//!
//! The functions are declared in the header and defined in a `.cc` file that is
//! outside this slice. They are a trait that the embedder implements.

use std::rc::Rc;

use content_public_s1::global_routing_id::GlobalRenderFrameHostId;

/// `content::DownloadItemUtils`. Its methods are static in C++, so they have no
/// receiver here.
pub trait DownloadItemUtils {
    /// `download::DownloadItem`.
    type DownloadItem: ?Sized;
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::RenderFrameHost`.
    type RenderFrameHost: ?Sized;

    /// `GetBrowserContext(download_item)`.
    fn get_browser_context(item: &Self::DownloadItem) -> Option<Rc<Self::BrowserContext>>;
    /// `GetWebContents(download_item)`.
    fn get_web_contents(item: &Self::DownloadItem) -> Option<Rc<Self::WebContents>>;
    /// `GetRenderFrameHost(download_item)`.
    fn get_render_frame_host(item: &Self::DownloadItem) -> Option<Rc<Self::RenderFrameHost>>;
    /// `GetRenderFrameHostId(download_item)`.
    fn get_render_frame_host_id(item: &Self::DownloadItem) -> GlobalRenderFrameHostId;
    /// `GetOriginalWebContents(download_item)`.
    fn get_original_web_contents(item: &Self::DownloadItem) -> Option<Rc<Self::WebContents>>;
    /// `AttachInfo(download_item, browser_context, web_contents, id)`.
    fn attach_info(
        item: &mut Self::DownloadItem,
        browser_context: Option<Rc<Self::BrowserContext>>,
        web_contents: Option<Rc<Self::WebContents>>,
        id: GlobalRenderFrameHostId,
    );
    /// `AttachInfoForTesting(download_item, browser_context, web_contents)`.
    fn attach_info_for_testing(
        item: &mut Self::DownloadItem,
        browser_context: Option<Rc<Self::BrowserContext>>,
        web_contents: Option<Rc<Self::WebContents>>,
    );
}
