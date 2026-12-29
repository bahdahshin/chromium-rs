// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/url_index.h` and `url_index.cc`.
//!
//! `UrlIndex` keeps the URL bookmarks in a sorted list, ordered by URL. Two
//! bookmarks with the same URL keep the order in which they were added, as in
//! the C++ `std::multiset`. The C++ `base::Lock` is not ported: this index is
//! used on one thread only, so the list is in a `RefCell`.
//!
//! The URLs are compared by their spec bytes, as `GURL::operator<` does. Each
//! entry keeps the spec that its node had when it was indexed, and the list is
//! searched by those specs. `UrlIndex::set_url` moves a node in the index. A
//! change of the node's URL made with `BookmarkNode::set_url` alone leaves the
//! index out of date.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{Clock, Time};
use components_bookmarks_s1::url_and_title::UrlAndTitle;
use components_bookmarks_s1::url_load_stats::UrlLoadStats;
use url_s2::gurl::GURL;

use crate::bookmark_node::BookmarkNode;
use crate::history_bookmark_model::HistoryBookmarkModel;

/// The set of URLs that `RemoveChildAt` reports, ordered by spec, as
/// `std::set<GURL>` is ordered by `GURL::operator<`.
pub type RemovedUrls = BTreeMap<Vec<u8>, GURL>;

/// One URL bookmark in the index.
struct Entry {
    /// The spec of the URL, as it was when the node was inserted.
    key: Vec<u8>,
    node: Rc<BookmarkNode>,
}

/// `UrlIndex`.
pub struct UrlIndex {
    root: Rc<BookmarkNode>,
    /// The URL bookmarks, ordered by `key`. Equal keys keep insertion order.
    nodes_ordered_by_url: RefCell<Vec<Entry>>,
}

/// Returns the first position whose key is not less than `key`.
fn lower_bound(entries: &[Entry], key: &[u8]) -> usize {
    entries.partition_point(|entry| entry.key.as_slice() < key)
}

/// Returns the first position whose key is greater than `key`.
fn upper_bound(entries: &[Entry], key: &[u8]) -> usize {
    entries.partition_point(|entry| entry.key.as_slice() <= key)
}

/// Adds the time since `then` to `days`, as the C++ `int` arithmetic does on a
/// `size_t` (the value wraps when it is negative).
fn add_days(days: &mut usize, delta: i64) {
    *days = days.wrapping_add(delta as usize);
}

/// `max(0, days)` as a `usize`.
fn non_negative_days(delta: chromium_base::time::TimeDelta) -> usize {
    usize::try_from(delta.in_days().max(0)).unwrap_or(usize::MAX)
}

fn add_time_stats_for_bookmark(node: &BookmarkNode, now: Time, stats: &mut UrlLoadStats) {
    add_days(
        &mut stats.avg_num_days_since_added,
        (now - node.date_added()).in_days(),
    );

    // It's possible that date_last_used hasn't been populated for this node.
    if node.date_last_used() != Time::default() {
        stats.used_url_bookmark_count += 1;
        let mru_days = non_negative_days(now - node.date_last_used());
        stats.most_recently_used_bookmark_days =
            mru_days.min(stats.most_recently_used_bookmark_days);
        stats.per_bookmark_num_days_since_used.push(mru_days);
    } else if node.is_url() {
        let mra_days = non_negative_days(now - node.date_added());
        stats.per_bookmark_num_days_since_used.push(mra_days);
    }

    let saved_days = non_negative_days(now - node.date_added());
    stats.most_recently_saved_bookmark_days =
        saved_days.min(stats.most_recently_saved_bookmark_days);

    // A URL bookmark has a parent. A node without one leaves the folder
    // statistic unchanged, and a debug build asserts.
    if let Some(parent) = node.parent() {
        let folder_days = non_negative_days(now - parent.date_added());
        stats.most_recently_saved_folder_days =
            folder_days.min(stats.most_recently_saved_folder_days);
    } else {
        debug_assert!(false, "URL bookmark without a parent");
    }
}

impl UrlIndex {
    /// `UrlIndex(root)`: indexes the tree under `root`. The index keeps the
    /// root.
    pub fn new(root: Rc<BookmarkNode>) -> Self {
        let index = Self {
            root: Rc::clone(&root),
            nodes_ordered_by_url: RefCell::new(Vec::new()),
        };
        index.add_impl(&root);
        index
    }

    /// `root()`.
    pub fn root(&self) -> Rc<BookmarkNode> {
        Rc::clone(&self.root)
    }

    /// `Add(parent, index, node)`: adds `node` to `parent` at `index`, and
    /// indexes it and its descendants.
    pub fn add(&self, parent: &Rc<BookmarkNode>, index: usize, node: Rc<BookmarkNode>) {
        let added = parent.add_at(node, index);
        self.add_impl(&added);
    }

