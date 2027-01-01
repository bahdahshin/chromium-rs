// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/new_badge/new_badge_specification.h`
//! and `.cc`: a description of a "New" badge that is tied to a feature.

use chromium_base::feature::Feature;
use components_user_education_s2::user_education_metadata::Metadata;

/// `user_education::NewBadgeSpecification`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewBadgeSpecification {
    /// The feature that the badge is tied to. `None` in the default state, as
    /// the C++ `raw_ptr` is `nullptr`.
    pub feature: Option<&'static Feature>,
    /// Ownership, release milestone, feature dependencies and description, for
    /// the User Education Internals page.
    pub metadata: Metadata,
}

impl NewBadgeSpecification {
    /// The constructor with a feature and metadata.
    pub fn new(feature: &'static Feature, metadata: Metadata) -> Self {
        Self {
            feature: Some(feature),
            metadata,
        }
    }
}
