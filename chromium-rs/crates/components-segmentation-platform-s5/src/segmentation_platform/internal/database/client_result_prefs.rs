// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/client_result_prefs.{h,cc}`.

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_proto::components::segmentation_platform::internal::proto::client_results::{
    ClientResult, ClientResults,
};
use chromium_proto::wire::Message;
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s2::internal::constants::SEGMENTATION_CLIENT_RESULT_PREFS;

/// `ClientResultPrefs`: caching layer for client results. It uses a pref for
/// persistent caching, and fast lookup before the rest of the segmentation
/// platform is initialized.
///
/// The cache is a single pref that holds the results of all the clients, as a
/// map from the client key to its `ClientResult`. The pref is read once, the
/// first time the cache is used.
pub struct ClientResultPrefs<'a> {
    prefs: &'a PrefService,
    initialized: bool,
    cached_results: ClientResults,
}

impl<'a> ClientResultPrefs<'a> {
    /// `ClientResultPrefs::ClientResultPrefs`.
    pub fn new(pref_service: &'a PrefService) -> Self {
        ClientResultPrefs {
            prefs: pref_service,
            initialized: false,
            cached_results: ClientResults::default(),
        }
    }

    /// `ClientResultPrefs::SaveClientResultToPrefs`. Writes the result of a
    /// client to prefs, replacing the earlier one. `None` removes the entry of
    /// the client, if it is there.
    pub fn save_client_result_to_prefs(
        &mut self,
        client_key: &str,
        client_result: Option<ClientResult>,
    ) {
        self.initialize_if_needed();
        match client_result {
            Some(result) => {
                self.cached_results
                    .client_result_map
                    .insert(client_key.to_string(), result);
            }
            None => {
                // Erasing the entry if the new `client_result` is null.
                self.cached_results.client_result_map.remove(client_key);
            }
        }
        let output = base64_encode(&self.cached_results.encode());
        self.prefs
            .set_string(SEGMENTATION_CLIENT_RESULT_PREFS, &output);
    }

    /// `ClientResultPrefs::ReadClientResultFromPrefs`. Returns the result of
    /// the client, if it is present.
    pub fn read_client_result_from_prefs(&mut self, client_key: &str) -> Option<&ClientResult> {
        self.initialize_if_needed();
        self.cached_results.client_result_map.get(client_key)
    }

    /// `ClientResultPrefs::InitializeIfNeeded`. Reads the pref the first time.
    fn initialize_if_needed(&mut self) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        let decoded = base64_decode(&self.prefs.get_string(SEGMENTATION_CLIENT_RESULT_PREFS));
        let bytes = decoded.unwrap_or_default();
        // `ParseFromString` keeps the fields that were read before an error,
        // as C++ does, so the result of the merge is not checked.
        let mut cached = ClientResults::default();
        let _ = cached.merge_partial(&bytes);
        self.cached_results = cached;
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::value::Value;
    use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
    use components_segmentation_platform_s2::internal::constants::SEGMENTATION_CLIENT_RESULT_PREFS;

    use super::*;
    use crate::test_support::{make_pref_service, register_pref};

    const CLIENT_KEY: &str = "test_key";
    const CLIENT_KEY2: &str = "test_key2";

    fn create_client_result(result: &[f32]) -> ClientResult {
        ClientResult {
            client_result: Some(PredictionResult {
                result: result.to_vec(),
                ..Default::default()
            }),
            timestamp_us: Some(1_000_000),
            ..Default::default()
        }
    }

    fn service() -> std::rc::Rc<PrefService> {
        make_pref_service(|registry| {
            register_pref(
                registry,
                SEGMENTATION_CLIENT_RESULT_PREFS,
                Value::String(String::new()),
            );
        })
    }

    #[test]
    fn read_client_result_from_empty_prefs() {
        let service = service();
        let mut result_prefs = ClientResultPrefs::new(&service);
        assert!(result_prefs
            .read_client_result_from_prefs(CLIENT_KEY)
            .is_none());
    }

    #[test]
    fn save_client_result_to_empty_prefs() {
        let service = service();
        let mut result_prefs = ClientResultPrefs::new(&service);
        let client_result = create_client_result(&[0.8]);
        result_prefs.save_client_result_to_prefs(CLIENT_KEY, Some(client_result.clone()));
        let current = result_prefs.read_client_result_from_prefs(CLIENT_KEY);
        assert_eq!(current, Some(&client_result));
    }

    #[test]
    fn save_multiple_client_results() {
        let service = service();
        let mut result_prefs = ClientResultPrefs::new(&service);
        // Saving multiple keys and reading multiple keys.
        let client_result = create_client_result(&[0.8]);
        result_prefs.save_client_result_to_prefs(CLIENT_KEY, Some(client_result.clone()));
        let client_result2 = create_client_result(&[0.7, 0.9]);
        result_prefs.save_client_result_to_prefs(CLIENT_KEY2, Some(client_result2.clone()));

        assert_eq!(
            result_prefs.read_client_result_from_prefs(CLIENT_KEY),
            Some(&client_result)
        );
        assert_eq!(
            result_prefs.read_client_result_from_prefs(CLIENT_KEY2),
            Some(&client_result2)
        );

        // Saving an empty result deletes the current result.
        result_prefs.save_client_result_to_prefs(CLIENT_KEY2, None);
        assert!(result_prefs
            .read_client_result_from_prefs(CLIENT_KEY2)
            .is_none());
        assert_eq!(
            result_prefs.read_client_result_from_prefs(CLIENT_KEY),
            Some(&client_result)
        );

        // Updating the client result of `CLIENT_KEY2` overwrites the result.
        let client_result3 = create_client_result(&[]);
        result_prefs.save_client_result_to_prefs(CLIENT_KEY2, Some(client_result3.clone()));
        assert_eq!(
            result_prefs.read_client_result_from_prefs(CLIENT_KEY2),
            Some(&client_result3)
        );
        assert_eq!(
            result_prefs.read_client_result_from_prefs(CLIENT_KEY),
            Some(&client_result)
        );
    }
}
