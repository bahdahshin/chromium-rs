// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/fwupd_download_client.h` and `.cc`.

use std::rc::Rc;

use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// Provides profile-based download capabilities to ash clients for fwupd, the
/// firmware updater.
pub trait FwupdDownloadClient {
    /// The URL loader factory of the active user's profile.
    fn get_url_loader_factory(&self) -> Rc<dyn SharedURLLoaderFactory>;
}

interface_singleton!(FwupdDownloadClient, INSTANCE, debug_assert);
