// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/public/graph/graph_operations.h`.
//!
//! The C++ struct has static functions over the `PageNode`, `FrameNode`,
//! `ProcessNode` and `WorkerNode` classes, which no crate has. Their logic is
//! the logic of `graph/graph_operations.cc` and of `graph/graph_impl_operations.cc`,
//! which walks the frame trees through the impl classes. Here the node classes
//! are the traits [`PageNode`], [`FrameNode`], [`ProcessNode`] and
//! [`WorkerNode`], with exactly the calls that the walks make. The static
//! functions are the default methods of [`GraphOperations`]: an implementor
//! names its node types and gets the functions.
//!
//! The pages and processes that the C++ returns in a `flat_set` of pointers are
//! returned in the order of first appearance, without repeats. The C++ order is
//! the order of the pointer values, which the caller cannot use.

use std::collections::HashSet;
use std::ptr;

use content_public_s1::frame_tree_node_id::FrameTreeNodeId;

/// The calls that the graph operations make on a page node.
pub trait PageNode {
    /// The frames of this page's frame trees.
    type Frame: FrameNode<Page = Self>;

    /// The main frame nodes of the page, in order.
    fn main_frame_nodes(&self) -> Vec<&Self::Frame>;
}

/// The calls that the graph operations make on a frame node.
pub trait FrameNode {
    /// The page that the frame belongs to.
    type Page: PageNode<Frame = Self>;
    /// The process that hosts the frame.
    type Process: ProcessNode<Frame = Self>;

    /// `FrameNode::page_node()`.
    fn page_node(&self) -> &Self::Page;

    /// `FrameNode::process_node()`.
    fn process_node(&self) -> &Self::Process;

    /// `FrameNode::child_frame_nodes()`, in order.
    fn child_frame_nodes(&self) -> Vec<&Self>;

    /// `FrameNode::GetFrameTreeNodeId()`.
    fn frame_tree_node_id(&self) -> FrameTreeNodeId;

    /// `FrameNode::IsActive()`.
    fn is_active(&self) -> bool;
}

/// The calls that the graph operations make on a process node.
pub trait ProcessNode {
    /// The frames that the process hosts.
    type Frame: FrameNode<Process = Self>;

    /// `ProcessNode::frame_nodes()`.
    fn frame_nodes(&self) -> Vec<&Self::Frame>;
}

/// The calls that the graph operations make on a worker node.
pub trait WorkerNode {
    /// The frames that are clients of the worker.
    type Frame: FrameNode;

    /// `WorkerNode::client_frames()`.
    fn client_frames(&self) -> Vec<&Self::Frame>;

    /// `WorkerNode::client_workers()`.
    fn client_workers(&self) -> Vec<&Self>;
}

/// `performance_manager::GraphOperations`: queries and traversals on a graph.
///
/// Each static function of the C++ struct is a default method without a
/// receiver. The node types of the graph are the associated types.
pub trait GraphOperations {
    /// The page node type.
    type Page: PageNode<Frame = Self::Frame>;
    /// The process node type.
    type Process: ProcessNode<Frame = Self::Frame>;
    /// The frame node type.
    type Frame: FrameNode<Page = Self::Page, Process = Self::Process>;
    /// The worker node type.
    type Worker: WorkerNode<Frame = Self::Frame>;

