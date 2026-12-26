// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The NSS calls that other code in the process uses: the software databases and
//! the read lock on the module list.

use crate::nss_api::NssLibrary;
use crate::nss_util::NssContext;
use crate::platform::Platform;
use crate::scoped_nss_types::ScopedPK11Slot;
use std::path::Path;

/// `crypto::OpenSoftwareNSSDB`: opens (or reuses) the database at `path`.
pub fn open_software_nss_db<N: NssLibrary, P: Platform>(
    context: &NssContext<N, P>,
    path: &Path,
    description: &str,
) -> ScopedPK11Slot<N> {
    context
        .nss_init_singleton()
        .open_software_nss_db(context.nss(), path, description)
}

/// `crypto::CloseSoftwareNSSDB`. Returns true on success.
pub fn close_software_nss_db<N: NssLibrary, P: Platform>(
    context: &NssContext<N, P>,
    slot: Option<&N::Slot>,
) -> bool {
    context
        .nss_init_singleton()
        .close_software_nss_db(context.nss(), slot)
}

/// `crypto::AutoSECMODListReadLock`: holds the read lock on the module list.
pub struct AutoSECMODListReadLock<'a, N: NssLibrary> {
    nss: &'a N,
}

impl<'a, N: NssLibrary> AutoSECMODListReadLock<'a, N> {
    pub fn new(nss: &'a N) -> Self {
        nss.get_read_lock();
        Self { nss }
    }
}

impl<N: NssLibrary> Drop for AutoSECMODListReadLock<'_, N> {
    fn drop(&mut self) {
        self.nss.release_read_lock();
    }
}
