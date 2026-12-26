// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/preload_pipeline_info.h`.
//!
//! The header declares only `Create` and a protected destructor. The `.cc` is
//! not in this slice, so [`PreloadPipelineInfo::create`] keeps only the
//! planned maximum preloading type, which is the one value the header
//! describes as its input. See the crate documentation.

use std::sync::Arc;

use crate::preloading::PreloadingType;

/// `content::PreloadPipelineInfo`: a pipeline of preloads that declares the
/// most it can trigger, which is used for the `Sec-Purpose` header.
#[derive(Debug)]
pub struct PreloadPipelineInfo {
    planned_max_preloading_type: PreloadingType,
}

impl PreloadPipelineInfo {
    /// `PreloadPipelineInfo::Create`. The caller says the most preloading type
    /// the pipeline can trigger.
    pub fn create(planned_max_preloading_type: PreloadingType) -> Arc<Self> {
        Arc::new(PreloadPipelineInfo {
            planned_max_preloading_type,
        })
    }

    /// The planned maximum preloading type given to [`Self::create`].
    pub const fn planned_max_preloading_type(&self) -> PreloadingType {
        self.planned_max_preloading_type
    }
}
