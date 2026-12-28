// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/setup/host_starter_base_unittest.cc`.
//!
//! The C++ tests run the starter on a task environment and wait for its
//! completion callback. Here the queues of the daemon controller and the fake
//! Gaia network are run until nothing is left to do.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_optimization_guide_s9::gaia_oauth_client::{
    GaiaOAuthEnvironment, OAuthRequest, OAuthResponse, OAuthUrls,
};
use google_apis_gaia_s1::google_api_keys::ApiKeyCache;
use remoting_host_s1::host_config::{
    HOST_ID_CONFIG_PATH, HOST_NAME_CONFIG_PATH, HOST_OWNER_CONFIG_PATH,
    OAUTH_REFRESH_TOKEN_CONFIG_PATH, SERVICE_ACCOUNT_CONFIG_PATH,
};
use remoting_host_s3::setup::host_starter::{HostStarterParams, HostStarterResult};
use remoting_host_s6::setup::daemon_controller::{
    AsyncResult, BoolCallback, CompletionCallback, DaemonController, Delegate, State,
    UsageStatsConsent,
};
use url_parse_s1::gurl;

use super::{HostStarterBase, HostStarterKeyPair, HostStarterVariant};

// Response for spoofing Gaia calls.
const ACCESS_TOKEN: &str = "LEGIT_ACCESS_TOKEN";
const REFRESH_TOKEN: &str = "LEGIT_REFRESH_TOKEN";
const GET_TOKENS_RESPONSE: &str = r#"{
            "refresh_token": "LEGIT_REFRESH_TOKEN",
            "access_token": "LEGIT_ACCESS_TOKEN",
            "expires_in": 3600,
            "token_type": "Bearer"
         }"#;
const GET_USER_EMAIL_RESPONSE_FOR_SERVICE_ACCOUNT: &str = r#"{"email": "robot@chromoting.com"}"#;

// Known values for testing config file generation.
const TEST_USER_EMAIL: &str = "user@test.com";
const TEST_ROBOT_EMAIL: &str = "robot@chromoting.com";
const TEST_ROBOT_AUTH_CODE: &str = "robot_auth_code";
const TEST_DIRECTORY_ID: &str = "test_directory_id";
const TEST_MACHINE_NAME: &str = "test_machine_name";

const TEST_CONFIG_VALUE_PATH: &str = "test_config_value";
const TEST_CONFIG_VALUE: &str = "so_much_value";

/// The state of the fake daemon, which the delegate and the test share.
struct DaemonFakeState {
    stop_called: bool,
    state: State,
    result_for_config_and_start: AsyncResult,
    config: Dict,
}

impl Default for DaemonFakeState {
    fn default() -> Self {
        Self {
            stop_called: false,
            state: State::Stopped,
            result_for_config_and_start: AsyncResult::Ok,
            config: Dict::default(),
        }
    }
}

/// `TestDaemonControllerDelegate`.
struct TestDaemonControllerDelegate {
    shared: Rc<RefCell<DaemonFakeState>>,
}

impl Delegate for TestDaemonControllerDelegate {
    fn get_state(&mut self) -> State {
        self.shared.borrow().state
    }

    fn get_config(&mut self) -> Option<Dict> {
        Some(self.shared.borrow().config.clone())
    }

    fn check_permission(&mut self, _it2me: bool, _callback: BoolCallback) {
        panic!("Unexpected call to CheckPermission()");
    }

    fn set_config_and_start(&mut self, config: Dict, _consent: bool, done: CompletionCallback) {
        let result = {
            let mut shared = self.shared.borrow_mut();
            shared.config = config;
            shared.state = State::Started;
            shared.result_for_config_and_start
        };
        done(result);
    }

    fn update_config(&mut self, _config: Dict, _done: CompletionCallback) {
        panic!("Unexpected call to UpdateConfig()");
    }

    fn stop(&mut self, done: CompletionCallback) {
        {
            let mut shared = self.shared.borrow_mut();
            shared.stop_called = true;
            shared.state = State::Stopped;
        }
        done(AsyncResult::Ok);
    }

    fn get_usage_stats_consent(&mut self) -> UsageStatsConsent {
        panic!("Unexpected call to GetUsageStatsConsent()");
    }

    fn is_privileged(&self) -> bool {
        true
    }

    fn is_multi_process(&self) -> bool {
        false
    }
}

