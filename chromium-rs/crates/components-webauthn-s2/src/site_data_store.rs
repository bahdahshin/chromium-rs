// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/persistence/site_data/site_data_store.h`.
//!
//! `SiteDataStore` is the interface of the store of the site data. The C++
//! interface has only pure virtual methods, so it is a trait. The proto of the
//! site data (`SiteDataProto`) is not in the crates, so the implementor chooses
//! its type, as the associated type [`SiteDataStore::SiteDataProto`].

use url_s3::origin::Origin;

/// `SiteDataStore::ReadSiteDataFromStoreCallback`. The argument is `None` if the
/// initialization from the store has failed.
pub type ReadSiteDataFromStoreCallback<P> = Box<dyn FnOnce(Option<P>)>;

/// `SiteDataStore::GetStoreSizeCallback`. The arguments are the number of rows
/// and the on-disk size in bytes (`base::ByteSize`), each `None` if unknown.
pub type GetStoreSizeCallback = Box<dyn FnOnce(Option<i64>, Option<i64>)>;

/// `SiteDataStore`: the store of the data of each site.
pub trait SiteDataStore {
    /// `SiteDataProto`: the data of one site, as the store keeps it.
    type SiteDataProto;

    /// Checks whether there is an entry for `origin`, and if there is, passes its
    /// proto to `callback`.
    fn read_site_data_from_store(
        &mut self,
        origin: &Origin,
        callback: ReadSiteDataFromStoreCallback<Self::SiteDataProto>,
    );

    /// Stores an entry for `origin`. The entry is created if it does not exist,
    /// and updated if it does.
    fn write_site_data_into_store(
        &mut self,
        origin: &Origin,
        site_data_proto: &Self::SiteDataProto,
    );

    /// Removes the entries of `site_origins` from the store.
    fn remove_site_data_from_store(&mut self, site_origins: &[Origin]);

    /// Clears the store, removing every entry that it contains.
    fn clear_store(&mut self);

    /// Retrieves the size of the store.
    fn get_store_size(&mut self, callback: GetStoreSizeCallback);

    /// Sets a callback that runs once the data store has been fully initialized.
    fn set_initialization_callback_for_testing(&mut self, callback: Box<dyn FnOnce()>);
}
