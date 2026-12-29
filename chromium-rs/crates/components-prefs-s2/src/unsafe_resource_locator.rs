// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/security_interstitials/core/unsafe_resource_locator.h` and `.cc`.

use chromium_base::token::UnguessableToken;

/// `UnsafeResourceLocator::RenderProcessId`, the underlying type of
/// `content::ChildProcessId`.
pub type RenderProcessId = i32;

/// `UnsafeResourceLocator::RenderFrameToken`, an optional unguessable token.
pub type RenderFrameToken = Option<UnguessableToken>;

/// `UnsafeResourceLocator::FrameTreeNodeId`, the underlying type of
/// `content::FrameTreeNodeId`.
pub type FrameTreeNodeId = i32;

/// `UnsafeResourceLocator::kNoRenderProcessId`: equal to
/// `ChildProcessHost::kInvalidUniqueID`.
pub const NO_RENDER_PROCESS_ID: RenderProcessId = -1;

/// `UnsafeResourceLocator::kNoFrameTreeNodeId`: equal to the invalid value of
/// `content::FrameTreeNodeId`.
pub const NO_FRAME_TREE_NODE_ID: FrameTreeNodeId = -1;

/// Globally identifies a `RenderFrameHost`. It is associated with a valid
/// `UnsafeResource`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsafeResourceLocator {
    /// The render process ID, or [`NO_RENDER_PROCESS_ID`].
    pub render_process_id: RenderProcessId,
    /// The render frame token, if any.
    pub render_frame_token: RenderFrameToken,
    /// The frame tree node ID, or [`NO_FRAME_TREE_NODE_ID`].
    pub frame_tree_node_id: FrameTreeNodeId,
}

impl Default for UnsafeResourceLocator {
    /// `UnsafeResourceLocator()`: no process, no token and no frame tree node.
    fn default() -> Self {
        Self {
            render_process_id: NO_RENDER_PROCESS_ID,
            render_frame_token: None,
            frame_tree_node_id: NO_FRAME_TREE_NODE_ID,
        }
    }
}

impl UnsafeResourceLocator {
    /// `UnsafeResourceLocator::CreateForRenderFrameToken`.
    pub fn create_for_render_frame_token(
        render_process_id: RenderProcessId,
        render_frame_token: RenderFrameToken,
    ) -> Self {
        Self::new(render_process_id, render_frame_token, NO_FRAME_TREE_NODE_ID)
    }

    /// `UnsafeResourceLocator::CreateForFrameTreeNodeId`.
    pub fn create_for_frame_tree_node_id(frame_tree_node_id: FrameTreeNodeId) -> Self {
        Self::new(NO_RENDER_PROCESS_ID, None, frame_tree_node_id)
    }

    /// `UnsafeResourceLocator::UnsafeResourceLocator(RenderProcessId,
    /// const RenderFrameToken&, FrameTreeNodeId)`.
    pub fn new(
        render_process_id: RenderProcessId,
        render_frame_token: RenderFrameToken,
        frame_tree_node_id: FrameTreeNodeId,
    ) -> Self {
        Self {
            render_process_id,
            render_frame_token,
            frame_tree_node_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_ids() {
        let locator = UnsafeResourceLocator::default();
        assert_eq!(NO_RENDER_PROCESS_ID, locator.render_process_id);
        assert_eq!(None, locator.render_frame_token);
        assert_eq!(NO_FRAME_TREE_NODE_ID, locator.frame_tree_node_id);
    }

    #[test]
    fn frame_token_creation_leaves_the_tree_node_unset() {
        let token =
            UnguessableToken::create(&chromium_base::token::TestRandom(std::cell::Cell::new(5)));
        let locator = UnsafeResourceLocator::create_for_render_frame_token(7, Some(token));
        assert_eq!(7, locator.render_process_id);
        assert_eq!(Some(token), locator.render_frame_token);
        assert_eq!(NO_FRAME_TREE_NODE_ID, locator.frame_tree_node_id);
    }

    #[test]
    fn tree_node_creation_leaves_the_process_unset() {
        let locator = UnsafeResourceLocator::create_for_frame_tree_node_id(42);
        assert_eq!(NO_RENDER_PROCESS_ID, locator.render_process_id);
        assert_eq!(None, locator.render_frame_token);
        assert_eq!(42, locator.frame_tree_node_id);
    }

    #[test]
    fn copies_are_equal() {
        let locator = UnsafeResourceLocator::new(1, None, 2);
        assert_eq!(locator, locator.clone());
    }
}
