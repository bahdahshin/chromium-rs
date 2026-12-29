// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PrefFilter`, from `components/prefs/pref_filter.h`.

use crate::Dict;
use std::any::Any;

/// Called with the preferences after `FilterOnLoad` has changed them, and
/// with whether a write should be scheduled because they changed.
pub type PostFilterOnLoadCallback = Box<dyn FnOnce(Dict, bool)>;

/// `PrefFilter::OnWriteCallbackPair`: a pre-write callback and a post-write
/// callback. Either may be absent.
pub type OnWriteCallbackPair = (Option<Box<dyn FnOnce()>>, Option<Box<dyn FnOnce(bool)>>);

/// Changes preference data as it is read and written.
pub trait PrefFilter {
    /// Takes the contents read from disk before the store uses them, and
    /// hands them back through `post_filter_on_load_callback`, possibly
    /// changed. The hand-back may be asynchronous.
    fn filter_on_load(
        &mut self,
        post_filter_on_load_callback: PostFilterOnLoadCallback,
        pref_store_contents: Dict,
    );

    /// Called when a store value changes, before observers are notified.
    fn filter_update(&mut self, path: &str);

    /// Called before the store serializes `pref_store_contents`. Changes to
    /// the contents are persisted and also kept in memory. The returned
    /// callbacks run around the next write.
    fn filter_serialize_data(&mut self, pref_store_contents: &mut Dict) -> OnWriteCallbackPair;

    /// Cleans preference data that may have been saved outside the store.
    fn on_store_deletion_from_disk(&mut self);

    /// Gives the filter the `PrefService` it works for, or `None` to detach
    /// it. The service is passed as `&dyn Any`, see [`crate::pref_observer`].
    fn set_pref_service(&mut self, pref_service: Option<&dyn Any>);
}
