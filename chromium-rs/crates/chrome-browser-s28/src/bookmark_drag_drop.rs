// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/bookmarks/bookmark_drag_drop.h` and `.cc`.
//!
//! `DragBookmarks()` and `DragBookmarksForTest()` are declared in the header,
//! but defined in `chrome/browser/ui/views/bookmarks/bookmark_drag_drop_views.cc`,
//! which is in another slice, so they are not ported here.
//!
//! The nodes, web contents, drag data and drag source are types of other
//! crates, so they are type parameters here.

use ui_gfx_s1::geometry::Point;

/// `chrome::DoBookmarkDragCallback`: the callback that starts a system drag
/// from the gathered bookmark drag data. It is used in testing. The arguments
/// are the drag data, the native view, the drag source, the start point and the
/// operation.
pub type DoBookmarkDragCallback<DragData, NativeView, DragEventSource> =
    Box<dyn FnOnce(Box<DragData>, NativeView, DragEventSource, Point, i32)>;

/// `chrome::BookmarkDragParams`.
#[derive(Clone, Debug, PartialEq)]
pub struct BookmarkDragParams<Node, WebContents, DragEventSource> {
    /// The bookmark nodes to be dragged.
    pub nodes: Vec<Node>,
    /// The index of the main dragged node.
    pub drag_node_index: i32,
    /// The web contents that initiated the drag, if any.
    pub web_contents: Option<WebContents>,
    /// The source of the drag.
    pub source: DragEventSource,
    /// The point the drag started.
    pub start_point: Point,
}

impl<Node, WebContents, DragEventSource> BookmarkDragParams<Node, WebContents, DragEventSource> {
    /// `BookmarkDragParams(nodes, drag_node_index, web_contents, source,
    /// start_point)`.
    pub fn new(
        nodes: Vec<Node>,
        drag_node_index: i32,
        web_contents: Option<WebContents>,
        source: DragEventSource,
        start_point: Point,
    ) -> Self {
        Self {
            nodes,
            drag_node_index,
            web_contents,
            source,
            start_point,
        }
    }
}

/// `chrome::BookmarkReorderDropTarget`. The values are recorded in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkReorderDropTarget {
    BookmarkBarView = 0,
    BookmarkManagerApi = 1,
    BookmarkMenu = 2,
    BookmarkSidePanel = 3,
}

impl BookmarkReorderDropTarget {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: BookmarkReorderDropTarget = BookmarkReorderDropTarget::BookmarkSidePanel;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorder_drop_target_values() {
        assert_eq!(BookmarkReorderDropTarget::BookmarkBarView as i32, 0);
        assert_eq!(BookmarkReorderDropTarget::BookmarkManagerApi as i32, 1);
        assert_eq!(BookmarkReorderDropTarget::BookmarkMenu as i32, 2);
        assert_eq!(BookmarkReorderDropTarget::BookmarkSidePanel as i32, 3);
        assert_eq!(
            BookmarkReorderDropTarget::MAX_VALUE,
            BookmarkReorderDropTarget::BookmarkSidePanel
        );
    }

    #[test]
    fn params_keep_their_fields() {
        let params =
            BookmarkDragParams::new(vec![1u32, 2, 3], 1, Some("web"), "mouse", Point::default());
        assert_eq!(params.nodes, vec![1, 2, 3]);
        assert_eq!(params.drag_node_index, 1);
        assert_eq!(params.web_contents, Some("web"));
        assert_eq!(params.source, "mouse");
        assert_eq!(params.start_point, Point::default());
    }
}