/// The values that the test starter reads and writes: `TestHostStarter`'s
/// members.
struct StarterValues {
    user_access_token: String,
    error_message: String,
    api_access_token: String,
    directory_id: String,
    owner_account_email: String,
    service_account_email: String,
    robot_authorization_code: String,
}

impl Default for StarterValues {
    fn default() -> Self {
        Self {
            user_access_token: String::new(),
            error_message: String::new(),
            api_access_token: ACCESS_TOKEN.to_string(),
            directory_id: TEST_DIRECTORY_ID.to_string(),
            owner_account_email: TEST_USER_EMAIL.to_string(),
            service_account_email: TEST_ROBOT_EMAIL.to_string(),
            robot_authorization_code: TEST_ROBOT_AUTH_CODE.to_string(),
        }
    }
}

/// The network of the tests. Gaia answers the token and user-info requests once
/// the service account is configured, as `TestURLLoaderFactory` does in C++.
/// Other requests fail. Delayed tasks wait until the test runs them.
struct FakeGaia {
    urls: OAuthUrls,
    clock: Rc<dyn Clock>,
    configured: Cell<bool>,
    delayed_tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl FakeGaia {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            urls: OAuthUrls {
                oauth2_token_url: gurl("https://oauth2.example.test/token"),
                oauth_user_info_url: gurl("https://openidconnect.example.test/userinfo"),
                oauth2_token_info_url: gurl("https://oauth2.example.test/tokeninfo"),
                account_capabilities_batch_get_url: gurl(
                    "https://accountcapabilities.example.test/batchGet",
                ),
            },
            clock: Rc::new(TestClock::default()),
            configured: Cell::new(false),
            delayed_tasks: RefCell::new(Vec::new()),
        })
    }

    /// `ConfigureGaiaResponseForServiceAccount()`.
    fn configure_service_account(&self) {
        self.configured.set(true);
    }

    fn answer(&self, request: &OAuthRequest) -> OAuthResponse {
        if self.configured.get() {
            let body = if request.url == self.urls.oauth2_token_url {
                Some(GET_TOKENS_RESPONSE)
            } else if request.url == self.urls.oauth_user_info_url {
                Some(GET_USER_EMAIL_RESPONSE_FOR_SERVICE_ACCOUNT)
            } else {
                None
            };
            if let Some(body) = body {
                return OAuthResponse {
                    response_code: 200,
                    body: Some(body.as_bytes().to_vec()),
                };
            }
        }
        OAuthResponse {
            response_code: -1,
            body: None,
        }
    }

    /// Runs the delayed tasks. Returns true if there were any.
    fn run_delayed_tasks(&self) -> bool {
        let tasks: Vec<_> = self.delayed_tasks.borrow_mut().drain(..).collect();
        let ran = !tasks.is_empty();
        for task in tasks {
            task();
        }
        ran
    }
}

impl GaiaOAuthEnvironment for FakeGaia {
    fn urls(&self) -> &OAuthUrls {
        &self.urls
    }

    fn clock(&self) -> Rc<dyn Clock> {
        self.clock.clone()
    }

    fn post_delayed_task(&self, _delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.delayed_tasks.borrow_mut().push(task);
    }

    fn send(&self, request: OAuthRequest, on_complete: Box<dyn FnOnce(OAuthResponse)>) {
        on_complete(self.answer(&request));
    }
}

/// `TestHostStarter`: the subclass of the C++ test, as a variant of the base.
struct TestHostStarter {
    values: Rc<RefCell<StarterValues>>,
    gaia: Rc<FakeGaia>,
}

impl HostStarterVariant for TestHostStarter {
    fn retrieve_api_access_token(&self, base: &HostStarterBase) {
        let token = self.values.borrow().api_access_token.clone();
        if !token.is_empty() {
            self.register_new_host(base, Some(token));
        } else {
            // `HostStarterBase::RetrieveApiAccessToken()`.
            self.register_new_host(base, None);
        }
    }

    fn register_new_host(&self, base: &HostStarterBase, access_token: Option<String>) {
        // Set up the fake network so it will provide service account responses
        // rather than user account responses.
        self.gaia.configure_service_account();

        let (directory_id, owner_email, service_email, auth_code) = {
            let mut values = self.values.borrow_mut();
            values.user_access_token = access_token.unwrap_or_default();
            (
                values.directory_id.clone(),
                values.owner_account_email.clone(),
                values.service_account_email.clone(),
                values.robot_authorization_code.clone(),
            )
        };
        base.on_new_host_registered(&directory_id, &owner_email, &service_email, &auth_code);
    }

