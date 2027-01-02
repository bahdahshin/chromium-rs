// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/background_fetch/background_fetch_data_manager_observer.h`.

use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::FetchAPIRequest;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_response::FetchAPIResponse;
use net_base_s4::isolation_info::IsolationInfo;
use third_party_api::skia::Bitmap;

use super::registration_id::BackgroundFetchRegistrationId;
use super::types::{BackgroundFetchOptions, BackgroundFetchRegistrationData};

/// `content::BackgroundFetchRequestInfo`, which no crate has. Only the
/// pointer is used here, so it is a marker type.
pub trait BackgroundFetchRequestInfo {}

/// `content::BackgroundFetchDataManagerObserver`: notified about changes
/// committed to storage through the Background Fetch data manager. All methods
/// are invoked on the UI thread.
pub trait BackgroundFetchDataManagerObserver {
    /// Called when the Background Fetch registration has been created.
    #[allow(clippy::too_many_arguments)]
    fn on_registration_created(
        &mut self,
        registration_id: &BackgroundFetchRegistrationId,
        registration_data: &BackgroundFetchRegistrationData,
        options: Box<BackgroundFetchOptions>,
        icon: &Bitmap,
        num_requests: i32,
        start_paused: bool,
        isolation_info: IsolationInfo,
    );

    /// Called on start-up when an incomplete registration has been found.
    #[allow(clippy::too_many_arguments)]
    fn on_registration_loaded_at_startup(
        &mut self,
        registration_id: &BackgroundFetchRegistrationId,
        registration_data: &BackgroundFetchRegistrationData,
        options: Box<BackgroundFetchOptions>,
        icon: &Bitmap,
        num_completed_requests: i32,
        num_requests: i32,
        active_fetch_requests: Vec<std::rc::Rc<dyn BackgroundFetchRequestInfo>>,
        isolation_info: Option<IsolationInfo>,
    );

    /// Called when a registration is being queried. Implementations update
    /// `registration_data` with in-progress information.
    fn on_registration_queried(
        &mut self,
        registration_id: &BackgroundFetchRegistrationId,
        registration_data: &mut BackgroundFetchRegistrationData,
    );

    /// Called if corrupted data is found in the Service Worker database.
    fn on_service_worker_database_corrupted(&mut self, service_worker_registration_id: i64);

    /// Called when a request has been completed, for the registration
    /// identified by `unique_id`.
    fn on_request_completed(
        &mut self,
        unique_id: &str,
        request: Box<FetchAPIRequest>,
        response: Box<FetchAPIResponse>,
    );
}
