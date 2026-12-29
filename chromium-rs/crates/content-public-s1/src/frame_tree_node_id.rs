// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/frame_tree_node_id.h`.

use crate::id_type::IdType;

/// The tag that tells frame tree node IDs apart.
pub enum FrameTreeNodeIdTag {}

/// `content::FrameTreeNodeId`: a 32-bit ID whose invalid value is -1.
pub type FrameTreeNodeId = IdType<FrameTreeNodeIdTag, -1>;
