// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_apis/ui_controllers/bookmark_bar/adapters/action_adapter.h`.
//!
//! [`ActionAdapter`] is the interface through which the bookmark bar carries
//! out its actions in the embedder. The C++ class is pure virtual, so it is a
//! trait.

use std::rc::Rc;

use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
use components_bookmarks_s2::bookmark_node::BookmarkNode;
use ui_gfx_s1::geometry::point::Point;

/// `ui::mojom::MenuSourceType` (`ui/base/mojom/menu_source_type.mojom`). No
/// crate has the generated enum, so its values are written here in the order
/// of the mojom file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuSourceType {
    #[default]
    None,
    Mouse,
    Keyboard,
    Touch,
    TouchEditMenu,
    LongPress,
    LongTap,
    TouchHandle,
    Stylus,
    AdjustSelection,
    AdjustSelectionReset,
}

/// `bookmark_bar_api::ActionAdapter`: carries out bookmark bar actions in the
/// embedder.
pub trait ActionAdapter {
    /// `OpenAppsPage(disposition)`: opens the apps page.
    fn open_apps_page(&mut self, disposition: WindowOpenDisposition);

    /// `OpenBookmark(node, disposition)`: opens the given bookmark.
    fn open_bookmark(&mut self, node: &BookmarkNode, disposition: WindowOpenDisposition);

    /// `RecordFolderOpened()`: records that a folder menu was opened.
    fn record_folder_opened(&mut self);

    /// `OpenFolderNodes(nodes, disposition)`: opens all the given bookmarks.
    fn open_folder_nodes(&mut self, nodes: &[Rc<BookmarkNode>], disposition: WindowOpenDisposition);

    /// `CanPasteFromClipboard(selection, callback)`: asynchronously checks
    /// whether bookmarks can be pasted into the folder that a context menu for
    /// `selection` would paste into. `selection` must not be empty.
    fn can_paste_from_clipboard(
        &mut self,
        selection: &[Rc<BookmarkNode>],
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `ShowContextMenu(selection, point, source_type, can_paste, on_close)`:
    /// shows the context menu at the screen point. `on_close` runs when the
    /// menu closes.
    fn show_context_menu(
        &mut self,
        selection: &[Rc<BookmarkNode>],
        point: Point,
        source_type: MenuSourceType,
        can_paste: bool,
        on_close: Box<dyn FnOnce()>,
    );
}
