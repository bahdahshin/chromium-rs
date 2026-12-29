// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/accessibility/ax_node_id_forward.h`: the type of accessibility node IDs,
//! and the ranges that the browser and the renderer use for them.

/// `ui::AXNodeID`. Positive IDs match the DOM node IDs that Blink generates.
pub type AXNodeID = i32;

/// `ui::kInvalidAXNodeID`: the ID of a node that is not yet, or no longer,
/// valid.
pub const INVALID_AX_NODE_ID: AXNodeID = 0;

/// `ui::kFirstGeneratedBrowserNodeID`.
pub const FIRST_GENERATED_BROWSER_NODE_ID: AXNodeID = -1;

/// `ui::kLastGeneratedBrowserNodeID`.
pub const LAST_GENERATED_BROWSER_NODE_ID: AXNodeID = -999_999_999;

/// `ui::kInitialEmptyDocumentRootNodeID`: the root of a new, empty tree.
pub const INITIAL_EMPTY_DOCUMENT_ROOT_NODE_ID: AXNodeID = -1_000_000_000;

/// `ui::kFirstGeneratedRendererNodeID`.
pub const FIRST_GENERATED_RENDERER_NODE_ID: AXNodeID = -1_000_000_001;

/// `ui::kLastGeneratedRendererNodeID`.
pub const LAST_GENERATED_RENDERER_NODE_ID: AXNodeID = i32::MIN;

/// `ui::IsValidAXNodeIDFromRenderer`. An ID from a renderer is valid if it is
/// not in the range that the browser reserves, `[-1,000,000,000, -1]`. The
/// range is only checked when the feature is on.
///
/// C++ calls `features::IsAccessibilityCheckAXNodeIDsEnabled()` only when the
/// earlier tests fail. `is_check_enabled` is called in the same way, so it is a
/// closure. That feature is not in any slice yet.
pub fn is_valid_ax_node_id_from_renderer(id: i32, is_check_enabled: impl FnOnce() -> bool) -> bool {
    id >= INVALID_AX_NODE_ID || id <= FIRST_GENERATED_RENDERER_NODE_ID || !is_check_enabled()
}