    fn remove_old_host_from_directory(
        &self,
        _base: &HostStarterBase,
        on_host_removed: Box<dyn FnOnce()>,
    ) {
        on_host_removed();
    }

    fn apply_config_values(&self, config: &mut Dict) {
        config.insert(
            TEST_CONFIG_VALUE_PATH.to_string(),
            Value::String(TEST_CONFIG_VALUE.to_string()),
        );
    }

    fn report_error(&self, error_message: &str, on_error_reported: Box<dyn FnOnce()>) {
        self.values.borrow_mut().error_message = error_message.to_string();
        on_error_reported();
    }
}

/// The key pair of the fake starter.
struct FakeKeyPair;

impl HostStarterKeyPair for FakeKeyPair {
    fn to_base64_string(&self) -> String {
        "PRIVATE_KEY".to_string()
    }

    fn get_public_key(&self) -> String {
        "PUBLIC_KEY".to_string()
    }
}

/// The API keys of the fake starter: none is configured.
struct FakeApiKeyCache;

impl ApiKeyCache for FakeApiKeyCache {
    fn has_api_key_configured(&self) -> bool {
        false
    }
    fn api_key(&self) -> &str {
        ""
    }
    fn api_key_non_stable(&self) -> &str {
        ""
    }
    fn api_key_remoting(&self) -> &str {
        ""
    }
    fn api_key_soda(&self) -> &str {
        ""
    }
    fn api_key_partial_translate(&self) -> &str {
        ""
    }
    fn api_key_sharing(&self) -> &str {
        ""
    }
    fn api_key_read_aloud(&self) -> &str {
        ""
    }
    fn api_key_fresnel(&self) -> &str {
        ""
    }
    fn api_key_boca(&self) -> &str {
        ""
    }
    fn api_key_cros_system_geo(&self) -> &str {
        ""
    }
    fn api_key_cros_chrome_geo(&self) -> &str {
        ""
    }
    fn cdm_server_certificate(&self) -> &str {
        ""
    }
    fn metrics_key(&self) -> &str {
        ""
    }
    fn has_oauth_client_configured(&self) -> bool {
        false
    }
    fn get_client_id(&self, _client: google_apis_gaia_s1::google_api_keys::OAuth2Client) -> &str {
        ""
    }
    fn get_client_secret(
        &self,
        _client: google_apis_gaia_s1::google_api_keys::OAuth2Client,
    ) -> &str {
        ""
    }
    fn is_google_chrome_api_key_used(&self) -> bool {
        false
    }
    fn set_api_key(&mut self, _api_key: &str) {}
    fn set_client_id(
        &mut self,
        _client: google_apis_gaia_s1::google_api_keys::OAuth2Client,
        _client_id: &str,
    ) {
    }
    fn set_client_secret(
        &mut self,
        _client: google_apis_gaia_s1::google_api_keys::OAuth2Client,
        _client_secret: &str,
    ) {
    }
}

/// The objects of one test, and the results that its callbacks give.
struct Fixture {
    daemon_state: Rc<RefCell<DaemonFakeState>>,
    values: Rc<RefCell<StarterValues>>,
    gaia: Rc<FakeGaia>,
    caller_queue: TaskQueue,
    daemon_controller: DaemonController,
    starter: Rc<HostStarterBase>,
    start_result: Rc<RefCell<Option<HostStarterResult>>>,
}

impl Fixture {
    fn new() -> Self {
        let daemon_state = Rc::new(RefCell::new(DaemonFakeState::default()));
        let values = Rc::new(RefCell::new(StarterValues::default()));
        let gaia = FakeGaia::new();
        let caller_queue = TaskQueue::default();
        let daemon_controller = DaemonController::new(
            caller_queue.clone(),
            Box::new(TestDaemonControllerDelegate {
                shared: daemon_state.clone(),
            }),
        );
        let variant = TestHostStarter {
            values: values.clone(),
            gaia: gaia.clone(),
        };
        let starter = HostStarterBase::new(
            Box::new(variant),
            gaia.clone(),
            daemon_controller.clone(),
            Rc::new(FakeKeyPair),
            Rc::new(FakeApiKeyCache),
        );
        Self {
            daemon_state,
            values,
            gaia,
            caller_queue,
            daemon_controller,
            starter,
            start_result: Rc::new(RefCell::new(None)),
        }
    }

