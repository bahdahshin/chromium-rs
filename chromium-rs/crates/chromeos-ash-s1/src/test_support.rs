// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the tests, from `audio_device_selection_test_base.cc`.

use crate::audio_node::AudioNode;

/// The node counter of `AudioDeviceSelectionTestBase`. Each test has its own.
#[derive(Default)]
pub struct NodeFactory {
    node_count: u64,
}

impl NodeFactory {
    /// `NewInputNode`.
    pub fn new_input_node(&mut self, node_type: &str) -> AudioNode {
        self.new_node(true, node_type)
    }

    /// `NewOutputNode`.
    pub fn new_output_node(&mut self, node_type: &str) -> AudioNode {
        self.new_node(false, node_type)
    }

    /// `NewNode`. Counts twice, as the C++ does: once here and once in
    /// `NewNodeWithName`.
    fn new_node(&mut self, is_input: bool, node_type: &str) -> AudioNode {
        self.node_count += 1;
        let name = format!("{}-{}", node_type, self.node_count);
        self.new_node_with_name(is_input, node_type, &name)
    }

    /// `NewNodeWithName`.
    fn new_node_with_name(&mut self, is_input: bool, node_type: &str, name: &str) -> AudioNode {
        self.node_count += 1;
        let id = self.node_count;
        AudioNode::new(
            is_input,
            id,
            true,
            id,
            id,
            name.to_string(),
            node_type.to_string(),
            name.to_string(),
            false,
            0,
            2,
            0,
            0,
        )
    }
}
