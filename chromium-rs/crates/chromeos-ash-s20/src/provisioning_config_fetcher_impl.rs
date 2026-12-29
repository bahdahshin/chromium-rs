// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/carrier_lock/provisioning_config_fetcher_impl`:
//! fetches the Carrier Lock configuration from the provisioning server.
//!
//! The API key is a parameter, where the C++ reads `google_apis::GetAPIKey()`.
//! The `kInitializationFailed` path is taken when no URL loader factory was
//! given, as in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s2::carrier_lock_common::{Callback, Result as CarrierLockResult};
use chromium_base::strings::base64_decode;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, JsonOptions, Value};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_proto::chromeos::ash::components::carrier_lock::carrier_lock::{
    CarrierRestrictionsMode, DeviceProvisioningConfig,
};
use chromium_proto::wire::Message;
use net_http_s1::http_request_headers::{ACCEPT, CONTENT_TYPE, POST_METHOD};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::gurl;

use crate::provisioning_config_fetcher::{ProvisioningConfigFetcher, RestrictedNetworks};

/// `kMaxProvisioningResponseSizeBytes`: 1 MB.
const MAX_PROVISIONING_RESPONSE_SIZE_BYTES: usize = 1 << 20;

/// `kRequestTimeoutSeconds`.
const REQUEST_TIMEOUT_SECONDS: i64 = 30;

/// `kAndroidId`.
const ANDROID_ID: &str = "123";

/// `kProvisioningRecord`.
const PROVISIONING_RECORD: &str = "deviceProvisioningRecord";

/// `kProvisioningConfig`.
const PROVISIONING_CONFIG: &str = "deviceProvisioningConfig";

/// `kProvisioningUrl`.
const PROVISIONING_URL: &str =
    "https://afwprovisioning-pa.googleapis.com/v1/get_device_provisioning_record";

/// The traffic annotation of the configuration request.
fn traffic_annotation() -> MutableNetworkTrafficAnnotationTag {
    let tag: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
        StringLiteralToHash::new("carrier_lock_manager_fetch_configuration"),
        r#"
        semantics {
          sender: "Carrier Lock manager"
          description:
            "Request Carrier Lock configuration to setup modem locks."
          trigger: "Carrier Lock manager makes this network request every time "
                   "lock configuration needs to be updated on modem."
          data: "FCM token, manufacturer, model, serial number, IMEI, device id"
                "and API key."
          destination: GOOGLE_OWNED_SERVICE
          internal {
            contacts {
                email: "cros-cellular-core@google.com"
            }
          }
          user_data {
            type: DEVICE_ID
            type: HW_OS_INFO
            type: ACCESS_TOKEN
          }
          last_reviewed: "2023-10-24"
        }
        policy {
          cookies_allowed: NO
          setting: "This feature cannot be disabled in settings."
          policy_exception_justification: "Carrier Lock is always enforced."
        }"#,
    );
    // The mojom field is unsigned, with the bits of the signed hash.
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// The JSON body of the request. The attested id is replaced by the serial
/// number when it is empty.
fn build_request_body(
    serial: &str,
    imei: &str,
    manufacturer: &str,
    model: &str,
    fcm_token: &str,
    attested_id: &str,
) -> String {
    let mut device = Dict::new();
    device.insert("manufacturer".to_owned(), Value::from(manufacturer));
    device.insert("model".to_owned(), Value::from(model));
    device.insert("serialNumber".to_owned(), Value::from(serial));
    let attested = if attested_id.is_empty() {
        serial
    } else {
        attested_id
    };
    device.insert("chromeOsAttestedDeviceId".to_owned(), Value::from(attested));
    device.insert("imei".to_owned(), Value::from(imei));

    let mut request = Dict::new();
    request.insert("android_id".to_owned(), Value::from(ANDROID_ID));
    request.insert("gcm_registration_id".to_owned(), Value::from(fcm_token));
    request.insert("deviceIdentifier".to_owned(), Value::Dict(device));
    Value::Dict(request).to_json()
}

/// The state that the response handler changes. The handler gets it through a
/// weak pointer, as the C++ callback uses `base::Unretained(this)` with the
/// loader that is owned by this object.
#[derive(Default)]
struct State {
    provision_config: DeviceProvisioningConfig,
    config_callback: Option<Callback>,
    simple_url_loader: Option<Rc<SimpleURLLoader>>,
}