    /// `GetCompletionCallback()`.
    fn completion_callback(&self) -> Box<dyn FnOnce(HostStarterResult)> {
        let start_result = self.start_result.clone();
        Box::new(move |result| {
            *start_result.borrow_mut() = Some(result);
        })
    }

    /// `RunUntilQuit()`: runs the queues and the fake network until nothing is
    /// left to do.
    fn run_until_quit(&self) {
        for _ in 0..1000 {
            self.caller_queue.run_until_idle();
            self.daemon_controller
                .delegate_task_runner()
                .run_until_idle();
            let ran = self.gaia.run_delayed_tasks();
            if !ran
                && self.caller_queue.pending_count() == 0
                && self
                    .daemon_controller
                    .delegate_task_runner()
                    .pending_count()
                    == 0
            {
                return;
            }
        }
    }

    /// `StartHost()`, then `RunUntilQuit()`.
    fn start_host(&self, params: HostStarterParams) {
        self.starter.start_host(params, self.completion_callback());
        self.run_until_quit();
    }

    fn start_result(&self) -> Option<HostStarterResult> {
        *self.start_result.borrow()
    }

    /// `GetConfig()` of the test delegate.
    fn config(&self) -> Dict {
        self.daemon_state.borrow().config.clone()
    }

    fn stop_called(&self) -> bool {
        self.daemon_state.borrow().stop_called
    }

    fn user_access_token(&self) -> String {
        self.values.borrow().user_access_token.clone()
    }

    fn error_message(&self) -> String {
        self.values.borrow().error_message.clone()
    }

    fn clear_api_access_token(&self) {
        self.values.borrow_mut().api_access_token.clear();
    }

    fn clear_directory_id(&self) {
        self.values.borrow_mut().directory_id.clear();
    }

    fn clear_owner_account_email(&self) {
        self.values.borrow_mut().owner_account_email.clear();
    }

    fn clear_service_account_email(&self) {
        self.values.borrow_mut().service_account_email.clear();
    }

    fn clear_robot_authorization_code(&self) {
        self.values.borrow_mut().robot_authorization_code.clear();
    }
}

/// The string at `path` of `config`, as the C++ `FindStr()`.
fn find_str(config: &Dict, path: &str) -> Option<String> {
    config.get(path).and_then(Value::as_str).map(str::to_string)
}

#[test]
fn start_host_using_oauth() {
    let fixture = Fixture::new();
    let params = HostStarterParams {
        pin: "123456".to_string(),
        name: TEST_MACHINE_NAME.to_string(),
        auth_code: "auth_me_dude".to_string(),
        redirect_url: "/redirect".to_string(),
        ..Default::default()
    };

    fixture.start_host(params);

    // Make sure the operation completed successfully.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::StartComplete)
    );

    // Verify the user access token was provided to the subclass and no errors
    // were reported.
    assert_eq!(fixture.user_access_token(), ACCESS_TOKEN);
    assert_eq!(fixture.error_message(), "");

    // Verify the configuration dict has the expected fields populated.
    let config = fixture.config();
    assert_eq!(
        find_str(&config, HOST_OWNER_CONFIG_PATH).as_deref(),
        Some(TEST_USER_EMAIL)
    );
    assert_eq!(
        find_str(&config, SERVICE_ACCOUNT_CONFIG_PATH).as_deref(),
        Some(TEST_ROBOT_EMAIL)
    );
    assert_eq!(
        find_str(&config, OAUTH_REFRESH_TOKEN_CONFIG_PATH).as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(
        find_str(&config, HOST_ID_CONFIG_PATH).as_deref(),
        Some(TEST_DIRECTORY_ID)
    );
    assert_eq!(
        find_str(&config, HOST_NAME_CONFIG_PATH).as_deref(),
        Some(TEST_MACHINE_NAME)
    );
    // Verify subclass value was applied.
    assert_eq!(
        find_str(&config, TEST_CONFIG_VALUE_PATH).as_deref(),
        Some(TEST_CONFIG_VALUE)
    );

    // Verify Stop() was not called.
    assert!(!fixture.stop_called());
}