    /// Returns the pages that are associated with `process`: the pages of its
    /// frames.
    fn get_associated_page_nodes<'a>(process: &'a Self::Process) -> Vec<&'a Self::Page>
    where
        Self::Frame: 'a,
        Self::Page: 'a,
        Self::Process: 'a,
    {
        let mut pages: Vec<&Self::Page> = Vec::new();
        for frame in process.frame_nodes() {
            push_unique(&mut pages, frame.page_node());
        }
        pages
    }

    /// Returns the processes that are associated with `page`: the processes of
    /// its frames.
    fn get_associated_process_nodes<'a>(page: &'a Self::Page) -> Vec<&'a Self::Process>
    where
        Self::Frame: 'a,
        Self::Page: 'a,
        Self::Process: 'a,
    {
        let mut processes: Vec<&Self::Process> = Vec::new();
        visit_frame_tree_pre_order::<Self>(page, &mut |frame| {
            push_unique(&mut processes, frame.process_node());
            true
        });
        processes
    }

    /// Returns the frames of `page` in level order: the main frames first,
    /// then the children of the main frames, and so on down to the leaves.
    fn get_frame_nodes<'a>(page: &'a Self::Page) -> Vec<&'a Self::Frame>
    where
        Self::Page: 'a,
        Self::Frame: 'a,
    {
        let mut frames: Vec<&Self::Frame> = page.main_frame_nodes();
        let mut i = 0;
        while i < frames.len() {
            let children = frames[i].child_frame_nodes();
            frames.extend(children);
            i += 1;
        }
        frames
    }

    /// Visits the frames of `page` in pre-order. Stops at the first visitor
    /// call that returns false, and returns false then.
    fn visit_frame_tree_pre_order<'a>(
        page: &'a Self::Page,
        visitor: &mut dyn FnMut(&'a Self::Frame) -> bool,
    ) -> bool {
        visit_frame_tree_pre_order::<Self>(page, visitor)
    }

    /// Visits the frames of `page` in post-order. Stops at the first visitor
    /// call that returns false, and returns false then.
    fn visit_frame_tree_post_order<'a>(
        page: &'a Self::Page,
        visitor: &mut dyn FnMut(&'a Self::Frame) -> bool,
    ) -> bool {
        for main_frame in page.main_frame_nodes() {
            if !visit_frame_and_children_post_order::<Self>(main_frame, visitor) {
                return false;
            }
        }
        true
    }

    /// Returns true if `frame` is in the frame tree of `page`.
    fn has_frame(page: &Self::Page, frame: &Self::Frame) -> bool {
        let mut has_frame = false;
        visit_frame_tree_pre_order::<Self>(page, &mut |f| {
            if ptr::eq(f, frame) {
                has_frame = true;
                return false;
            }
            true
        });
        has_frame
    }

    /// Returns the active frame of `page` with `frame_tree_node_id`, or `None`
    /// if there is none. A frame that is not active, such as a speculative
    /// frame, is not returned.
    ///
    /// # Panics
    ///
    /// Panics if `frame_tree_node_id` is the invalid ID, as the C++ `CHECK`
    /// does.
    fn get_active_frame_for_frame_tree_node_id(
        page: &Self::Page,
        frame_tree_node_id: FrameTreeNodeId,
    ) -> Option<&Self::Frame> {
        assert!(frame_tree_node_id.is_valid());
        let mut result: Option<&Self::Frame> = None;
        visit_frame_tree_pre_order::<Self>(page, &mut |frame| {
            if frame.frame_tree_node_id() == frame_tree_node_id && frame.is_active() {
                result = Some(frame);
                return false;
            }
            true
        });
        result
    }

    /// Visits, recursively, the frames and the workers that are clients of
    /// `worker`. The worker itself is not visited, and each client is visited
    /// once. Stops at the first visitor call that returns false, and returns
    /// false then.
    fn visit_all_worker_clients<'a>(
        worker: &'a Self::Worker,
        frame_visitor: &mut dyn FnMut(&'a Self::Frame) -> bool,
        worker_visitor: &mut dyn FnMut(&'a Self::Worker) -> bool,
    ) -> bool {
        let mut visited_frames: HashSet<*const Self::Frame> = HashSet::new();
        let mut visited_workers: HashSet<*const Self::Worker> = HashSet::new();
        // The worker itself is not visited.
        if !visit_worker_client_frames::<Self>(worker, frame_visitor, &mut visited_frames) {
            return false;
        }
        for client in worker.client_workers() {
            if !visit_worker_and_clients::<Self>(
                client,
                frame_visitor,
                worker_visitor,
                &mut visited_frames,
                &mut visited_workers,
            ) {
                return false;
            }
        }
        true
    }
}

