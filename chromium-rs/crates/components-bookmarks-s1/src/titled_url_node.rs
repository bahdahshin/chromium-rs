// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/titled_url_node.h`.

use url_s2::gurl::GURL;

/// `bookmarks::TitledUrlNode`: an object, such as a bookmark, that exposes a
/// title and a URL. Nodes can be added to a bookmark index to find quickly all
/// nodes that contain a word in their title or URL.
pub trait TitledUrlNode {
    /// Returns the title of the node. `std::u16string` is `&[u16]`.
    fn get_titled_url_node_title(&self) -> &[u16];

    /// Returns the URL of the node.
    fn get_titled_url_node_url(&self) -> &GURL;

    /// Returns the titles of the ancestors of this node, ordered from child to
    /// parent. The C++ comment mentions an `include_self` argument, but the
    /// declaration has no such argument, so this does not say whether the node's
    /// own title is included.
    fn get_titled_url_node_ancestor_titles(&self) -> Vec<&[u16]>;
}
