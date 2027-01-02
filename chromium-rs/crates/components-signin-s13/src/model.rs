// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `Model` and its `Client`, from
//! `components/download/internal/background_service/model.h`.
//!
//! This is the interface only. The store that implements it is in another
//! crate. The C++ `Entry*` results are copies here, since the entries are
//! changed by the model itself.

use components_download_s1::clients::DownloadClient;
use components_download_s1::entry::Entry;
use std::rc::Weak;

/// `Model::Client`: receives the results of the asynchronous calls of a
/// [`Model`].
pub trait ModelClient {
    /// Called in response to [`Model::initialize`]. If `success` is false,
    /// initialization of the model or of its store failed. Initialization is
    /// complete after this call. If `success` is true, the model can be used.
    fn on_model_ready(&self, success: bool);

    /// Called in response to [`Model::hard_recover`]. After this call there
    /// must be no entries in the model, even if `success` is false.
    fn on_model_hard_recover_complete(&self, success: bool);

    /// Called when adding an entry is complete. `success` tells whether the
    /// entry was persisted to the store.
    fn on_item_added(&self, success: bool, client: DownloadClient, guid: &str);

    /// Called when updating an entry is complete. `success` tells whether the
    /// update was persisted to the store.
    fn on_item_updated(&self, success: bool, client: DownloadClient, guid: &str);

    /// Called when removing an entry is complete. `success` tells whether the
    /// entry was removed from the store.
    fn on_item_removed(&self, success: bool, client: DownloadClient, guid: &str);
}

/// `Model::EntryList`.
pub type EntryList = Vec<Entry>;

/// `Model`: the entries of the download service, kept in memory and written
/// to a store.
pub trait Model {
    /// Initializes the model. [`ModelClient::on_model_ready`] is called in
    /// response, asynchronously. The model can be used after that call. The
    /// model does not own the client, as the C++ `Client*` is not owned: the
    /// client is kept as a weak reference.
    fn initialize(&self, client: Weak<dyn ModelClient>);

    /// Deletes and re-initializes the store.
    /// [`ModelClient::on_model_hard_recover_complete`] is called in response.
    fn hard_recover(&self);

    /// Adds `entry` and writes it to the store. [`ModelClient::on_item_added`]
    /// is called in response.
    fn add(&self, entry: &Entry);

    /// Updates `entry` and writes it to the store.
    /// [`ModelClient::on_item_updated`] is called in response.
    fn update(&self, entry: &Entry);

    /// Removes the entry for `guid`, and removes it from the store.
    /// [`ModelClient::on_item_removed`] is called in response.
    fn remove(&self, guid: &str);

    /// The entry for `guid`, or `None`. The result should be used at once: the
    /// model may change it.
    fn get(&self, guid: &str) -> Option<Entry>;

    /// A copy of all entries. The result should be used at once: the model may
    /// change the entries.
    fn peek_entries(&self) -> EntryList;

    /// The estimate of the dynamically allocated memory, in bytes.
    fn estimate_memory_usage(&self) -> usize;
}
