// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/cloud/reporting_job_configuration_base.{h,cc}`.
//!
//! The C++ class derives from `JobConfigurationBase`. Here it holds a
//! [`JobConfigurationBase`] and implements the [`JobConfiguration`] trait.
//! The virtual hooks of the C++ class (`ShouldRetryInternal`,
//! `OnBeforeRetryInternal`, `UpdatePayloadBeforeGetInternal` and
//! `GetUmaString`) are the trait [`ReportingJobHooks`], which the subclass
//! gives. The process services (feature list, histograms, Wi-Fi name, version,
//! executable path and API key) are the trait [`ReportingSystem`].

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, JsonOptions, Value};
use chromium_proto::components::enterprise::common::proto::synced_from_google3::chrome_reporting_entity::{
    Browser, Device,
};
use components_password_manager_s6::cloud_policy_util::{
    get_device_fqdn, get_device_name, get_network_name, get_os_platform, get_os_username,
    get_os_version,
};
use components_policy_s1::cloud_policy_constants::DeviceManagementStatus;
use components_policy_s1::dm_auth::DMAuth;
use components_policy_s1::network_name_cache::NetworkNameCache;
use components_policy_s2::features::{
    ENHANCED_SECURITY_EVENT_FIELDS, REPORTING_ACCEPT_EXPECTED_MIME_TYPE_FROM_PROXY,
};
use components_policy_s4::device_management_service::{
    get_job_type_as_string, DeviceManagementService, JobConfiguration, JobConfigurationBase,
    JobType, ParameterMap, RetryMethod, SharedUrlLoaderFactory,
};
use net_base_s2::net_error_list::OK as NET_OK;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s6::resource_request::ResourceRequest;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// The `"device"` key of the payload, and the keys of the device dictionary.
const DEVICE_KEY: &str = "device";
const DM_TOKEN_KEY: &str = "dmToken";
const CLIENT_ID_KEY: &str = "clientId";
const OS_VERSION_KEY: &str = "osVersion";
const OS_PLATFORM_KEY: &str = "osPlatform";
const NAME_KEY: &str = "name";
const DEVICE_FQDN_KEY: &str = "deviceFqdn";
const NETWORK_NAME_KEY: &str = "networkName";

/// The `"browser"` key of the payload, and the keys of the browser dictionary.
const BROWSER_KEY: &str = "browser";
const BROWSER_ID_KEY: &str = "browserId";
const USER_AGENT_KEY: &str = "userAgent";
const MACHINE_USER_KEY: &str = "machineUser";
const CHROME_VERSION_KEY: &str = "chromeVersion";

/// The UMA histogram of the payload size.
const PAYLOAD_SIZE_HISTOGRAM: &str = "Browser.ERP.SingleRequestPayloadSize";

/// The MIME type that the server returns for a request, when the proxy sends JSON
/// and the feature accepts it.
const JSON_MIME_TYPE: &[u8] = b"application/json";

/// What the reporting jobs read from the device, the browser and the process.
pub trait ReportingSystem {
    /// The feature list of the process.
    fn features(&self) -> &FeatureList;
    /// The histograms that the jobs record into.
    fn histograms(&self) -> &Histograms;
    /// `net::GetWifiSSID()`, the name of the Wi-Fi network.
    fn wifi_ssid(&self) -> String;
    /// `version_info::GetVersionNumber()`.
    fn chrome_version(&self) -> String;
    /// `base::PathService::Get(base::DIR_EXE)` as UTF-8. `None` if the path
    /// cannot be read.
    fn browser_exe_path(&self) -> Option<String>;
    /// `google_apis::GetAPIKey()`.
    fn api_key(&self) -> String;
}

/// The hooks that a subclass gives, which are the virtual methods of the C++ class.
pub trait ReportingJobHooks {
    /// `GetUmaString()`: the identifying string for UMA. Pure virtual in C++.
    fn get_uma_string(&self) -> String;

    /// `ShouldRetryInternal()`. Called only after a successful response. The
    /// default is `NO_RETRY`, as `JobConfigurationBase::ShouldRetry` gives.
    fn should_retry_internal(&mut self, _response_code: i32, _response_body: &[u8]) -> RetryMethod {
        RetryMethod::NoRetry
    }

