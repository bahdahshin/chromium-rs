// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/titled_url_node_sorter.h`.

use components_bookmarks_s1::titled_url_node::TitledUrlNode;

/// `bookmarks::TitledUrlNodes`: the nodes in the order they are sorted.
pub type TitledUrlNodes<'a> = Vec<&'a dyn TitledUrlNode>;

/// `bookmarks::TitledUrlNodeSet`. The C++ `flat_set` is ordered by the node
/// addresses and holds no duplicates. Here it is a slice that the caller
/// keeps in that form.
pub type TitledUrlNodeSet<'a> = Vec<&'a dyn TitledUrlNode>;

/// `bookmarks::TitledUrlNodeSorter`.
pub trait TitledUrlNodeSorter {
    /// `SortMatches`. The sorted nodes are written to `sorted_nodes`, which
    /// the caller passes empty.
    fn sort_matches<'a>(
        &self,
        matches: &TitledUrlNodeSet<'a>,
        sorted_nodes: &mut TitledUrlNodes<'a>,
    );
}
