// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/ambient/ambient_client.h` and `.cc`.

use std::rc::Rc;

use chromium_base::time::Time;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::device::public::mojom::wake_lock_provider::WakeLockProvider;
use google_apis_gaia_s1::gaia_id::GaiaId;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::image_downloader::DownloadCallback;

/// `AmbientClient::GetAccessTokenCallback`: gets the gaia id, the access token
/// and its expiration time.
pub type GetAccessTokenCallback = Box<dyn FnOnce(&GaiaId, &str, Time)>;

/// Provides the profile related information of the ambient mode in ash.
pub trait AmbientClient {
    /// Whether the ambient mode is allowed for the user.
    fn is_ambient_mode_allowed(&self) -> bool;

    fn set_ambient_mode_allowed_for_testing(&self, allowed: bool);

    /// The gaia id and access token of the active user's profile.
    fn request_access_token(&self, callback: GetAccessTokenCallback);

    /// Downloads the image at `url`.
    fn download_image(&self, url: &str, callback: DownloadCallback);

    /// The URL loader factory of the active user's profile.
    fn get_url_loader_factory(&self) -> Rc<dyn SharedURLLoaderFactory>;

    /// The URL loader factory of the sign in profile.
    fn get_signin_url_loader_factory(&self) -> Rc<dyn SharedURLLoaderFactory>;

    /// Asks the browser for a connection to the device service's
    /// `WakeLockProvider`.
    fn request_wake_lock_provider(&self, receiver: PendingReceiver<dyn WakeLockProvider>);

    /// Whether to use the production backend server.
    fn should_use_prod_server(&self) -> bool;
}

interface_singleton!(AmbientClient, INSTANCE, debug_assert);
