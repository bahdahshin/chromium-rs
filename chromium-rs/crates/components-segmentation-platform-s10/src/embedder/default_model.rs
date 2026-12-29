// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `embedder/default_model` directory of `components/segmentation_platform`.

pub mod contextual_page_actions_model;
pub mod fedcm_user_segment;
pub mod low_user_engagement_model;
pub mod resume_heavy_user_model;
pub mod shopping_user_model;

#[cfg(test)]
pub(crate) mod test_support;
