// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `components/browser_apis/bookmarks/bookmarks_api.mojom` that
//! the bookmark translator uses, as plain Rust data.
//!
//! The C++ code uses the generated `bookmarks_api::mojom` classes. No crate has
//! them, so they are written here with the same fields. The mojom file has no
//! logic, so there is nothing else to port.

use components_bookmarks_s2::base_uuid::Uuid;
use url_s2::gurl::GURL;

/// `bookmarks_api.mojom.PermanentFolderType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PermanentFolderType {
    #[default]
    Unknown,
    BookmarkBar,
    Other,
    Mobile,
    Managed,
}

/// `bookmarks_api.mojom.LegacyFields`: the model ID, kept for older clients.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyFields {
    /// `int64? id`.
    pub id: Option<i64>,
}

impl LegacyFields {
    /// `LegacyFields::New(id)`.
    pub fn new(id: i64) -> Self {
        Self { id: Some(id) }
    }
}

/// `bookmarks_api.mojom.Url`: a bookmark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    /// `mojo_base.mojom.Uuid? id`.
    pub id: Option<Uuid>,
    /// `LegacyFields? legacy`.
    pub legacy: Option<LegacyFields>,
    /// `string title`. UTF-8, as the mojom string.
    pub title: String,
    /// `url.mojom.Url url`.
    pub url: GURL,
    /// `url.mojom.Url? favicon_url`.
    pub favicon_url: Option<GURL>,
    /// `bool is_synced`.
    pub is_synced: bool,
}

/// `bookmarks_api.mojom.Folder`: a folder and its children.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// `mojo_base.mojom.Uuid? id`.
    pub id: Option<Uuid>,
    /// `LegacyFields? legacy`.
    pub legacy: Option<LegacyFields>,
    /// `string title`.
    pub title: String,
    /// `array<BookmarkNode> children`.
    pub children: Vec<BookmarkNode>,
    /// `PermanentFolderType? permanent_folder_type`.
    pub permanent_folder_type: Option<PermanentFolderType>,
    /// `bool is_synced`.
    pub is_synced: bool,
}

/// `bookmarks_api.mojom.RootNode`: the root, with its top-level folders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootNode {
    /// `mojo_base.mojom.Uuid id`.
    pub id: Uuid,
    /// `array<Folder> children`.
    pub children: Vec<Folder>,
}

/// `bookmarks_api.mojom.BookmarkNode`: a union of a `Url` and a `Folder`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BookmarkNode {
    Url(Box<Url>),
    Folder(Box<Folder>),
}

/// `bookmarks_api.mojom.BookmarkNodeCreated`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkNodeCreated {
    /// `mojo_base.mojom.Uuid parent_id`.
    pub parent_id: Uuid,
    /// `int32 index`.
    pub index: i32,
    /// `BookmarkNode node`.
    pub node: BookmarkNode,
}

/// `bookmarks_api.mojom.BookmarkNodeRemoved`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookmarkNodeRemoved {
    /// `mojo_base.mojom.Uuid id`.
    pub id: Uuid,
}

/// `bookmarks_api.mojom.BookmarkNodeMoved`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookmarkNodeMoved {
    /// `mojo_base.mojom.Uuid old_parent_id`.
    pub old_parent_id: Uuid,
    /// `int32 old_index`.
    pub old_index: i32,
    /// `mojo_base.mojom.Uuid new_parent_id`.
    pub new_parent_id: Uuid,
    /// `int32 new_index`.
    pub new_index: i32,
}

/// `bookmarks_api.mojom.BookmarkNodeChanged`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkNodeChanged {
    /// `BookmarkNode node`.
    pub node: BookmarkNode,
}

/// `bookmarks_api.mojom.BookmarksEvent`: a union of the four events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BookmarksEvent {
    Added(BookmarkNodeCreated),
    Removed(BookmarkNodeRemoved),
    Moved(BookmarkNodeMoved),
    Changed(BookmarkNodeChanged),
}
