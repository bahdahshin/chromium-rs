// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/content_index_provider.{h,cc}`.
//!
//! The Content Index API keeps its entries in a provider of the embedder. The
//! mojom types `blink::mojom::ContentDescription` and
//! `blink::mojom::ContentCategory` are not generated in `chromium-mojom`, so
//! the provider takes them as associated types.

use chromium_base::time::Time;
use ui_gfx_s1::geometry::size::Size;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `content::ContentIndexEntry`. `D` is `blink::mojom::ContentDescription`.
#[derive(Debug)]
pub struct ContentIndexEntry<D> {
    pub service_worker_registration_id: i64,
    pub description: D,
    pub launch_url: GURL,
    pub registration_time: Time,
    pub is_top_level_context: bool,
}

impl<D> ContentIndexEntry<D> {
    /// The C++ constructor. The description is moved in.
    pub fn new(
        service_worker_registration_id: i64,
        description: D,
        launch_url: GURL,
        registration_time: Time,
        is_top_level_context: bool,
    ) -> Self {
        Self {
            service_worker_registration_id,
            description,
            launch_url,
            registration_time,
            is_top_level_context,
        }
    }
}

/// `content::ContentIndexProvider`.
pub trait ContentIndexProvider {
    /// `blink::mojom::ContentCategory`.
    type Category;
    /// `blink::mojom::ContentDescription`.
    type Description;

    /// The icon sizes that the platform wants for `category`.
    fn get_icon_sizes(&self, category: Self::Category) -> Vec<Size>;

    fn on_content_added(&mut self, entry: ContentIndexEntry<Self::Description>);

    fn on_content_deleted(
        &mut self,
        service_worker_registration_id: i64,
        origin: &Origin,
        description_id: &str,
    );
}
