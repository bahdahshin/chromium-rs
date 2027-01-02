// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/content_index_context.h`.
//!
//! The interface of the storage behind the Content Index API. The mojom error
//! enum `blink::mojom::ContentIndexError` and the description type are taken as
//! associated types, as in `content_index_provider`.

use ui_gfx_codec_s1::skia::SkBitmap;
use url_s3::origin::Origin;

use super::content_index_provider::ContentIndexEntry;

/// `ContentIndexContext::GetAllEntriesCallback`.
pub type GetAllEntriesCallback<E, D> = Box<dyn FnOnce(E, Vec<ContentIndexEntry<D>>)>;

/// `ContentIndexContext::GetEntryCallback`.
pub type GetEntryCallback<D> = Box<dyn FnOnce(Option<ContentIndexEntry<D>>)>;

/// `content::ContentIndexContext`.
pub trait ContentIndexContext {
    /// `blink::mojom::ContentIndexError`.
    type Error;
    /// `blink::mojom::ContentDescription`.
    type Description;

    fn get_icons(
        &mut self,
        service_worker_registration_id: i64,
        description_id: &str,
        callback: Box<dyn FnOnce(Vec<SkBitmap>)>,
    );

    fn get_all_entries(&mut self, callback: GetAllEntriesCallback<Self::Error, Self::Description>);

    fn get_entry(
        &mut self,
        service_worker_registration_id: i64,
        description_id: &str,
        callback: GetEntryCallback<Self::Description>,
    );

    fn on_user_deleted_item(
        &mut self,
        service_worker_registration_id: i64,
        origin: &Origin,
        description_id: &str,
    );
}
