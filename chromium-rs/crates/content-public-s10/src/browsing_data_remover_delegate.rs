// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browsing_data_remover_delegate.h`.

use std::rc::Rc;

use chromium_base::time::Time;
use content_public_s9::browsing_data_filter_builder::BrowsingDataFilterBuilder;
use sql_s1::special_storage_policy::SpecialStoragePolicy;
use url_s3::origin::Origin;

/// `BrowsingDataRemoverDelegate::EmbedderOriginTypeMatcher`: whether `origin`
/// matches `origin_type_mask` given the special storage policy, which may be
/// absent. A `RepeatingCallback` is an `Rc<dyn Fn>` here.
pub type EmbedderOriginTypeMatcher =
    Rc<dyn Fn(u64, &Origin, Option<&dyn SpecialStoragePolicy>) -> bool>;

/// `content::BrowsingDataRemoverDelegate`: the embedder's part of browsing data
/// removal.
pub trait BrowsingDataRemoverDelegate {
    /// The filter builder that `remove_embedder_data` gets. In C++ it is a
    /// `BrowsingDataFilterBuilder*`.
    type FilterBuilder: BrowsingDataFilterBuilder + ?Sized;

    /// Returns a matcher of the embedder's origin types. It is called with a mask
    /// that holds only embedder-defined origin types, and must handle all of them.
    /// It must be usable on the UI and IO threads.
    fn get_origin_type_matcher(&self) -> EmbedderOriginTypeMatcher;

    /// Whether the embedder allows the removal of download history.
    fn may_remove_download_history(&self) -> bool;

    /// Removes embedder-specific data. Once done, calls `callback` with the data
    /// types for which the deletion failed, which is always a subset of
    /// `remove_mask`.
    fn remove_embedder_data(
        &self,
        delete_begin: Time,
        delete_end: Time,
        remove_mask: u64,
        filter_builder: &mut Self::FilterBuilder,
        origin_type_mask: u64,
        callback: Box<dyn FnOnce(u64)>,
    );

    /// Called when the `BrowsingDataRemover` starts a task.
    fn on_start_removing(&self) {}

    /// Called when the `BrowsingDataRemover` has run all the tasks in its queue.
    fn on_done_removing(&self) {}
}
