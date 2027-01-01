// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/public/resource_attribution/frame_context.h`.
//!
//! The header has the class, with its private members, and the comparisons and
//! `AbslHashValue`, which compare the `GlobalRenderFrameHostId` only. The other
//! member functions are in a `.cc` file that is not in this slice, so they are
//! not ported here.
//!
//! The C++ `base::WeakPtr<performance_manager::FrameNode>` is `Weak<N>`: the
//! `FrameNode` class is in no crate, so it is the type parameter `N`.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};
use std::rc::Weak;

use content_public_s1::global_routing_id::GlobalRenderFrameHostId;

/// `resource_attribution::FrameContext`: identifies a frame, by its
/// `GlobalRenderFrameHostId`, and keeps a weak reference to its frame node.
pub struct FrameContext<N: ?Sized> {
    /// `id_`.
    id: GlobalRenderFrameHostId,
    /// `weak_node_`.
    weak_node: Weak<N>,
}

impl<N: ?Sized> FrameContext<N> {
    /// The constructor `FrameContext(GlobalRenderFrameHostId, WeakPtr<FrameNode>)`.
    /// It is private in C++. It is public here, since the functions that
    /// create contexts from frames are in a `.cc` file outside this slice.
    pub fn new(id: GlobalRenderFrameHostId, weak_node: Weak<N>) -> Self {
        Self { id, weak_node }
    }

    /// The `GlobalRenderFrameHostId` of this context. The C++ members are private,
    /// so this is a reader of the port only.
    pub fn render_frame_host_id(&self) -> GlobalRenderFrameHostId {
        self.id
    }

    /// The weak pointer to the frame node, as `GetWeakFrameNode()` gives it.
    pub fn weak_frame_node(&self) -> Weak<N> {
        Weak::clone(&self.weak_node)
    }
}

impl<N: ?Sized> Clone for FrameContext<N> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            weak_node: Weak::clone(&self.weak_node),
        }
    }
}

/// `operator==`: equal `GlobalRenderFrameHostId`s.
impl<N: ?Sized> PartialEq for FrameContext<N> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<N: ?Sized> Eq for FrameContext<N> {}

/// `operator<=>`: orders by `GlobalRenderFrameHostId`.
impl<N: ?Sized> PartialOrd for FrameContext<N> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<N: ?Sized> Ord for FrameContext<N> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

/// `AbslHashValue`: hashes the `GlobalRenderFrameHostId` only.
impl<N: ?Sized> Hash for FrameContext<N> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use content_public_s1::child_process_id::ChildProcessId;
    use std::collections::hash_map::DefaultHasher;
    use std::rc::Rc;

    /// A frame node, for the tests.
    struct FrameNode;

    fn id(child: i32, routing: i32) -> GlobalRenderFrameHostId {
        GlobalRenderFrameHostId::new(ChildProcessId::from_unsafe_value(child), routing)
    }

    fn context(node: &Rc<FrameNode>, id: GlobalRenderFrameHostId) -> FrameContext<FrameNode> {
        FrameContext::new(id, Rc::downgrade(node))
    }

    fn hash_of(context: &FrameContext<FrameNode>) -> u64 {
        let mut hasher = DefaultHasher::new();
        context.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn contexts_compare_by_the_frame_id_only() {
        let node_a = Rc::new(FrameNode);
        let node_b = Rc::new(FrameNode);
        let a = context(&node_a, id(1, 2));
        let same_id = context(&node_b, id(1, 2));
        let other_id = context(&node_a, id(1, 3));
        assert!(a == same_id);
        assert_eq!(a.cmp(&same_id), Ordering::Equal);
        assert_eq!(hash_of(&a), hash_of(&same_id));
        assert!(a != other_id);
        assert!(a < other_id);
    }

    #[test]
    fn ordering_is_by_child_then_routing_id() {
        let node = Rc::new(FrameNode);
        let low_child = context(&node, id(1, 9));
        let high_child = context(&node, id(2, 0));
        assert!(low_child < high_child);
    }

    #[test]
    fn weak_frame_node_follows_the_node() {
        let node = Rc::new(FrameNode);
        let frame = context(&node, id(3, 4));
        assert!(frame.weak_frame_node().upgrade().is_some());
        assert_eq!(frame.render_frame_host_id(), id(3, 4));
        drop(node);
        assert!(frame.weak_frame_node().upgrade().is_none());
    }
}
