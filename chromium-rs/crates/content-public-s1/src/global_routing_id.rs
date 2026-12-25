// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/global_routing_id.h`.
//!
//! The Perfetto trace writer and the `base::Pickle` conversions of
//! `GlobalRenderFrameHostToken` are not ported: their bodies are not in this
//! slice. See the crate documentation.

use std::fmt;

use chromium_base::hash::hash_ints32;
use chromium_mojom::ipc::constants::kRoutingIdNone;
use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::LocalFrameToken;

use crate::child_process_id::ChildProcessId;
use crate::content_constants::INVALID_CHILD_PROCESS_UNIQUE_ID;

/// `IPC::mojom::kRoutingIdNone`: the route ID that is not set.
pub const ROUTING_ID_NONE: i32 = kRoutingIdNone;

/// `content::GlobalRoutingID`: a route ID within a child process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobalRoutingID {
    /// The unique ID of the child process (this is different from OS's PID).
    pub child_id: ChildProcessId,
    /// The route ID.
    pub route_id: i32,
}

impl GlobalRoutingID {
    /// `GlobalRoutingID(ChildProcessId child_id, int route_id)`.
    pub const fn new(child_id: ChildProcessId, route_id: i32) -> Self {
        GlobalRoutingID { child_id, route_id }
    }
}

impl Default for GlobalRoutingID {
    fn default() -> Self {
        GlobalRoutingID {
            child_id: ChildProcessId::default(),
            route_id: ROUTING_ID_NONE,
        }
    }
}

/// `operator<<` of `GlobalRoutingID`.
impl fmt::Display for GlobalRoutingID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GlobalRoutingID({}, {})", self.child_id, self.route_id)
    }
}

/// `content::GlobalRenderFrameHostId`: the process and the route ID of a
/// `RenderFrame`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobalRenderFrameHostId {
    /// The unique ID of the child process (this is different from OS's PID).
    pub child_id: ChildProcessId,
    /// The route ID of a RenderFrame.
    pub frame_routing_id: i32,
}

impl GlobalRenderFrameHostId {
    /// `GlobalRenderFrameHostId(ChildProcessId child_id, int frame_routing_id)`.
    pub const fn new(child_id: ChildProcessId, frame_routing_id: i32) -> Self {
        GlobalRenderFrameHostId {
            child_id,
            frame_routing_id,
        }
    }

    /// `GlobalRenderFrameHostId(int child_id, int frame_routing_id)`, which
    /// takes the child ID as `ChildProcessId::FromUnsafeValue`.
    pub const fn from_unsafe_values(child_id: i32, frame_routing_id: i32) -> Self {
        Self::new(
            ChildProcessId::from_unsafe_value(child_id),
            frame_routing_id,
        )
    }

    /// `explicit operator bool`: true unless the route ID is `kRoutingIdNone`.
    pub const fn is_valid(&self) -> bool {
        self.frame_routing_id != ROUTING_ID_NONE
    }
}

impl Default for GlobalRenderFrameHostId {
    fn default() -> Self {
        GlobalRenderFrameHostId {
            child_id: ChildProcessId::default(),
            frame_routing_id: ROUTING_ID_NONE,
        }
    }
}

/// `operator<<` of `GlobalRenderFrameHostId`.
impl fmt::Display for GlobalRenderFrameHostId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "GlobalRenderFrameHostId({}, {})",
            self.child_id, self.frame_routing_id
        )
    }
}

/// `GlobalRenderFrameHostIdHasher::operator()`: `base::HashInts` of the child
/// ID and the frame route ID.
pub struct GlobalRenderFrameHostIdHasher;

impl GlobalRenderFrameHostIdHasher {
    /// `operator()`.
    pub fn hash(id: &GlobalRenderFrameHostId) -> u64 {
        hash_ints32(id.child_id.value() as u32, id.frame_routing_id as u32)
    }
}

/// `content::GlobalRenderFrameHostToken`: the process and the frame token of a
/// `RenderFrame`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GlobalRenderFrameHostToken {
    /// The unique ID of the child process. Plain `int` in C++.
    pub child_id: i32,
    /// The `LocalFrameToken` of blink::WebLocalFrame.
    pub frame_token: LocalFrameToken,
}

impl GlobalRenderFrameHostToken {
    /// `GlobalRenderFrameHostToken(int child_id, const LocalFrameToken&)`.
    pub fn new(child_id: i32, frame_token: LocalFrameToken) -> Self {
        GlobalRenderFrameHostToken {
            child_id,
            frame_token,
        }
    }

    /// `GlobalRenderFrameHostToken(ChildProcessId, const LocalFrameToken&)`,
    /// which uses `GetUnsafeValue()` of the child ID.
    pub fn from_child_process_id(child_id: ChildProcessId, frame_token: LocalFrameToken) -> Self {
        Self::new(child_id.get_unsafe_value(), frame_token)
    }
}

impl Default for GlobalRenderFrameHostToken {
    fn default() -> Self {
        GlobalRenderFrameHostToken {
            child_id: INVALID_CHILD_PROCESS_UNIQUE_ID,
            frame_token: LocalFrameToken::default(),
        }
    }
}

/// `operator<<` of `GlobalRenderFrameHostToken`. The C++ prints the blink
/// token with its own `operator<<`, which is printed here with `Debug`.
impl fmt::Display for GlobalRenderFrameHostToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "GlobalRenderFrameHostToken({}, {:?})",
            self.child_id, self.frame_token
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_routing_ids_are_not_set() {
        let id = GlobalRoutingID::default();
        assert_eq!(id.route_id, ROUTING_ID_NONE);
        assert!(!GlobalRenderFrameHostId::default().is_valid());
        assert!(GlobalRenderFrameHostId::from_unsafe_values(3, 7).is_valid());
    }

    #[test]
    fn printing_matches_the_cpp_format() {
        let id = GlobalRoutingID::new(ChildProcessId::from_unsafe_value(4), 9);
        assert_eq!(id.to_string(), "GlobalRoutingID(4, 9)");
        let frame = GlobalRenderFrameHostId::from_unsafe_values(3, 7);
        assert_eq!(frame.to_string(), "GlobalRenderFrameHostId(3, 7)");
    }

    #[test]
    fn frame_hasher_uses_both_numbers() {
        let a = GlobalRenderFrameHostId::from_unsafe_values(3, 7);
        let b = GlobalRenderFrameHostId::from_unsafe_values(7, 3);
        assert_ne!(
            GlobalRenderFrameHostIdHasher::hash(&a),
            GlobalRenderFrameHostIdHasher::hash(&b)
        );
    }
}