#[test]
fn corp_code_path() {
    let fixture = Fixture::new();
    let params = HostStarterParams {
        username: TEST_USER_EMAIL.to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation completed successfully.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::StartComplete)
    );

    // Verify no user access token was provided and no errors were reported.
    assert_eq!(fixture.user_access_token(), "");
    assert_eq!(fixture.error_message(), "");

    // Verify the configuration dict has the expected fields populated.
    let config = fixture.config();
    assert_eq!(
        find_str(&config, HOST_OWNER_CONFIG_PATH).as_deref(),
        Some(TEST_USER_EMAIL)
    );
    assert_eq!(
        find_str(&config, SERVICE_ACCOUNT_CONFIG_PATH).as_deref(),
        Some(TEST_ROBOT_EMAIL)
    );
    assert_eq!(
        find_str(&config, OAUTH_REFRESH_TOKEN_CONFIG_PATH).as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(
        find_str(&config, HOST_ID_CONFIG_PATH).as_deref(),
        Some(TEST_DIRECTORY_ID)
    );
    // We use the value from GetHostname() if no name is provided.
    assert!(find_str(&config, HOST_NAME_CONFIG_PATH).is_some());
    // Verify subclass value was applied.
    assert_eq!(
        find_str(&config, TEST_CONFIG_VALUE_PATH).as_deref(),
        Some(TEST_CONFIG_VALUE)
    );

    // Verify Stop() was not called.
    assert!(!fixture.stop_called());
}

#[test]
fn cloud_code_path() {
    let fixture = Fixture::new();
    let params = HostStarterParams {
        owner_email: TEST_USER_EMAIL.to_string(),
        api_key: "API_KEY_FOR_TESTING".to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation completed successfully.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::StartComplete)
    );

    // Verify no user access token was provided and no errors were reported.
    assert_eq!(fixture.user_access_token(), "");
    assert_eq!(fixture.error_message(), "");

    // Verify the configuration dict has the expected fields populated.
    let config = fixture.config();
    assert_eq!(
        find_str(&config, HOST_OWNER_CONFIG_PATH).as_deref(),
        Some(TEST_USER_EMAIL)
    );
    assert_eq!(
        find_str(&config, SERVICE_ACCOUNT_CONFIG_PATH).as_deref(),
        Some(TEST_ROBOT_EMAIL)
    );
    assert_eq!(
        find_str(&config, OAUTH_REFRESH_TOKEN_CONFIG_PATH).as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(
        find_str(&config, HOST_ID_CONFIG_PATH).as_deref(),
        Some(TEST_DIRECTORY_ID)
    );
    // We use the value from GetHostname() if no name is provided.
    assert!(find_str(&config, HOST_NAME_CONFIG_PATH).is_some());
    // Verify subclass value was applied.
    assert_eq!(
        find_str(&config, TEST_CONFIG_VALUE_PATH).as_deref(),
        Some(TEST_CONFIG_VALUE)
    );

    // Verify Stop() was not called.
    assert!(!fixture.stop_called());
}

#[test]
fn legacy_cloud_code_path() {
    let fixture = Fixture::new();
    let params = HostStarterParams {
        owner_email: TEST_USER_EMAIL.to_string(),
        pin: "123456".to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation completed successfully.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::StartComplete)
    );

    // Verify no user access token was provided and no errors were reported.
    assert_eq!(fixture.user_access_token(), "");
    assert_eq!(fixture.error_message(), "");

    // Verify the configuration dict has the expected fields populated.
    let config = fixture.config();
    assert_eq!(
        find_str(&config, HOST_OWNER_CONFIG_PATH).as_deref(),
        Some(TEST_USER_EMAIL)
    );
    assert_eq!(
        find_str(&config, SERVICE_ACCOUNT_CONFIG_PATH).as_deref(),
        Some(TEST_ROBOT_EMAIL)
    );
    assert_eq!(
        find_str(&config, OAUTH_REFRESH_TOKEN_CONFIG_PATH).as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(
        find_str(&config, HOST_ID_CONFIG_PATH).as_deref(),
        Some(TEST_DIRECTORY_ID)
    );
    // We use the value from GetHostname() if no name is provided.
    assert!(find_str(&config, HOST_NAME_CONFIG_PATH).is_some());
    // Verify subclass value was applied.
    assert_eq!(
        find_str(&config, TEST_CONFIG_VALUE_PATH).as_deref(),
        Some(TEST_CONFIG_VALUE)
    );

    // Verify Stop() was not called.
    assert!(!fixture.stop_called());
}

