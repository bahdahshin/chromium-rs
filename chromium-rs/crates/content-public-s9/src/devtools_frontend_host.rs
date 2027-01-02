// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/devtools_frontend_host.h`.
//!
//! The host is created by `content/browser`, which is in no slice, so the
//! static functions `Create` and `SetupExtensionsAPI` are methods of
//! `DevToolsFrontendHostFactory`. The resource lookups take the resource bundle
//! as `FrontendResourceSource`. Resource bytes stay bytes.

use std::rc::Rc;

use chromium_base::value::Dict;
use content_public_s7::stand_ins::RenderFrameHost;

/// `content::DevToolsFrontendHost`.
pub trait DevToolsFrontendHost {
    /// Called when the frontend sends a message that it must not send. The C++
    /// default does nothing.
    fn bad_message_received(&mut self) {}
}

/// `DevToolsFrontendHost::HandleMessageCallback`.
pub type HandleMessageCallback = Box<dyn Fn(Dict)>;

/// The static functions `DevToolsFrontendHost::Create` and
/// `DevToolsFrontendHost::SetupExtensionsAPI`.
pub trait DevToolsFrontendHostFactory {
    fn create(
        &self,
        frontend_main_frame: &dyn RenderFrameHost,
        handle_message_callback: HandleMessageCallback,
    ) -> Box<dyn DevToolsFrontendHost>;

    fn setup_extensions_api(&self, frame: &dyn RenderFrameHost, extension_api: &str);
}

/// The resources of the DevTools frontend, which the resource bundle serves.
pub trait FrontendResourceSource {
    /// The bytes of the resource at `path`. `None` when there is no such
    /// resource.
    fn get_frontend_resource_bytes(&self, path: &str) -> Option<Rc<[u8]>>;
}

/// `DevToolsFrontendHost::GetFrontendResourceBytes`.
pub fn get_frontend_resource_bytes(
    source: &dyn FrontendResourceSource,
    path: &str,
) -> Option<Rc<[u8]>> {
    source.get_frontend_resource_bytes(path)
}

/// `DevToolsFrontendHost::GetFrontendResource`: the bytes of the resource, or
/// an empty value when the resource does not exist. The C++ `std::string` holds
/// the bytes unchanged.
pub fn get_frontend_resource(source: &dyn FrontendResourceSource, path: &str) -> Vec<u8> {
    match source.get_frontend_resource_bytes(path) {
        Some(bytes) => bytes.to_vec(),
        None => Vec::new(),
    }
}
