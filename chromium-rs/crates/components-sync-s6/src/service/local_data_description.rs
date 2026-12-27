// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The data types of `components/sync/service/local_data_description.h` that
//! the sync service names: [`LocalDataItemModel`], its `DataId` and `Icon`, and
//! [`LocalDataDescription`].
//!
//! No crate has the header. Only the plain data is here. The constructor from
//! a list of URLs and `GetDomainsDisplayText` are in the `.cc` file, which is
//! not in this slice, so they are not ported.

use components_sync_base_2::DataType;
use url_s2::gurl::GURL;

/// `LocalDataItemModel::DataId`: a bookmark id, a URL, a string, or the tuple
/// of a bookmark item. The UTF-16 strings of the tuple are kept as code units,
/// since the C++ `std::u16string` may hold any of them.
#[derive(Clone, Debug, PartialEq)]
pub enum DataId {
    /// `bookmarks::BookmarkNode::id()`.
    BookmarkNodeId(i64),
    Url(GURL),
    Text(String),
    /// The tuple of the C++ variant: the guid, the URL, and three UTF-16
    /// strings.
    Bookmark(String, GURL, Vec<u16>, Vec<u16>, Vec<u16>),
}

/// `LocalDataItemModel::NoIcon`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoIcon;

/// `LocalDataItemModel::FolderIcon`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderIcon;

/// `LocalDataItemModel::Icon`: a `std::variant` of `NoIcon`, `PageUrlIcon`
/// (which is a `GURL`) and `FolderIcon`.
#[derive(Clone, Debug, PartialEq)]
pub enum Icon {
    NoIcon(NoIcon),
    PageUrlIcon(GURL),
    FolderIcon(FolderIcon),
}

impl Default for Icon {
    fn default() -> Self {
        Self::NoIcon(NoIcon)
    }
}

/// `syncer::LocalDataItemModel`.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalDataItemModel {
    pub id: DataId,
    pub icon: Icon,
    pub title: String,
    pub subtitle: String,
}

/// `syncer::LocalDataDescription`: what the local data of one type is.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalDataDescription {
    pub data_type: DataType,
    pub local_data_models: Vec<LocalDataItemModel>,
    pub item_count: usize,
    pub domains: Vec<String>,
    pub domain_count: usize,
}

impl Default for LocalDataDescription {
    fn default() -> Self {
        Self {
            data_type: DataType::Unspecified,
            local_data_models: Vec::new(),
            item_count: 0,
            domains: Vec::new(),
            domain_count: 0,
        }
    }
}