#[test]
fn existing_host_is_stopped() {
    let fixture = Fixture::new();
    let params = HostStarterParams {
        owner_email: TEST_USER_EMAIL.to_string(),
        ..Default::default()
    };

    let mut initial_config = Dict::default();
    initial_config.insert(
        HOST_ID_CONFIG_PATH.to_string(),
        Value::String("old_crusty_host_id".to_string()),
    );
    fixture.daemon_state.borrow_mut().config = initial_config;

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation completed successfully.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::StartComplete)
    );

    // Verify no errors were reported.
    assert!(fixture.error_message().is_empty());

    // Verify Stop() was called.
    assert!(fixture.stop_called());
}

#[test]
fn corp_flow_with_mismatched_owner_email_value() {
    let fixture = Fixture::new();
    let params = HostStarterParams {
        owner_email: "PLACEHOLDER_VALUE".to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation completed successfully.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::StartComplete)
    );

    // Verify owner from the service was written to the config rather than the
    // placeholder value.
    let config = fixture.config();
    assert_eq!(
        find_str(&config, HOST_OWNER_CONFIG_PATH).as_deref(),
        Some(TEST_USER_EMAIL)
    );
}

#[test]
fn register_new_host_callback_does_not_provide_id() {
    let fixture = Fixture::new();
    fixture.clear_directory_id();

    let params = HostStarterParams {
        owner_email: TEST_USER_EMAIL.to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation failed for the expected reason.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::RegistrationError)
    );

    // Verify an error was reported.
    assert_ne!(fixture.error_message(), "");
}

#[test]
fn register_new_host_callback_provide_mismatched_id() {
    let fixture = Fixture::new();
    let params = HostStarterParams {
        id: "my-guid".to_string(),
        owner_email: TEST_USER_EMAIL.to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation failed for the expected reason.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::RegistrationError)
    );

    // Verify an error was reported.
    assert_ne!(fixture.error_message(), "");
}

#[test]
fn register_new_host_callback_does_not_provide_auth_code() {
    let fixture = Fixture::new();
    fixture.clear_robot_authorization_code();

    let params = HostStarterParams {
        owner_email: TEST_USER_EMAIL.to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation failed for the expected reason.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::RegistrationError)
    );

    // Verify an error was reported.
    assert_ne!(fixture.error_message(), "");
}

#[test]
fn register_new_host_callback_does_not_provide_owner_email() {
    let fixture = Fixture::new();
    fixture.clear_owner_account_email();

    let params = HostStarterParams {
        owner_email: TEST_USER_EMAIL.to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation completed successfully.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::StartComplete)
    );

    // Verify the owner email to be written to the config.
    let config = fixture.config();
    assert_eq!(
        find_str(&config, HOST_OWNER_CONFIG_PATH).as_deref(),
        Some(TEST_USER_EMAIL)
    );
}

#[test]
fn register_new_host_callback_does_not_provide_service_account() {
    let fixture = Fixture::new();
    fixture.clear_service_account_email();

    let params = HostStarterParams {
        owner_email: TEST_USER_EMAIL.to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation completed successfully.
    assert_eq!(
        fixture.start_result(),
        Some(HostStarterResult::StartComplete)
    );

    // Verify the expected service account was written to the config.
    let config = fixture.config();
    assert_eq!(
        find_str(&config, SERVICE_ACCOUNT_CONFIG_PATH).as_deref(),
        Some(TEST_ROBOT_EMAIL)
    );
}

#[test]
fn new_host_fails_to_start() {
    let fixture = Fixture::new();
    fixture
        .daemon_state
        .borrow_mut()
        .result_for_config_and_start = AsyncResult::Failed;

    let params = HostStarterParams {
        owner_email: TEST_USER_EMAIL.to_string(),
        ..Default::default()
    };

    // Run the non-OAuth codepath.
    fixture.clear_api_access_token();

    fixture.start_host(params);

    // Make sure the operation failed for the expected reason.
    assert_eq!(fixture.start_result(), Some(HostStarterResult::StartError));

    // Verify an error was reported.
    assert_ne!(fixture.error_message(), "");
}
