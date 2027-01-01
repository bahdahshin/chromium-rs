// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ClientSet`, from `components/download/internal/background_service/client_set.{h,cc}`.

use crate::debugging_client::DebuggingClient;
use chromium_base::task::TaskQueue;
use components_download_s1::client::Client;
use components_download_s1::clients::{DownloadClient, DownloadClientMap};
use components_download_s2::download_metadata::{CompletionInfo, DownloadMetaData};
use std::collections::BTreeSet;

/// The client type that a [`ClientSet`] holds.
pub type ClientObject =
    dyn Client<CompletionInfo = CompletionInfo, DownloadMetaData = DownloadMetaData>;

/// The clients of the download service, by their identifier.
pub struct ClientSet {
    clients: DownloadClientMap<ClientObject>,
}

impl ClientSet {
    /// Takes the clients, and adds a [`DebuggingClient`] that posts its upload
    /// callbacks to `debugging_task_queue`.
    ///
    /// The map must not have `DownloadClient::Invalid` or
    /// `DownloadClient::Debugging`: this is checked in debug builds only, as
    /// in the C++ `DCHECK`s. If the map has `Debugging` anyway, its entry is
    /// kept, as `std::map::insert` keeps it.
    pub fn new(
        mut clients: DownloadClientMap<ClientObject>,
        debugging_task_queue: TaskQueue,
    ) -> Self {
        debug_assert!(!clients.contains_key(&DownloadClient::Invalid));
        debug_assert!(!clients.contains_key(&DownloadClient::Debugging));
        // Add a client to handle debug downloads automatically.
        clients
            .entry(DownloadClient::Debugging)
            .or_insert_with(|| -> Box<ClientObject> {
                Box::new(DebuggingClient::new(debugging_task_queue))
            });
        Self { clients }
    }

    /// The identifiers of all registered clients, in order.
    pub fn get_registered_clients(&self) -> BTreeSet<DownloadClient> {
        self.clients.keys().copied().collect()
    }

    /// The client for `id`, if one is registered.
    ///
    /// The C++ returns a raw pointer from a const method. A client changes
    /// its state when it is called, so this takes `&mut self`.
    pub fn get_client(&mut self, id: DownloadClient) -> Option<&mut ClientObject> {
        self.clients.get_mut(&id).map(|client| &mut **client)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_download_s1::client::FailureReason;
    use components_download_s1::client::GetUploadDataCallback;
    use net_http_s1::http_response_headers::HttpResponseHeaders;
    use std::rc::Rc;
    use url_s2::gurl::GURL;

    /// Does nothing, as `test::EmptyClient` of `components/download/public/background_service/test`.
    struct EmptyClient;

    impl Client for EmptyClient {
        type CompletionInfo = CompletionInfo;
        type DownloadMetaData = DownloadMetaData;

        fn on_service_initialized(&mut self, _state_lost: bool, _downloads: &[DownloadMetaData]) {}
        fn on_service_unavailable(&mut self) {}
        fn on_download_started(
            &mut self,
            _guid: &str,
            _url_chain: &[GURL],
            _headers: Option<&Rc<HttpResponseHeaders>>,
        ) {
        }
        fn on_download_failed(
            &mut self,
            _guid: &str,
            _completion_info: &CompletionInfo,
            _reason: FailureReason,
        ) {
        }
        fn on_download_succeeded(&mut self, _guid: &str, _completion_info: &CompletionInfo) {}
        fn can_service_remove_downloaded_file(&mut self, _guid: &str, _force_delete: bool) -> bool {
            true
        }
        fn get_upload_data(&mut self, _guid: &str, callback: GetUploadDataCallback) {
            drop(callback);
        }
    }

    #[test]
    fn test_get_client() {
        let client = Box::new(EmptyClient);
        let raw_client: *const EmptyClient = &*client;
        let mut client_map: DownloadClientMap<ClientObject> = DownloadClientMap::new();
        client_map.insert(DownloadClient::Test, client);
        let mut clients = ClientSet::new(client_map, TaskQueue::default());

        let found = clients
            .get_client(DownloadClient::Test)
            .expect("the Test client is registered");
        assert!(std::ptr::addr_eq(found as *const ClientObject, raw_client));
        assert!(clients.get_client(DownloadClient::Invalid).is_none());
    }

    #[test]
    fn test_get_registered_clients() {
        let mut client_map: DownloadClientMap<ClientObject> = DownloadClientMap::new();
        client_map.insert(DownloadClient::Test, Box::new(EmptyClient));
        let clients = ClientSet::new(client_map, TaskQueue::default());

        let expected: BTreeSet<DownloadClient> = [DownloadClient::Test, DownloadClient::Debugging]
            .into_iter()
            .collect();
        assert_eq!(clients.get_registered_clients(), expected);
    }
}