    /// `OnBeforeRetryInternal()`. Called only after a successful response.
    fn on_before_retry_internal(&mut self, _response_code: i32, _response_body: &[u8]) {}

    /// `UpdatePayloadBeforeGetInternal()`. Changes the payload before it is
    /// serialized. Called by [`ReportingJobConfigurationBase::get_payload`] after
    /// the context is merged in.
    fn update_payload_before_get_internal(&mut self, _payload: &mut Dict) {}
}

/// `ReportingJobConfigurationBase::UploadCompleteCallbackDeprecated`, without
/// the job: the Rust job configuration has no handle to pass. The arguments are
/// the status, the response code and the response dictionary, if the body is one.
pub type UploadCompleteCallbackDeprecated =
    Box<dyn FnOnce(DeviceManagementStatus, i32, Option<Dict>)>;

/// Builds the `device` dictionary of the payload.
pub struct DeviceDictionaryBuilder;

impl DeviceDictionaryBuilder {
    /// `DeviceDictionaryBuilder::kDeviceKey`.
    pub const DEVICE_KEY: &'static str = DEVICE_KEY;

    /// `DeviceDictionaryBuilder::BuildDeviceDictionary`. The network name is
    /// read from `network_name_cache`, which may be `None`, and only when the
    /// enhanced security event fields are enabled.
    pub fn build_device_dictionary(
        dm_token: &str,
        client_id: &str,
        network_name_cache: Option<&NetworkNameCache>,
        system: &dyn ReportingSystem,
    ) -> Dict {
        let mut device_dictionary = Dict::new();
        device_dictionary.insert(DM_TOKEN_KEY.to_owned(), Value::from(dm_token));
        device_dictionary.insert(CLIENT_ID_KEY.to_owned(), Value::from(client_id));
        device_dictionary.insert(OS_VERSION_KEY.to_owned(), Value::from(get_os_version()));
        device_dictionary.insert(OS_PLATFORM_KEY.to_owned(), Value::from(get_os_platform()));
        device_dictionary.insert(NAME_KEY.to_owned(), Value::from(get_device_name()));
        if system
            .features()
            .is_enabled(&ENHANCED_SECURITY_EVENT_FIELDS)
        {
            device_dictionary.insert(DEVICE_FQDN_KEY.to_owned(), Value::from(get_device_fqdn()));
            device_dictionary.insert(
                NETWORK_NAME_KEY.to_owned(),
                Value::from(get_network_name_for(system, network_name_cache)),
            );
        }
        device_dictionary
    }

    /// `DeviceDictionaryBuilder::BuildDeviceProto`.
    pub fn build_device_proto(
        dm_token: &str,
        client_id: &str,
        network_name_cache: Option<&NetworkNameCache>,
        system: &dyn ReportingSystem,
    ) -> Device {
        let mut device = Device {
            dm_token: dm_token.to_owned(),
            client_id: client_id.to_owned(),
            os_version: get_os_version(),
            os_platform: get_os_platform(),
            name: get_device_name(),
            ..Device::default()
        };
        if system
            .features()
            .is_enabled(&ENHANCED_SECURITY_EVENT_FIELDS)
        {
            device.device_fqdn = get_device_fqdn();
            device.network_name = get_network_name_for(system, network_name_cache);
        }
        device
    }

    /// `DeviceDictionaryBuilder::GetDMTokenPath`: `"device.dmToken"`.
    pub fn get_dm_token_path() -> String {
        get_string_path(DEVICE_KEY, DM_TOKEN_KEY)
    }

    /// `DeviceDictionaryBuilder::GetClientIdPath`.
    pub fn get_client_id_path() -> String {
        get_string_path(DEVICE_KEY, CLIENT_ID_KEY)
    }

    /// `DeviceDictionaryBuilder::GetOSVersionPath`.
    pub fn get_os_version_path() -> String {
        get_string_path(DEVICE_KEY, OS_VERSION_KEY)
    }

    /// `DeviceDictionaryBuilder::GetOSPlatformPath`.
    pub fn get_os_platform_path() -> String {
        get_string_path(DEVICE_KEY, OS_PLATFORM_KEY)
    }

    /// `DeviceDictionaryBuilder::GetNamePath`.
    pub fn get_name_path() -> String {
        get_string_path(DEVICE_KEY, NAME_KEY)
    }