/// `ProvisioningConfigFetcherImpl`.
pub struct ProvisioningConfigFetcherImpl {
    queue: TaskQueue,
    url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    api_key: String,
    state: Rc<RefCell<State>>,
}

impl ProvisioningConfigFetcherImpl {
    /// `ProvisioningConfigFetcherImpl(url_loader_factory)`. `queue` is the
    /// sequence of the loader, and `api_key` is sent as `x-goog-api-key`.
    pub fn new(
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        api_key: String,
        queue: TaskQueue,
    ) -> Self {
        Self {
            queue,
            url_loader_factory,
            api_key,
            state: Rc::new(RefCell::new(State::default())),
        }
    }

    /// `ReturnError`: runs the callback with `result`.
    fn return_error(state: &RefCell<State>, result: CarrierLockResult) {
        let callback = state.borrow_mut().config_callback.take();
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// `OnDownloadToStringComplete`: handles the response of the server. `None`
    /// is a failed download.
    fn on_download_to_string_complete(state: &RefCell<State>, response_body: Option<Vec<u8>>) {
        // Reset the loader, which has finished.
        let finished_loader = state.borrow_mut().simple_url_loader.take();
        drop(finished_loader);

        let Some(response_body) = response_body else {
            Self::return_error(state, CarrierLockResult::ConnectionError);
            return;
        };
        let parsed = std::str::from_utf8(&response_body)
            .ok()
            .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS));
        let response_value = match parsed {
            Some(Value::Dict(dict)) => dict,
            _ => {
                Self::return_error(state, CarrierLockResult::InvalidResponse);
                return;
            }
        };
        let Some(response_record) = response_value
            .get(PROVISIONING_RECORD)
            .and_then(Value::as_dict)
        else {
            Self::return_error(state, CarrierLockResult::NoLockConfiguration);
            return;
        };
        let Some(response_config) = response_record
            .get(PROVISIONING_CONFIG)
            .and_then(Value::as_str)
        else {
            Self::return_error(state, CarrierLockResult::NoLockConfiguration);
            return;
        };
        let Some(response_bytes) = base64_decode(response_config) else {
            Self::return_error(state, CarrierLockResult::InvalidConfiguration);
            return;
        };
        // ParseFromString clears the message first. On failure, the fields that
        // were parsed stay, as in C++.
        let mut config = DeviceProvisioningConfig::default();
        let parsed_ok = config.merge_partial(&response_bytes).is_ok() && config.is_initialized();
        state.borrow_mut().provision_config = config;
        if !parsed_ok {
            Self::return_error(state, CarrierLockResult::InvalidConfiguration);
            return;
        }
        Self::return_error(state, CarrierLockResult::Success);
    }
}

impl ProvisioningConfigFetcher for ProvisioningConfigFetcherImpl {
    fn request_config(
        &mut self,
        serial: &str,
        imei: &str,
        manufacturer: &str,
        model: &str,
        fcm_token: &str,
        attested_id: &str,
        callback: Callback,
    ) {
        // The C++ logs an error here.
        if self.state.borrow().config_callback.is_some() {
            callback(CarrierLockResult::HandlerBusy);
            return;
        }
        self.state.borrow_mut().config_callback = Some(callback);

        let request_body =
            build_request_body(serial, imei, manufacturer, model, fcm_token, attested_id);

        let mut request = ResourceRequest {
            url: gurl(PROVISIONING_URL),
            method: POST_METHOD.to_vec(),
            ..Default::default()
        };
        request
            .headers
            .set_header(b"x-goog-api-key", self.api_key.as_bytes());
        request
            .headers
            .set_header(ACCEPT, b"application/json, */*;q=0.5");
        request
            .headers
            .set_header(CONTENT_TYPE, b"application/json");

        let loader = Rc::new(SimpleURLLoader::create(
            self.queue.clone(),
            Box::new(request),
            traffic_annotation(),
        ));
        // The loader is stored before it starts, as in C++, so that a download
        // that completes at once finds it and resets it. No borrow of the state
        // is held across `download_to_string`, whose callback borrows the state.
        self.state.borrow_mut().simple_url_loader = Some(Rc::clone(&loader));
        let Some(factory) = self.url_loader_factory.clone() else {
            Self::return_error(&self.state, CarrierLockResult::InitializationFailed);
            return;
        };
        loader.attach_string_for_upload(request_body.into_bytes(), Some(b"application/json"));
        loader.set_timeout_duration(TimeDelta::from_secs(REQUEST_TIMEOUT_SECONDS));
        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        loader.download_to_string(
            Some(factory as Rc<dyn URLLoaderFactory>),
            Box::new(move |response_body| {
                if let Some(state) = weak.upgrade() {
                    Self::on_download_to_string_complete(&state, response_body);
                }
            }),
            MAX_PROVISIONING_RESPONSE_SIZE_BYTES,
        );
    }