/// Adds `item` to `items` unless an item with the same address is there.
fn push_unique<'a, T>(items: &mut Vec<&'a T>, item: &'a T) {
    if !items.iter().any(|existing| ptr::eq(*existing, item)) {
        items.push(item);
    }
}

/// `GraphImplOperations::VisitFrameAndChildrenPreOrder`.
fn visit_frame_and_children_pre_order<'a, G: GraphOperations + ?Sized>(
    frame: &'a G::Frame,
    visitor: &mut dyn FnMut(&'a G::Frame) -> bool,
) -> bool {
    if !visitor(frame) {
        return false;
    }
    for child in frame.child_frame_nodes() {
        if !visit_frame_and_children_pre_order::<G>(child, visitor) {
            return false;
        }
    }
    true
}

/// `GraphImplOperations::VisitFrameAndChildrenPostOrder`.
fn visit_frame_and_children_post_order<'a, G: GraphOperations + ?Sized>(
    frame: &'a G::Frame,
    visitor: &mut dyn FnMut(&'a G::Frame) -> bool,
) -> bool {
    for child in frame.child_frame_nodes() {
        if !visit_frame_and_children_post_order::<G>(child, visitor) {
            return false;
        }
    }
    visitor(frame)
}

/// `GraphImplOperations::VisitFrameTreePreOrder`.
fn visit_frame_tree_pre_order<'a, G: GraphOperations + ?Sized>(
    page: &'a G::Page,
    visitor: &mut dyn FnMut(&'a G::Frame) -> bool,
) -> bool {
    for main_frame in page.main_frame_nodes() {
        if !visit_frame_and_children_pre_order::<G>(main_frame, visitor) {
            return false;
        }
    }
    true
}

/// `GraphImplOperations::VisitWorkerClientFrames`: the client frames of
/// `worker` that are not in `visited_frames` yet.
fn visit_worker_client_frames<'a, G: GraphOperations + ?Sized>(
    worker: &'a G::Worker,
    frame_visitor: &mut dyn FnMut(&'a G::Frame) -> bool,
    visited_frames: &mut HashSet<*const G::Frame>,
) -> bool {
    for frame in worker.client_frames() {
        if !visited_frames.insert(ptr::from_ref(frame)) {
            continue;
        }
        if !frame_visitor(frame) {
            return false;
        }
    }
    true
}

