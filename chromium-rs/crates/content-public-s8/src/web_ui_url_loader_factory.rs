// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/web_ui_url_loader_factory.h`: the pass key
//! and the functions that create the URL loader factories of WebUI pages.
//!
//! The functions are defined in a `.cc` file that is not in this slice, so
//! they are the methods of `WebUIURLLoaderFactoryProvider`. The C++ pass key
//! admits only the listed friend classes. Here `PassKey` can be made only
//! inside this crate, with `pass_key()`.

use std::collections::BTreeSet;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use content_public_s2::browser_context::BrowserContext;
use url_s3::origin::Origin;

/// `WebUIURLLoaderFactoryPasskey`: a token that only the code of this crate
/// can make.
#[derive(Debug)]
pub struct WebUIURLLoaderFactoryPasskey {
    _private: (),
}

/// `WebUIURLLoaderFactoryPasskey::PassKey`.
pub type PassKey = WebUIURLLoaderFactoryPasskey;

impl WebUIURLLoaderFactoryPasskey {
    /// `WebUIURLLoaderFactoryPasskey::GetPassKey`. The loader that calls it is
    /// in another slice, so nothing in this crate calls it yet.
    pub fn pass_key() -> PassKey {
        WebUIURLLoaderFactoryPasskey { _private: () }
    }
}

/// The functions `CreateWebUIURLLoaderFactory`,
/// `CreateWebUIURLLoaderFactoryForWorker` and
/// `CreateWebUIURLLoaderFactoryWithoutOriginLock`.
pub trait WebUIURLLoaderFactoryProvider {
    /// `content::RenderFrameHost`.
    type RenderFrameHost: ?Sized;
    /// `content::BrowserContext`.
    type Context: BrowserContext;

    /// `CreateWebUIURLLoaderFactory`.
    fn create_web_ui_url_loader_factory(
        &self,
        render_frame_host: &Self::RenderFrameHost,
        scheme: &str,
        allowed_hosts: BTreeSet<String>,
        request_initiator_origin_lock: &Origin,
    ) -> PendingRemote<dyn URLLoaderFactory>;

    /// `CreateWebUIURLLoaderFactoryForWorker`.
    fn create_web_ui_url_loader_factory_for_worker(
        &self,
        browser_context: &Self::Context,
        scheme: &str,
        allowed_hosts: BTreeSet<String>,
        request_initiator_origin_lock: &Origin,
    ) -> PendingRemote<dyn URLLoaderFactory>;

    /// `CreateWebUIURLLoaderFactoryWithoutOriginLock`. `receiver_task_runner`
    /// is `None` for the default task runner of the C++ code.
    fn create_web_ui_url_loader_factory_without_origin_lock(
        &self,
        pass_key: PassKey,
        render_frame_host: &Self::RenderFrameHost,
        scheme: &str,
        allowed_hosts: BTreeSet<String>,
        receiver_task_runner: Option<&TaskQueue>,
    ) -> PendingRemote<dyn URLLoaderFactory>;
}
