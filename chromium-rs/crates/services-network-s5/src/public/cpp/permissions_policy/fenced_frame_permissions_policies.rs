// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/permissions_policy/fenced_frame_permissions_policies.h`.
//!
//! The C++ header declares `kFencedFrameAllowedFeatures` without a value, so
//! the span is empty. The Rust constant is empty too.

use chromium_mojom::services::network::public::mojom::permissions_policy::permissions_policy_feature::PermissionsPolicyFeature;

/// `network::kFencedFrameAllowedFeatures`. Empty, as the declaration has no
/// initializer.
pub const FENCED_FRAME_ALLOWED_FEATURES: &[PermissionsPolicyFeature] = &[];
