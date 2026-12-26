// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/debug_marker_manager.h` and `.cc`.

/// `DebugMarkerManager::Group`: one group of debug markers.
#[derive(Debug, Clone)]
struct Group {
    name: String,
    marker: String,
}

impl Group {
    /// `Group(name)`: the marker starts as the name.
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            marker: name.to_string(),
        }
    }

    /// `SetMarker(marker)`: the marker is the name, a dot and `marker`.
    fn set_marker(&mut self, marker: &str) {
        self.marker = format!("{}.{}", self.name, marker);
    }
}

/// `gles2::DebugMarkerManager`: a stack of groups of debug markers.
#[derive(Debug)]
pub struct DebugMarkerManager {
    /// The bottom group is the root. It is never popped.
    group_stack: Vec<Group>,
}

impl Default for DebugMarkerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DebugMarkerManager {
    /// `DebugMarkerManager()`: pushes the root group.
    pub fn new() -> Self {
        Self {
            group_stack: vec![Group::new("")],
        }
    }

    /// `GetMarker()`: the marker of the top group.
    pub fn get_marker(&self) -> &str {
        match self.group_stack.last() {
            Some(group) => &group.marker,
            None => "",
        }
    }

    /// `SetMarker(marker)`: sets the marker of the top group.
    pub fn set_marker(&mut self, marker: &str) {
        if let Some(group) = self.group_stack.last_mut() {
            group.set_marker(marker);
        }
    }

    /// `PushGroup(name)`: pushes a group named after the top group and `name`.
    pub fn push_group(&mut self, name: &str) {
        let top_name = match self.group_stack.last() {
            Some(group) => group.name.as_str(),
            None => "",
        };
        let new_name = format!("{top_name}.{name}");
        self.group_stack.push(Group::new(&new_name));
    }

    /// `PopGroup()`: removes the top group. It is safe to call when the stack
    /// has only the root group.
    pub fn pop_group(&mut self) {
        if self.group_stack.len() > 1 {
            self.group_stack.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        let mut manager = DebugMarkerManager::new();
        // Test we can get root.
        assert_eq!(manager.get_marker(), "");
        // Test it's safe to pop an empty stack.
        manager.pop_group();
        // Test we can still get root.
        assert_eq!(manager.get_marker(), "");

        // Test setting a marker.
        manager.set_marker("mark1");
        assert_eq!(manager.get_marker(), ".mark1");
        manager.set_marker("mark2");
        assert_eq!(manager.get_marker(), ".mark2");

        // Test pushing a group.
        manager.push_group("abc");
        assert_eq!(manager.get_marker(), ".abc");
        // Test setting a marker on the group.
        manager.set_marker("mark3");
        assert_eq!(manager.get_marker(), ".abc.mark3");
        manager.set_marker("mark4");
        assert_eq!(manager.get_marker(), ".abc.mark4");

        // Test pushing a 2nd group.
        manager.push_group("def");
        assert_eq!(manager.get_marker(), ".abc.def");
        // Test setting a marker on the group.
        manager.set_marker("mark5");
        assert_eq!(manager.get_marker(), ".abc.def.mark5");
        manager.set_marker("mark6");
        assert_eq!(manager.get_marker(), ".abc.def.mark6");

        // Test poping 2nd group.
        manager.pop_group();
        assert_eq!(manager.get_marker(), ".abc.mark4");
        manager.pop_group();
        assert_eq!(manager.get_marker(), ".mark2");
        manager.pop_group();
        assert_eq!(manager.get_marker(), ".mark2");
    }
}