    /// `DeviceDictionaryBuilder::GetDeviceFqdnPath`.
    pub fn get_device_fqdn_path() -> String {
        get_string_path(DEVICE_KEY, DEVICE_FQDN_KEY)
    }

    /// `DeviceDictionaryBuilder::GetNetworkNamePath`.
    pub fn get_network_name_path() -> String {
        get_string_path(DEVICE_KEY, NETWORK_NAME_KEY)
    }
}

/// Builds the `browser` dictionary of the payload.
pub struct BrowserDictionaryBuilder;

impl BrowserDictionaryBuilder {
    /// `BrowserDictionaryBuilder::kBrowserKey`.
    pub const BROWSER_KEY: &'static str = BROWSER_KEY;

    /// `BrowserDictionaryBuilder::BuildBrowserDictionary`. The machine user is
    /// set only when `include_device_info` is true.
    pub fn build_browser_dictionary(
        include_device_info: bool,
        system: &dyn ReportingSystem,
    ) -> Dict {
        let mut browser_dictionary = Dict::new();
        if let Some(browser_id) = system.browser_exe_path() {
            browser_dictionary.insert(BROWSER_ID_KEY.to_owned(), Value::from(browser_id));
        }
        if include_device_info {
            browser_dictionary.insert(MACHINE_USER_KEY.to_owned(), Value::from(get_os_username()));
        }
        browser_dictionary.insert(
            CHROME_VERSION_KEY.to_owned(),
            Value::from(system.chrome_version()),
        );
        browser_dictionary
    }

    /// `BrowserDictionaryBuilder::BuildBrowserProto`.
    pub fn build_browser_proto(include_device_info: bool, system: &dyn ReportingSystem) -> Browser {
        let mut browser = Browser {
            chrome_version: system.chrome_version(),
            ..Browser::default()
        };
        if let Some(browser_id) = system.browser_exe_path() {
            browser.browser_id = browser_id;
        }
        if include_device_info {
            browser.machine_user = get_os_username();
        }
        browser
    }

    /// `BrowserDictionaryBuilder::GetBrowserIdPath`: `"browser.browserId"`.
    pub fn get_browser_id_path() -> String {
        get_string_path(BROWSER_KEY, BROWSER_ID_KEY)
    }

    /// `BrowserDictionaryBuilder::GetUserAgentPath`.
    pub fn get_user_agent_path() -> String {
        get_string_path(BROWSER_KEY, USER_AGENT_KEY)
    }

    /// `BrowserDictionaryBuilder::GetMachineUserPath`.
    pub fn get_machine_user_path() -> String {
        get_string_path(BROWSER_KEY, MACHINE_USER_KEY)
    }

    /// `BrowserDictionaryBuilder::GetChromeVersionPath`.
    pub fn get_chrome_version_path() -> String {
        get_string_path(BROWSER_KEY, CHROME_VERSION_KEY)
    }
}

/// `base::JoinString({key, leaf_name}, ".")`.
fn get_string_path(key: &str, leaf_name: &str) -> String {
    format!("{key}.{leaf_name}")
}

/// `get_network_name` with the Wi-Fi name of `system`.
fn get_network_name_for(
    system: &dyn ReportingSystem,
    network_name_cache: Option<&NetworkNameCache>,
) -> String {
    get_network_name(system.features(), network_name_cache, &|| {
        system.wifi_ssid()
    })
}

/// `base::Value::Dict::Merge`: the keys of `src` go into `dst`. Two dictionaries
/// under the same key are merged, and any other value replaces the old one.
fn merge_dict(dst: &mut Dict, src: Dict) {
    for (key, value) in src {
        let both_dicts = matches!(
            (dst.get(&key), &value),
            (Some(Value::Dict(_)), Value::Dict(_))
        );
        if both_dicts {
            if let (Some(Value::Dict(existing)), Value::Dict(incoming)) = (dst.get_mut(&key), value)
            {
                merge_dict(existing, incoming);
            }
        } else {
            dst.insert(key, value);
        }
    }
}

