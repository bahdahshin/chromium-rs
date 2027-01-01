// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/shared_cors_origin_access_list.h`.
//!
//! `SharedCorsOriginAccessList` is a `RefCountedThreadSafe` class with pure
//! virtual methods, so it is a trait. Its holders are `Rc`: the C++ class is
//! thread-safe, and this port runs it on one thread.

use chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern;
use services_network_s9::origin_access_list::OriginAccessList;
use std::rc::Rc;
use url_s3::origin::Origin;

/// `content::SharedCorsOriginAccessList`.
pub trait SharedCorsOriginAccessList {
    /// `SetForOrigin`: sets the allow and block patterns of `source_origin`, and
    /// runs `closure` once they are set. The access list that
    /// [`SharedCorsOriginAccessList::get_origin_access_list`] returns then
    /// answers with them.
    fn set_for_origin(
        &self,
        source_origin: &Origin,
        allow_patterns: Vec<CorsOriginPattern>,
        block_patterns: Vec<CorsOriginPattern>,
        closure: Box<dyn FnOnce()>,
    );

    /// `GetOriginAccessList()`: the shared access list. It stays valid while this
    /// object lives.
    fn get_origin_access_list(&self) -> &OriginAccessList;
}

/// `SharedCorsOriginAccessList::Create()`. Its definition is in a `.cc` file
/// outside this slice, so the embedder supplies the implementation here.
pub trait SharedCorsOriginAccessListFactory {
    /// Creates a new shared access list.
    fn create() -> Rc<dyn SharedCorsOriginAccessList>
    where
        Self: Sized;
}