    /// `RemoveChildAt(parent, index, removed_urls)`: unindexes the child at
    /// `index` and its descendants, removes it from `parent`, and returns it.
    /// The URLs that are no longer bookmarked are added to `removed_urls`, if
    /// it is given. Items already in that set are not removed.
    ///
    /// # Panics
    ///
    /// If `index` is not less than the number of children (CHECK).
    pub fn remove_child_at(
        &self,
        parent: &Rc<BookmarkNode>,
        index: usize,
        removed_urls: Option<&mut RemovedUrls>,
    ) -> Rc<BookmarkNode> {
        let child = {
            let children = parent.children();
            children.get(index).cloned()
        };
        let Some(child) = child else {
            panic!("RemoveChildAt: index out of range");
        };
        self.remove_impl(&child, removed_urls);
        parent.remove(index)
    }

    /// `SetUrl(node, url)`: changes the URL of `node`, and moves it in the
    /// index.
    pub fn set_url(&self, node: &Rc<BookmarkNode>, url: GURL) {
        self.remove_impl(node, None);
        node.set_url(url);
        self.add_impl(node);
    }

    /// `SetTitle(node, title)`.
    pub fn set_title(&self, node: &BookmarkNode, title: &[u16]) {
        node.set_title(title);
    }

    /// `GetNodesWithIconUrl(icon_url, nodes)`: appends the URL bookmarks whose
    /// favicon URL is `icon_url`.
    pub fn get_nodes_with_icon_url(&self, icon_url: &GURL, nodes: &mut Vec<Rc<BookmarkNode>>) {
        for entry in self.nodes_ordered_by_url.borrow().iter() {
            if entry
                .node
                .icon_url()
                .is_some_and(|url| url.spec() == icon_url.spec())
            {
                nodes.push(Rc::clone(&entry.node));
            }
        }
    }

    /// `GetNodesByUrl(url, nodes)`: appends the nodes with `url`.
    pub fn get_nodes_by_url(&self, url: &GURL, nodes: &mut Vec<Rc<BookmarkNode>>) {
        let entries = self.nodes_ordered_by_url.borrow();
        let key = url.spec();
        let start = lower_bound(&entries, key);
        let end = upper_bound(&entries, key);
        nodes.extend(entries[start..end].iter().map(|e| Rc::clone(&e.node)));
    }

    /// `HasBookmarks()`: true if there is at least one URL bookmark.
    pub fn has_bookmarks(&self) -> bool {
        !self.nodes_ordered_by_url.borrow().is_empty()
    }

    /// `ComputeStats()`, with the time taken from `clock`.
    pub fn compute_stats(&self, clock: &dyn Clock) -> UrlLoadStats {
        let now = clock.now();
        let entries = self.nodes_ordered_by_url.borrow();
        let mut stats = UrlLoadStats::default();
        if !entries.is_empty() {
            stats.total_url_bookmark_count = entries.len();
            for entry in entries.iter() {
                add_time_stats_for_bookmark(&entry.node, now, &mut stats);
            }
            stats.avg_num_days_since_added /= entries.len();
        }
        stats
    }

    /// `IsBookmarkedNoLock(url)`.
    fn is_bookmarked_no_lock(entries: &[Entry], key: &[u8]) -> bool {
        let position = lower_bound(entries, key);
        entries.get(position).is_some_and(|entry| entry.key == key)
    }

    /// `AddImpl(node)`: indexes `node` if it is a URL, and then its children.
    fn add_impl(&self, node: &Rc<BookmarkNode>) {
        if node.is_url() {
            let key = node.url().spec().to_vec();
            let mut entries = self.nodes_ordered_by_url.borrow_mut();
            let position = upper_bound(&entries, &key);
            entries.insert(
                position,
                Entry {
                    key,
                    node: Rc::clone(node),
                },
            );
        }
        let children: Vec<Rc<BookmarkNode>> = node.children().clone();
        for child in &children {
            self.add_impl(child);
        }
    }

    /// `RemoveImpl(node, removed_urls)`: unindexes `node` if it is a URL, and
    /// then its children, last first.
    ///
    /// # Panics
    ///
    /// If `node` is a URL that is not in the index (CHECK).
    fn remove_impl(&self, node: &Rc<BookmarkNode>, mut removed_urls: Option<&mut RemovedUrls>) {
        if node.is_url() {
            let key = node.url().spec().to_vec();
            {
                let mut entries = self.nodes_ordered_by_url.borrow_mut();
                // The first node with the URL, then the one being removed.
                let mut position = lower_bound(&entries, &key);
                while entries
                    .get(position)
                    .is_some_and(|entry| !Rc::ptr_eq(&entry.node, node))
                {
                    position += 1;
                }
                assert!(
                    position < entries.len(),
                    "RemoveImpl: the node is not in the index"
                );
                entries.remove(position);
            }
            if let Some(removed) = removed_urls.as_deref_mut() {
                let still_bookmarked =
                    Self::is_bookmarked_no_lock(&self.nodes_ordered_by_url.borrow(), &key);
                if !still_bookmarked {
                    removed.entry(key).or_insert_with(|| node.url());
                }
            }
        }
        let children: Vec<Rc<BookmarkNode>> = node.children().clone();
        for child in children.iter().rev() {
            self.remove_impl(child, removed_urls.as_deref_mut());
        }
    }
}