/// A reporting job that uploads events to the server, as the C++ class.
pub struct ReportingJobConfigurationBase {
    base: JobConfigurationBase,
    system: Rc<dyn ReportingSystem>,
    url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
    hooks: RefCell<Box<dyn ReportingJobHooks>>,
    /// `payload_`. The subclass can change it through the hooks, and through
    /// the initialize functions.
    payload: RefCell<Dict>,
    /// `context_`: merged into the payload by the next [`Self::get_payload`].
    context: RefCell<Option<Dict>>,
    /// `callback_`: called once, when the upload completes.
    callback: Option<UploadCompleteCallbackDeprecated>,
    /// `server_url_`.
    server_url: String,
}

impl ReportingJobConfigurationBase {
    /// The constructor of the C++ class. `job_type` is the type of the job, and
    /// `callback` is called when the upload completes. The class uses no
    /// OAuth token and no cookies.
    pub fn new(
        job_type: JobType,
        url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
        auth_data: DMAuth,
        server_url: &str,
        callback: UploadCompleteCallbackDeprecated,
        system: Rc<dyn ReportingSystem>,
        hooks: Box<dyn ReportingJobHooks>,
    ) -> Self {
        Self {
            base: JobConfigurationBase::new(job_type, auth_data, None, false),
            system,
            url_loader_factory,
            hooks: RefCell::new(hooks),
            payload: RefCell::new(Dict::new()),
            context: RefCell::new(None),
            callback: Some(callback),
            server_url: server_url.to_owned(),
        }
    }

    /// Sets `context_`, which the next [`Self::get_payload`] merges into the payload.
    pub fn set_context(&self, context: Option<Dict>) {
        *self.context.borrow_mut() = context;
    }

    /// The payload as it is now, for the subclass and for tests.
    pub fn payload(&self) -> Dict {
        self.payload.borrow().clone()
    }

    /// `GetPayload()`: merges the context into the payload, lets the hooks change
    /// it, and returns it as compact JSON. It records the payload size.
    fn get_payload_internal(&self) -> Vec<u8> {
        // Move the context keys to the payload.
        let context = self.context.borrow_mut().take();
        if let Some(context) = context {
            merge_dict(&mut self.payload.borrow_mut(), context);
        }

        // Let the subclass change the payload if it needs to.
        self.hooks
            .borrow_mut()
            .update_payload_before_get_internal(&mut self.payload.borrow_mut());

        let payload_string = Value::Dict(self.payload.borrow().clone()).to_json();
        self.system.histograms().record(
            PAYLOAD_SIZE_HISTOGRAM,
            i64::try_from(payload_string.len()).unwrap_or(i64::MAX),
        );
        payload_string.into_bytes()
    }

    /// `GetURL(last_error)`: the server URL. The URL does not depend on the last error.
    pub fn get_url(&self, _last_error: i32) -> GURL {
        GURL::from_bytes(&Url::default(), self.server_url.as_bytes())
    }

    /// `OnURLLoadComplete()`: maps the network result to a status, parses the
    /// body as JSON, and calls the callback. The callback runs once: a second
    /// completion does nothing.
    fn on_url_load_complete_internal(
        &mut self,
        net_error: i32,
        response_code: i32,
        response_body: &[u8],
    ) {
        // The response is parsed even if the code is not a success, since the body
        // may hold an error message. Invalid UTF-8 is not JSON.
        let response = std::str::from_utf8(response_body)
            .ok()
            .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS));

        // Map the network error and the response code to a status.
        let status = if net_error != NET_OK {
            DeviceManagementStatus::DmStatusRequestFailed
        } else {
            match response_code {
                DeviceManagementService::SUCCESS => DeviceManagementStatus::DmStatusSuccess,
                DeviceManagementService::INVALID_ARGUMENT => {
                    DeviceManagementStatus::DmStatusRequestInvalid
                }
                DeviceManagementService::INVALID_AUTH_COOKIE_OR_DM_TOKEN => {
                    DeviceManagementStatus::DmStatusServiceManagementTokenInvalid
                }
                DeviceManagementService::DEVICE_MANAGEMENT_NOT_ALLOWED => {
                    DeviceManagementStatus::DmStatusServiceManagementNotSupported
                }
                // Every unknown 5xx code is temporary. Any other unknown code is an
                // HTTP error that needs more time to recover.
                500..=599 => DeviceManagementStatus::DmStatusTemporaryUnavailable,
                _ => DeviceManagementStatus::DmStatusHttpStatusError,
            }
        };

        let response_dict = match response {
            Some(Value::Dict(dict)) => Some(dict),
            _ => None,
        };
        if let Some(callback) = self.callback.take() {
            callback(status, response_code, response_dict);
        }
    }

    /// `InitializePayloadWithDeviceInfo`: sets the `device` dictionary, and then
    /// initializes the rest of the payload with the browser information.
    pub fn initialize_payload_with_device_info(
        &mut self,
        dm_token: &str,
        client_id: &str,
        network_name_cache: Option<&NetworkNameCache>,
    ) {
        let device = DeviceDictionaryBuilder::build_device_dictionary(
            dm_token,
            client_id,
            network_name_cache,
            self.system.as_ref(),
        );
        self.payload
            .borrow_mut()
            .insert(DEVICE_KEY.to_owned(), Value::Dict(device));
        self.initialize_payload(true);
    }

    /// `InitializePayloadWithoutDeviceInfo`: the payload without the `device`
    /// dictionary, and without the machine user.
    pub fn initialize_payload_without_device_info(&mut self) {
        self.initialize_payload(false);
    }

    /// `InitializePayload`: adds the API key parameter, and the browser dictionary.
    fn initialize_payload(&mut self, include_device_info: bool) {
        let api_key = self.system.api_key();
        self.base.add_parameter("key", &api_key);
        let browser = BrowserDictionaryBuilder::build_browser_dictionary(
            include_device_info,
            self.system.as_ref(),
        );
        self.payload
            .borrow_mut()
            .insert(BROWSER_KEY.to_owned(), Value::Dict(browser));
    }
}