/// `GraphImplOperations::VisitWorkerAndClients`.
fn visit_worker_and_clients<'a, G: GraphOperations + ?Sized>(
    worker: &'a G::Worker,
    frame_visitor: &mut dyn FnMut(&'a G::Frame) -> bool,
    worker_visitor: &mut dyn FnMut(&'a G::Worker) -> bool,
    visited_frames: &mut HashSet<*const G::Frame>,
    visited_workers: &mut HashSet<*const G::Worker>,
) -> bool {
    if !visited_workers.insert(ptr::from_ref(worker)) {
        return true;
    }
    if !worker_visitor(worker) {
        return false;
    }
    if !visit_worker_client_frames::<G>(worker, frame_visitor, visited_frames) {
        return false;
    }
    for client in worker.client_workers() {
        if !visit_worker_and_clients::<G>(
            client,
            frame_visitor,
            worker_visitor,
            visited_frames,
            visited_workers,
        ) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use std::cell::OnceCell;

    use super::*;

    // A small graph for the tests. Nodes live for the whole test, and the
    // links that point back to earlier nodes are set after the nodes exist.

    struct FakePage {
        main_frames: OnceCell<Vec<&'static FakeFrame>>,
    }

    struct FakeProcess {
        frames: OnceCell<Vec<&'static FakeFrame>>,
    }

    struct FakeFrame {
        tree_id: FrameTreeNodeId,
        active: bool,
        page: &'static FakePage,
        process: &'static FakeProcess,
        children: OnceCell<Vec<&'static FakeFrame>>,
    }

    struct FakeWorker {
        frames: OnceCell<Vec<&'static FakeFrame>>,
        workers: OnceCell<Vec<&'static FakeWorker>>,
    }

    struct FakeGraph;

    impl GraphOperations for FakeGraph {
        type Page = FakePage;
        type Process = FakeProcess;
        type Frame = FakeFrame;
        type Worker = FakeWorker;
    }

    impl PageNode for FakePage {
        type Frame = FakeFrame;

        fn main_frame_nodes(&self) -> Vec<&FakeFrame> {
            self.main_frames.get().cloned().unwrap_or_default()
        }
    }

    impl ProcessNode for FakeProcess {
        type Frame = FakeFrame;

        fn frame_nodes(&self) -> Vec<&FakeFrame> {
            self.frames.get().cloned().unwrap_or_default()
        }
    }

    impl FrameNode for FakeFrame {
        type Page = FakePage;
        type Process = FakeProcess;

        fn page_node(&self) -> &FakePage {
            self.page
        }

        fn process_node(&self) -> &FakeProcess {
            self.process
        }

        fn child_frame_nodes(&self) -> Vec<&FakeFrame> {
            self.children.get().cloned().unwrap_or_default()
        }

        fn frame_tree_node_id(&self) -> FrameTreeNodeId {
            self.tree_id
        }

        fn is_active(&self) -> bool {
            self.active
        }
    }

    impl WorkerNode for FakeWorker {
        type Frame = FakeFrame;

        fn client_frames(&self) -> Vec<&FakeFrame> {
            self.frames.get().cloned().unwrap_or_default()
        }

        fn client_workers(&self) -> Vec<&FakeWorker> {
            self.workers.get().cloned().unwrap_or_default()
        }
    }

    fn leak<T>(value: T) -> &'static T {
        Box::leak(Box::new(value))
    }

    fn page() -> &'static FakePage {
        leak(FakePage {
            main_frames: OnceCell::new(),
        })
    }

    fn process() -> &'static FakeProcess {
        leak(FakeProcess {
            frames: OnceCell::new(),
        })
    }

    fn frame(
        id: i32,
        active: bool,
        page: &'static FakePage,
        process: &'static FakeProcess,
    ) -> &'static FakeFrame {
        leak(FakeFrame {
            tree_id: FrameTreeNodeId::from_unsafe_value(id),
            active,
            page,
            process,
            children: OnceCell::new(),
        })
    }

    fn worker() -> &'static FakeWorker {
        leak(FakeWorker {
            frames: OnceCell::new(),
            workers: OnceCell::new(),
        })
    }

    // Page P on processes X and Y:
    //   M (id 1, X)
    //     A (id 2, Y)
    //       A1 (id 4, X)
    //     B (id 3, X)
    //   S (id 5, Y, speculative: not active)
    // Page Q on process Y has one frame Q1 (id 6).
    struct Tree {
        page: &'static FakePage,
        process_x: &'static FakeProcess,
        process_y: &'static FakeProcess,
        a: &'static FakeFrame,
        a1: &'static FakeFrame,
        b: &'static FakeFrame,
        q1: &'static FakeFrame,
    }

    fn tree() -> Tree {
        let page = page();
        let q_page = other_page();
        let process_x = process();
        let process_y = process();
        let m = frame(1, true, page, process_x);
        let a = frame(2, true, page, process_y);
        let a1 = frame(4, true, page, process_x);
        let b = frame(3, true, page, process_x);
        let s = frame(5, false, page, process_y);
        let q1 = frame(6, true, q_page, process_y);
        m.children.set(vec![a, b]).ok();
        a.children.set(vec![a1]).ok();
        page.main_frames.set(vec![m, s]).ok();
        process_x.frames.set(vec![m, a1, b]).ok();
        process_y.frames.set(vec![a, s, q1]).ok();
        Tree {
            page,
            process_x,
            process_y,
            a,
            a1,
            b,
            q1,
        }
    }

    fn other_page() -> &'static FakePage {
        let other = page();
        other.main_frames.set(Vec::new()).ok();
        other
    }

    fn collect_pre(page: &'static FakePage) -> Vec<i32> {
        let mut ids = Vec::new();
        FakeGraph::visit_frame_tree_pre_order(page, &mut |f| {
            ids.push(f.tree_id.get_unsafe_value());
            true
        });
        ids
    }

    #[test]
    fn pre_and_post_order_visit_the_frame_tree() {
        let t = tree();
        assert_eq!(collect_pre(t.page), vec![1, 2, 4, 3, 5]);
        let mut post = Vec::new();
        assert!(FakeGraph::visit_frame_tree_post_order(t.page, &mut |f| {
            post.push(f.tree_id.get_unsafe_value());
            true
        }));
        assert_eq!(post, vec![4, 2, 3, 1, 5]);
    }

    #[test]
    fn visitor_that_returns_false_stops_the_walk() {
        let t = tree();
        let mut seen = Vec::new();
        let finished = FakeGraph::visit_frame_tree_pre_order(t.page, &mut |f| {
            seen.push(f.tree_id.get_unsafe_value());
            f.tree_id.get_unsafe_value() != 2
        });
        assert!(!finished);
        assert_eq!(seen, vec![1, 2]);
    }

    #[test]
    fn frame_nodes_are_in_level_order() {
        let t = tree();
        let ids: Vec<i32> = FakeGraph::get_frame_nodes(t.page)
            .iter()
            .map(|f| f.tree_id.get_unsafe_value())
            .collect();
        assert_eq!(ids, vec![1, 5, 2, 3, 4]);
    }

    #[test]
    fn has_frame_finds_frames_of_the_page_only() {
        let t = tree();
        assert!(FakeGraph::has_frame(t.page, t.a1));
        assert!(!FakeGraph::has_frame(t.page, t.q1));
    }

    #[test]
    fn associated_nodes_are_found_from_either_side() {
        let t = tree();
        let processes = FakeGraph::get_associated_process_nodes(t.page);
        assert_eq!(processes.len(), 2);
        assert!(processes.iter().any(|p| ptr::eq(*p, t.process_x)));
        assert!(processes.iter().any(|p| ptr::eq(*p, t.process_y)));

        let pages = FakeGraph::get_associated_page_nodes(t.process_y);
        assert_eq!(pages.len(), 2);
        assert!(pages.iter().any(|p| ptr::eq(*p, t.page)));
        assert_eq!(FakeGraph::get_associated_page_nodes(t.process_x).len(), 1);
    }

    #[test]
    fn active_frame_skips_inactive_frames() {
        let t = tree();
        let id = |n| FrameTreeNodeId::from_unsafe_value(n);
        let found = FakeGraph::get_active_frame_for_frame_tree_node_id(t.page, id(2));
        assert!(found.is_some_and(|f| ptr::eq(f, t.a)));
        assert!(FakeGraph::get_active_frame_for_frame_tree_node_id(t.page, id(5)).is_none());
        assert!(FakeGraph::get_active_frame_for_frame_tree_node_id(t.page, id(6)).is_none());
    }

    #[test]
    fn worker_clients_are_visited_once_each() {
        let t = tree();
        let w1 = worker();
        let w2 = worker();
        w1.frames.set(vec![t.a1]).ok();
        w1.workers.set(vec![w2]).ok();
        w2.frames.set(vec![t.a1, t.b]).ok();
        // A cycle back to w1: w1 is a client of w2, and is visited once.
        w2.workers.set(vec![w1]).ok();

        let mut frames = Vec::new();
        let mut workers = Vec::new();
        let finished = FakeGraph::visit_all_worker_clients(
            w1,
            &mut |f| {
                frames.push(f.tree_id.get_unsafe_value());
                true
            },
            &mut |w| {
                workers.push(ptr::from_ref(w));
                true
            },
        );
        assert!(finished);
        assert_eq!(frames, vec![4, 3]);
        assert_eq!(workers, vec![ptr::from_ref(w2), ptr::from_ref(w1)]);
    }
}