    fn get_fcm_topic(&self) -> String {
        self.state
            .borrow()
            .provision_config
            .sim_lock_config()
            .gcm_topic()
            .to_owned()
    }

    fn get_signed_config(&self) -> Vec<u8> {
        self.state
            .borrow()
            .provision_config
            .sim_lock_config()
            .signed_configuration()
            .to_vec()
    }

    fn get_restriction_mode(&self) -> CarrierRestrictionsMode {
        self.state
            .borrow()
            .provision_config
            .sim_lock_config()
            .carrier_restrictions_mode()
    }

    fn get_number_of_networks(&self) -> RestrictedNetworks {
        let state = self.state.borrow();
        let sim_lock = state.provision_config.sim_lock_config();
        RestrictedNetworks {
            allowed: i32::try_from(sim_lock.allowed_networks.len()).unwrap_or(i32::MAX),
            disallowed: i32::try_from(sim_lock.disallowed_networks.len()).unwrap_or(i32::MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_network::{install_environment, FakeNetwork};
    use std::cell::Cell;

    const SERIAL: &str = "5CD203JBP8";
    const IMEI: &str = "862146050085792";
    const MANUFACTURER: &str = "Google";
    const MODEL: &str = "Pixel 20";
    const ATTESTED_ID: &str = "012345678ABCD";
    const FCM_TOKEN: &str = "cDd5F3NbW-M:APA91bEBRHrtTr2UYGeRpB5EPwnmqN4_U6oKTgBMl15Zd1ukADsa4FbIxUp6570ZCUZwFRmwWs3bhbc8EfJOL8yVxB_5ohpWfYJu33_Gzbvk9YxtmUjmO9CdS_C7Is3QmU2KEPonDGeF";
    const CONFIG_TOPIC: &str = "/topics/SECTION_TYPE_SIM_LOCK-50045";
    const CONFIG_RESPONSE: &str = "ewogICJkZXZpY2VQcm92aXNpb25pbmdSZWNvcmQiOiB7CiAgICAiZGV2aWNlUHJvdmlzaW9uaW5nQ29uZmlnIjogIkNpOEtEek0xTVRZd01qZ3dNemd3TnpNM054b0tOVU5FTWpBelNrSlFPRG9HUjI5dloyeGxRZ2hRYVhobGJDQXlNQklNQ043NGhLSUdFSUNWaDU4Q0dwa0NDaHdLQXpNeE1SSURORGd3S2hCQ1FVVXdNREF3TURBd01EQXdNREF3RWlNdmRHOXdhV056TDFORlExUkpUMDVmVkZsUVJWOVRTVTFmVEU5RFN5MDFNREEwTlJvL0NnZFVaWE4wYVc1bkVqUm9kSFJ3Y3pvdkwzTjFjSEJ2Y25RdVoyOXZaMnhsTG1OdmJTOXdhWGhsYkhCb2IyNWxMMkZ1YzNkbGNpODNNVEEzTVRnNFFwSUJBRkFBRmdCZ0FBWXpNVEUwT0RBQVl3QUl1dUFBQUFBQUFBQUFVZ0FCQUFCVEFBRUFBRlFBQ0FBQUFBQmtRVHhlQUZVQUR6TTFNVFl3TWpnd016Z3dOek0zTndCV0FBRUJBRmNBUmpCRUFpQlhtQllrNVJSNENtTDVqRWF5eFliY0ZZQyszVDRiK1prRWZocldMckR6QlFJZ096YUZQd3dMMnIrNVdRaEliNmpEeHZhZnhaSFRSN1BLQkdPUlhRemZvdm9xQUE9PSIKICB9Cn0K";
    const CONFIG_RESPONSE_EMPTY: &str = "ewogICJkZXZpY2VQcm92aXNpb25pbmdSZWNvcmQiOiB7CiAgfQp9Cg==";
    const CONFIG_RESPONSE_INVALID: &str = "ewogICJkZXZpY2VQcm92aXNpb25pbmdSZWNvcmQiOiB7CiAgICAiZGV2aWNlUHJvdmlzaW9uaW5nQ29uZmlnIjogIkNpOEtEek0xTVRZd01qZ3dNIgogIH0KfQo=";

    /// `net::OK` and `net::ERR_FAILED`.
    const NET_OK: i32 = 0;
    const NET_ERR_FAILED: i32 = -2;

    /// The fetcher, its queue and the network of one test.
    struct Harness {
        queue: TaskQueue,
        network: Rc<FakeNetwork>,
        fetcher: ProvisioningConfigFetcherImpl,
    }

    fn harness() -> Harness {
        let queue = TaskQueue::default();
        install_environment(&queue);
        let network = Rc::new(FakeNetwork::default());
        let factory: Rc<dyn SharedURLLoaderFactory> = network.clone();
        let fetcher =
            ProvisioningConfigFetcherImpl::new(Some(factory), "test-key".to_owned(), queue.clone());
        Harness {
            queue,
            network,
            fetcher,
        }
    }

    /// `RequestConfig` with the device of the tests and `attested_id`.
    fn request(harness: &mut Harness, attested_id: &str, callback: Callback) {
        harness.fetcher.request_config(
            SERIAL,
            IMEI,
            MANUFACTURER,
            MODEL,
            FCM_TOKEN,
            attested_id,
            callback,
        );
    }

    /// `SimulateResponseForPendingRequest` for the provisioning URL, followed by
    /// the tasks of the queue, as the C++ test waits for the future.
    fn respond(harness: &Harness, net_error: i32, body: &[u8]) {
        assert!(harness
            .network
            .simulate_response(PROVISIONING_URL, net_error, 200, body));
        harness.queue.run_until_idle();
    }

    type Outcome = Rc<Cell<Option<CarrierLockResult>>>;

    fn callback_recording(outcome: &Outcome) -> Callback {
        let outcome = Rc::clone(outcome);
        Box::new(move |result| outcome.set(Some(result)))
    }

    /// The bytes that a base64 response of the test server stands for.
    fn decoded(encoded: &str) -> Vec<u8> {
        base64_decode(encoded).unwrap_or_default()
    }

    /// The JSON body of the request at index 0, as a dictionary.
    fn pending_body(harness: &Harness) -> Option<Dict> {
        let (_, _, _, body) = harness.network.pending_request(0)?;
        let text = String::from_utf8(body?).ok()?;
        match Value::from_json_with(&text, JsonOptions::CHROMIUM_EXTENSIONS)? {
            Value::Dict(dict) => Some(dict),
            _ => None,
        }
    }

    #[test]
    fn carrier_lock_request_config_success() {
        let mut harness = harness();
        let outcome = Rc::new(Cell::new(None));
        request(&mut harness, ATTESTED_ID, callback_recording(&outcome));
        respond(&harness, NET_OK, &decoded(CONFIG_RESPONSE));
        assert_eq!(Some(CarrierLockResult::Success), outcome.get());
        assert_eq!(CONFIG_TOPIC, harness.fetcher.get_fcm_topic());
    }

    #[test]
    fn carrier_lock_request_config_twice() {
        let mut harness = harness();
        // Both callbacks are the same future in C++, so one outcome is kept.
        let outcome = Rc::new(Cell::new(None));
        request(&mut harness, ATTESTED_ID, callback_recording(&outcome));
        request(&mut harness, ATTESTED_ID, callback_recording(&outcome));
        assert_eq!(Some(CarrierLockResult::HandlerBusy), outcome.get());
        assert_eq!(String::new(), harness.fetcher.get_fcm_topic());
    }

    #[test]
    fn carrier_lock_request_config_invalid_response() {
        let mut harness = harness();
        let outcome = Rc::new(Cell::new(None));
        request(&mut harness, ATTESTED_ID, callback_recording(&outcome));
        // An empty body is not JSON.
        respond(&harness, NET_OK, &[]);
        assert_eq!(Some(CarrierLockResult::InvalidResponse), outcome.get());
        assert_eq!(String::new(), harness.fetcher.get_fcm_topic());
    }

    #[test]
    fn carrier_lock_request_config_no_config() {
        let mut harness = harness();
        let outcome = Rc::new(Cell::new(None));
        request(&mut harness, ATTESTED_ID, callback_recording(&outcome));
        respond(&harness, NET_OK, &decoded(CONFIG_RESPONSE_EMPTY));
        assert_eq!(Some(CarrierLockResult::NoLockConfiguration), outcome.get());
        assert_eq!(String::new(), harness.fetcher.get_fcm_topic());
    }

    #[test]
    fn carrier_lock_request_config_invalid_config() {
        let mut harness = harness();
        let outcome = Rc::new(Cell::new(None));
        request(&mut harness, ATTESTED_ID, callback_recording(&outcome));
        respond(&harness, NET_OK, &decoded(CONFIG_RESPONSE_INVALID));
        assert_eq!(Some(CarrierLockResult::InvalidConfiguration), outcome.get());
        assert_eq!(String::new(), harness.fetcher.get_fcm_topic());
    }

    #[test]
    fn carrier_lock_request_verify_parameters() {
        let mut harness = harness();
        let outcome = Rc::new(Cell::new(None));
        request(&mut harness, ATTESTED_ID, callback_recording(&outcome));
        assert_eq!(1, harness.network.num_pending());

        let Some(body) = pending_body(&harness) else {
            panic!("the request has a dictionary body");
        };
        assert_eq!(
            Some(FCM_TOKEN),
            body.get("gcm_registration_id").and_then(Value::as_str)
        );
        let Some(Value::Dict(device)) = body.get("deviceIdentifier") else {
            panic!("the device identifier is a dictionary");
        };
        assert_eq!(
            Some(SERIAL),
            device.get("serialNumber").and_then(Value::as_str)
        );
        assert_eq!(
            Some(MANUFACTURER),
            device.get("manufacturer").and_then(Value::as_str)
        );
        assert_eq!(Some(MODEL), device.get("model").and_then(Value::as_str));
        assert_eq!(Some(IMEI), device.get("imei").and_then(Value::as_str));
        assert_eq!(
            Some(ATTESTED_ID),
            device
                .get("chromeOsAttestedDeviceId")
                .and_then(Value::as_str)
        );
    }

    #[test]
    fn carrier_lock_request_empty_attested_id() {
        let mut harness = harness();
        let outcome = Rc::new(Cell::new(None));
        request(&mut harness, "", callback_recording(&outcome));
        assert_eq!(1, harness.network.num_pending());

        let Some(body) = pending_body(&harness) else {
            panic!("the request has a dictionary body");
        };
        let Some(Value::Dict(device)) = body.get("deviceIdentifier") else {
            panic!("the device identifier is a dictionary");
        };
        assert_eq!(
            Some(SERIAL),
            device.get("serialNumber").and_then(Value::as_str)
        );
        assert_eq!(
            Some(MANUFACTURER),
            device.get("manufacturer").and_then(Value::as_str)
        );
        assert_eq!(Some(MODEL), device.get("model").and_then(Value::as_str));
        assert_eq!(Some(IMEI), device.get("imei").and_then(Value::as_str));
        assert_eq!(
            Some(SERIAL),
            device
                .get("chromeOsAttestedDeviceId")
                .and_then(Value::as_str)
        );
    }

    #[test]
    fn failed_download_is_a_connection_error() {
        let mut harness = harness();
        let outcome = Rc::new(Cell::new(None));
        request(&mut harness, ATTESTED_ID, callback_recording(&outcome));
        respond(&harness, NET_ERR_FAILED, &[]);
        assert_eq!(Some(CarrierLockResult::ConnectionError), outcome.get());
        // The finished loader is reset, so no request stays in the state.
        assert!(harness.fetcher.state.borrow().simple_url_loader.is_none());
    }

    #[test]
    fn missing_factory_is_an_initialization_failure() {
        let queue = TaskQueue::default();
        let mut fetcher = ProvisioningConfigFetcherImpl::new(None, "test-key".to_owned(), queue);
        let outcome = Rc::new(Cell::new(None));
        fetcher.request_config(
            SERIAL,
            IMEI,
            MANUFACTURER,
            MODEL,
            FCM_TOKEN,
            ATTESTED_ID,
            callback_recording(&outcome),
        );
        assert_eq!(Some(CarrierLockResult::InitializationFailed), outcome.get());
    }
}