impl JobConfiguration for ReportingJobConfigurationBase {
    fn get_type(&self) -> JobType {
        self.base.get_type()
    }

    fn get_auth(&self) -> &DMAuth {
        self.base.get_auth()
    }

    fn get_query_params(&self) -> &ParameterMap {
        self.base.get_query_params()
    }

    fn get_resource_request(&self, bypass_proxy: bool, last_error: i32) -> ResourceRequest {
        self.base
            .get_resource_request(&self.get_url(last_error), bypass_proxy)
    }

    fn get_url_loader_factory(&self) -> Rc<dyn SharedUrlLoaderFactory> {
        self.url_loader_factory.clone()
    }

    fn on_url_load_complete(&mut self, net_error: i32, response_code: i32, response_body: &[u8]) {
        self.on_url_load_complete_internal(net_error, response_code, response_body);
    }

    fn get_payload(&self) -> Vec<u8> {
        self.get_payload_internal()
    }

    fn get_content_type(&self) -> String {
        self.base.get_content_type()
    }

    fn is_expected_response_mime_type(&self, mime_type: &[u8]) -> bool {
        if self
            .system
            .features()
            .is_enabled(&REPORTING_ACCEPT_EXPECTED_MIME_TYPE_FROM_PROXY)
            && mime_type == JSON_MIME_TYPE
        {
            return true;
        }
        self.base.is_expected_response_mime_type(mime_type)
    }

    fn are_cookies_used(&self) -> bool {
        self.base.are_cookies_used()
    }

    fn get_traffic_annotation_tag(&self) -> NetworkTrafficAnnotationTag {
        self.base.get_traffic_annotation_tag()
    }

    fn should_record_uma(&self) -> bool {
        self.base.should_record_uma()
    }

    fn get_uma_name(&self) -> String {
        debug_assert!(self.should_record_uma());
        let uma_string = self.hooks.borrow().get_uma_string();
        uma_string + get_job_type_as_string(self.get_type())
    }

    fn should_retry(&mut self, response_code: i32, response_body: &[u8]) -> RetryMethod {
        // A request that was not processed at all is not sent again.
        if response_code != DeviceManagementService::SUCCESS {
            return RetryMethod::NoRetry;
        }
        // The subclass decides whether a part of the message is retried.
        self.hooks
            .borrow_mut()
            .should_retry_internal(response_code, response_body)
    }

    fn on_before_retry(&mut self, response_code: i32, response_body: &[u8]) {
        // An unsuccessful request is not retried.
        if response_code != DeviceManagementService::SUCCESS {
            return;
        }
        self.hooks
            .borrow_mut()
            .on_before_retry_internal(response_code, response_body);
    }

    fn get_timeout_duration(&self) -> Option<TimeDelta> {
        self.base.get_timeout_duration()
    }
}