impl HistoryBookmarkModel for UrlIndex {
    fn is_bookmarked(&self, url: &GURL) -> bool {
        Self::is_bookmarked_no_lock(&self.nodes_ordered_by_url.borrow(), url.spec())
    }

    fn get_unique_urls(&self) -> Vec<UrlAndTitle> {
        let entries = self.nodes_ordered_by_url.borrow();
        let mut bookmarks = Vec::new();
        let mut last_url: Option<&[u8]> = None;
        for entry in entries.iter() {
            let url = entry.key.as_slice();
            // Only add unique URLs.
            if last_url.is_none_or(|last| last != url) {
                bookmarks.push(UrlAndTitle {
                    url: entry.node.url(),
                    title: entry.node.get_title(),
                });
            }
            last_url = Some(url);
        }
        bookmarks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base_uuid::Uuid;
    use chromium_base::time::{TestClock, TimeDelta};

    fn clock() -> TestClock {
        let clock = TestClock::default();
        clock.set_now(Time::from_time_t(1_700_000_000));
        clock
    }

    fn folder(id: i64, clock: &dyn Clock) -> Rc<BookmarkNode> {
        BookmarkNode::new(
            id,
            Uuid::generate_random_v4([id as u8; 16]),
            GURL::default(),
            clock,
        )
    }

    fn url_node(id: i64, spec: &str, clock: &dyn Clock) -> Rc<BookmarkNode> {
        BookmarkNode::new(
            id,
            Uuid::generate_random_v4([id as u8; 16]),
            url_parse_s1::gurl(spec),
            clock,
        )
    }

    #[test]
    fn indexes_urls_and_finds_them() {
        let clock = clock();
        let root = folder(0, &clock);
        let index = UrlIndex::new(Rc::clone(&root));
        assert!(!index.has_bookmarks());

        let f = folder(1, &clock);
        index.add(&root, 0, Rc::clone(&f));
        index.add(&f, 0, url_node(2, "https://a.com/", &clock));
        index.add(&root, 1, url_node(3, "https://b.com/", &clock));
        index.add(&root, 2, url_node(4, "https://a.com/", &clock));

        let a = url_parse_s1::gurl("https://a.com/");
        assert!(index.has_bookmarks());
        assert!(index.is_bookmarked(&a));
        assert!(!index.is_bookmarked(&url_parse_s1::gurl("https://c.com/")));

        let mut nodes = Vec::new();
        index.get_nodes_by_url(&a, &mut nodes);
        let ids: Vec<i64> = nodes.iter().map(|n| n.id()).collect();
        // Equal URLs keep the order in which they were added.
        assert_eq!(ids, vec![2, 4]);

        let unique = index.get_unique_urls();
        assert_eq!(unique.len(), 2);
        assert_eq!(unique[0].url.spec(), a.spec());
        assert_eq!(
            unique[1].url.spec(),
            url_parse_s1::gurl("https://b.com/").spec()
        );
    }

    #[test]
    fn remove_reports_urls_no_longer_bookmarked() {
        let clock = clock();
        let root = folder(0, &clock);
        let index = UrlIndex::new(Rc::clone(&root));
        index.add(&root, 0, url_node(1, "https://a.com/", &clock));
        index.add(&root, 1, url_node(2, "https://a.com/", &clock));
        index.add(&root, 2, url_node(3, "https://b.com/", &clock));

        let mut removed = RemovedUrls::new();
        let first = index.remove_child_at(&root, 0, Some(&mut removed));
        assert_eq!(first.id(), 1);
        assert!(removed.is_empty(), "a URL that is still bookmarked is kept");

        let second = index.remove_child_at(&root, 0, Some(&mut removed));
        assert_eq!(second.id(), 2);
        assert_eq!(removed.len(), 1);
        assert!(removed.contains_key(url_parse_s1::gurl("https://a.com/").spec()));
        assert!(!index.is_bookmarked(&url_parse_s1::gurl("https://a.com/")));
    }

    #[test]
    fn set_url_moves_the_node() {
        let clock = clock();
        let root = folder(0, &clock);
        let index = UrlIndex::new(Rc::clone(&root));
        let node = url_node(1, "https://a.com/", &clock);
        index.add(&root, 0, Rc::clone(&node));
        index.set_url(&node, url_parse_s1::gurl("https://z.com/"));
        assert!(!index.is_bookmarked(&url_parse_s1::gurl("https://a.com/")));
        assert!(index.is_bookmarked(&url_parse_s1::gurl("https://z.com/")));
    }

    #[test]
    fn stats_use_the_clock() {
        let clock = clock();
        let root = folder(0, &clock);
        let index = UrlIndex::new(Rc::clone(&root));
        index.add(&root, 0, url_node(1, "https://a.com/", &clock));
        clock.advance(TimeDelta::from_days(3));
        let stats = index.compute_stats(&clock);
        assert_eq!(stats.total_url_bookmark_count, 1);
        assert_eq!(stats.avg_num_days_since_added, 3);
        assert_eq!(stats.most_recently_saved_bookmark_days, 3);
        assert_eq!(stats.per_bookmark_num_days_since_used, vec![3]);
    }
}
