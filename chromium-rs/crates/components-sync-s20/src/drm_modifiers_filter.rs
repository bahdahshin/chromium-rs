// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::DrmModifiersFilter`, from `ui/ozone/public/drm_modifiers_filter.h`.
//!
//! The header declares only the pure virtual `Filter`. No crate of the tree
//! has the class, so it is the trait [`DrmModifiersFilter`] here.

use components_viz_s1::shared_image_format::SharedImageFormat;

/// `ui::DrmModifiersFilter`: filters the DRM format modifiers that a client
/// may import for a format.
pub trait DrmModifiersFilter {
    /// `Filter`: returns the modifiers of `modifiers` that can be imported for
    /// `format`, in the order given.
    fn filter(&self, format: SharedImageFormat, modifiers: &[u64]) -> Vec<u64>;
}
