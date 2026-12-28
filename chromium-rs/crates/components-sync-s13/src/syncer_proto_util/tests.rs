// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `syncer_proto_util`, from `syncer_proto_util_unittest.cc`.
//!
//! The C++ tests use `FakeConnectionManager`, which is in
//! `components/sync/test` and is in no slice. [`FakeTransport`] covers the
//! parts of `FakeConnectionManager::PostBuffer` that these tests reach: the
//! request checks, the access token checks, the failure countdown, and a
//! GetUpdates response. Other message types get a network error.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_proto::components::sync::protocol::client_debug_info::DebugInfo;
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::sync::{
    ChipBag, ClientToServerMessage, ClientToServerMessage_Contents, ClientToServerResponse,
    ClientToServerResponse_Error,
};
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_Action, SyncEnums_ErrorType,
};
use chromium_proto::wire::Message;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::data_type::{get_specifics_field_number_from_data_type, DataTypeSet};
use components_sync_base_2::DataType;
use components_sync_s1::base::features::SYNC_USE_PROPAGATED_ACCESS_TOKEN;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s12::cycle::sync_cycle_context::SyncCycleContext;
use components_sync_s12::data_type_registry::DataTypeRegistry;
use components_sync_s2::engine::sync_protocol_error::{
    ClientAction, SyncProtocolError, SyncProtocolErrorType,
};
use components_sync_s3::engine::cryptographer::{CrossUserSharingAuthEncryptedData, Cryptographer};
use components_sync_s3::engine::nudge_handler::NudgeHandler;
use components_sync_s3::engine::sync_access_token_fetcher::SyncAccessTokenFetcher;
use components_sync_s5::debug_info_getter::DebugInfoGetter;
use components_sync_s7::engine::net::server_connection_manager::{
    HttpResponse, PostBufferTransport, ServerConnectionCode, ServerConnectionManager,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use net_http_s1::http_status_code::HttpStatusCode;
use services_on_device_model_s3::sync_cycle::{Delegate, SyncCycle};

use super::SyncerProtoUtil;
use super::{convert_error_pb_to_sync_protocol_error, get_types_to_migrate};

/// `ERR_FAILED`.
const ERR_FAILED: i32 = -2;

/// The token that the fake server accepts.
const VALID_ACCESS_TOKEN: &str = "AccessToken";

/// The time of the fake server, which is also the time of the clock.
fn fake_now() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_hours(24)
}

/// A clock that always shows [`fake_now`].
#[derive(Debug, Default)]
struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> Time {
        fake_now()
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

/// `HttpResponse::ForSuccessForTest`.
fn success_response() -> HttpResponse {
    HttpResponse {
        server_status: ServerConnectionCode::ServerConnectionOk,
        net_error_code: 0,
        http_status_code: HttpStatusCode::HTTP_OK.0,
        content_length: 0,
    }
}

/// `HttpResponse::ForHttpStatusCode`.
fn http_error_response(code: i32) -> HttpResponse {
    HttpResponse {
        server_status: if code == HttpStatusCode::HTTP_UNAUTHORIZED.0 {
            ServerConnectionCode::SyncAuthError
        } else {
            ServerConnectionCode::SyncServerError
        },
        net_error_code: 0,
        http_status_code: code,
        content_length: 0,
    }
}

/// `HttpResponse::ForNetError`.
fn net_error_response(code: i32) -> HttpResponse {
    HttpResponse {
        server_status: ServerConnectionCode::ConnectionUnavailable,
        net_error_code: code,
        http_status_code: 0,
        content_length: 0,
    }
}

/// `IsAccessTokenInfoValid` of the fake: a token that is not empty and does
/// not expire before the fake server's time.
fn is_access_token_info_valid(info: &AccessTokenInfo) -> bool {
    !info.token.is_empty() && info.expiration_time > fake_now()
}

/// The transport of the tests, from `FakeConnectionManager::PostBuffer`.
#[derive(Debug, Default)]
struct FakeTransport {
    /// Counts the posts down to a failure. Fails when it reaches zero, as the
    /// C++ `countdown_to_postbuffer_fail_` does. Shared with the test, which
    /// sets it.
    countdown_to_postbuffer_fail: Rc<Cell<i32>>,
}

impl PostBufferTransport for FakeTransport {
    fn post_buffer(
        &mut self,
        buffer_in: &[u8],
        buffer_out: &mut Vec<u8>,
        access_token_info: &AccessTokenInfo,
    ) -> HttpResponse {
        let Ok(post) = ClientToServerMessage::decode(buffer_in) else {
            return net_error_response(ERR_FAILED);
        };
        if !post.has_protocol_version() || !post.has_api_key() || !post.has_bag_of_chips() {
            return net_error_response(ERR_FAILED);
        }
        if !is_access_token_info_valid(access_token_info) {
            return http_error_response(HttpStatusCode::HTTP_UNAUTHORIZED.0);
        }
        if access_token_info.token != VALID_ACCESS_TOKEN {
            // The server-side auth check fails.
            return http_error_response(HttpStatusCode::HTTP_UNAUTHORIZED.0);
        }
        let countdown = self.countdown_to_postbuffer_fail.get() - 1;
        self.countdown_to_postbuffer_fail.set(countdown);
        if countdown == 0 {
            return http_error_response(HttpStatusCode::HTTP_BAD_REQUEST.0);
        }
        if post.message_contents() != ClientToServerMessage_Contents::GET_UPDATES {
            // Only GetUpdates is answered by this fake.
            return net_error_response(ERR_FAILED);
        }
        let response = ClientToServerResponse {
            error_code: Some(SyncEnums_ErrorType::SUCCESS),
            store_birthday: Some(String::new()),
            ..ClientToServerResponse::default()
        };
        *buffer_out = response.encode();
        success_response()
    }
}

/// `NudgeHandler` that does nothing, for the registry of the context.
#[derive(Debug, Default)]
struct NoNudges;

impl NudgeHandler for NoNudges {
    fn nudge_for_initial_download(&mut self, _data_type: DataType) {}

    fn nudge_for_commit(&mut self, _data_type: DataType) {}

    fn set_has_pending_invalidations(&mut self, _data_type: DataType, _has_pending: bool) {}
}

/// `Cryptographer` with no keys: nothing is encrypted or decrypted.
#[derive(Debug, Default)]
struct NoKeysCryptographer;

impl Cryptographer for NoKeysCryptographer {
    fn can_encrypt(&self) -> bool {
        false
    }

    fn can_decrypt(&self, _encrypted: &EncryptedData) -> bool {
        false
    }

    fn get_primary_encryption_key_name(&self) -> String {
        String::new()
    }

    fn encrypt_string(&self, _decrypted: &[u8], _encrypted: &mut EncryptedData) -> bool {
        false
    }

    fn decrypt_to_bytes(&self, _encrypted: &EncryptedData, _decrypted: &mut Vec<u8>) -> bool {
        false
    }

    fn auth_encrypt_for_cross_user_sharing(
        &self,
        _plaintext: &[u8],
        _recipient_public_key: &[u8],
    ) -> Option<CrossUserSharingAuthEncryptedData> {
        None
    }

    fn auth_decrypt_for_cross_user_sharing(
        &self,
        _encrypted_data: &[u8],
        _sender_public_key: &[u8],
        _recipient_key_version: u32,
    ) -> Option<Vec<u8>> {
        None
    }
}

/// The SHA-1 of the tests, from `crypto_s1::reference`. Only SHA-1 is used by
/// the tests of this module; MD5 and HMAC are not.
#[derive(Debug, Default)]
struct Sha1Primitives;

/// A SHA-1 state that collects its input.
#[derive(Clone)]
struct Sha1State {
    data: Vec<u8>,
}

impl HashState for Sha1State {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        crypto_s1::reference::digest(crypto_s1::reference::Alg::Sha1, &self.data)
    }

    fn digest_size(&self) -> usize {
        20
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

impl ObsoletePrimitives for Sha1Primitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(Sha1State { data: Vec::new() })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}

/// `DebugInfoGetter` with no debug info.
#[derive(Debug, Default)]
struct NoDebugInfo;

impl DebugInfoGetter for NoDebugInfo {
    fn get_debug_info(&self) -> DebugInfo {
        DebugInfo::default()
    }

    fn clear_debug_info(&mut self) {}
}

/// `SyncAccessTokenFetcher` that never answers.
#[derive(Debug, Default)]
struct NoTokenFetcher;

impl SyncAccessTokenFetcher for NoTokenFetcher {
    fn fetch_access_token(&mut self, _callback: Box<dyn FnOnce(AccessTokenInfo)>) {}
}

/// The objects that a [`SyncCycleContext`] borrows, owned by the test.
struct Harness {
    scm: ServerConnectionManager<FakeTransport>,
    /// `FailNextPostBufferToPathCall` sets this.
    countdown_to_postbuffer_fail: Rc<Cell<i32>>,
    debug_info: NoDebugInfo,
    token_fetcher: NoTokenFetcher,
    registry: Rc<RefCell<DataTypeRegistry>>,
}

impl Harness {
    /// A harness whose connection manager has the features `features`.
    fn new(features: FeatureList) -> Self {
        let clock: Rc<dyn Clock> = Rc::new(FixedClock);
        let nudge_handler: Rc<RefCell<dyn NudgeHandler>> = Rc::new(RefCell::new(NoNudges));
        let registry = DataTypeRegistry::new(
            nudge_handler,
            Arc::new(CancelationSignal::new()),
            Rc::new(NoKeysCryptographer),
            Rc::new(Sha1Primitives),
            DataTypeSet::default(),
            PassphraseType::ImplicitPassphrase,
            Histograms::default(),
            Rc::clone(&clock),
        );
        let countdown_to_postbuffer_fail = Rc::new(Cell::new(0));
        let transport = FakeTransport {
            countdown_to_postbuffer_fail: Rc::clone(&countdown_to_postbuffer_fail),
        };
        Self {
            scm: ServerConnectionManager::new(transport, features, clock),
            countdown_to_postbuffer_fail,
            debug_info: NoDebugInfo,
            token_fetcher: NoTokenFetcher,
            registry,
        }
    }

    /// The context of the C++ fixture, with no listeners and an empty birthday.
    fn context(&mut self) -> SyncCycleContext<'_, FakeTransport> {
        SyncCycleContext::new(
            &mut self.scm,
            Rc::new(components_sync_s3::base::extensions_activity::ExtensionsActivity::new()),
            Vec::new(),
            &mut self.debug_info,
            Rc::clone(&self.registry),
            "",
            "",
            b"",
            TimeDelta::from_secs(1),
            "",
            &mut self.token_fetcher,
        )
    }
}

/// `GetSpecificsFieldNumberFromDataType`, with -1 for a type that has none.
fn field_number(data_type: DataType) -> i32 {
    get_specifics_field_number_from_data_type(data_type).unwrap_or(-1)
}

/// The message of the C++ `PostAndProcessHeaders` tests, with the fields that
/// `FakeConnectionManager` needs.
fn get_updates_message() -> ClientToServerMessage {
    let mut msg = ClientToServerMessage::default();
    SyncerProtoUtil::set_protocol_version(&mut msg);
    msg.share = Some("required".to_string());
    msg.message_contents = Some(ClientToServerMessage_Contents::GET_UPDATES);
    msg.get_updates = Some(Default::default());
    msg.api_key = Some("api_key".to_string());
    msg.bag_of_chips = Some(Default::default());
    msg
}

/// The protocol error of a response, with the context of the test.
fn protocol_error(
    context: &mut SyncCycleContext<'_, FakeTransport>,
    response: &ClientToServerResponse,
) -> components_sync_s2::engine::sync_protocol_error::SyncProtocolError {
    SyncerProtoUtil::get_protocol_error_from_response(response, context)
}

#[test]
fn get_types_to_migrate_gives_the_migrated_types_without_nigori() {
    let mut response = ClientToServerResponse::default();
    response
        .migrated_data_type_id
        .push(field_number(DataType::Bookmarks));
    response
        .migrated_data_type_id
        .push(field_number(DataType::HistoryDeleteDirectives));
    response
        .migrated_data_type_id
        .push(field_number(DataType::Nigori));
    response.migrated_data_type_id.push(-1);
    assert_eq!(
        get_types_to_migrate(&response),
        DataTypeSet::from_iter([DataType::Bookmarks, DataType::HistoryDeleteDirectives])
    );
}

#[test]
fn convert_error_pb_to_sync_protocol_error_gives_the_data_types() {
    let error_pb = ClientToServerResponse_Error {
        error_type: Some(SyncEnums_ErrorType::THROTTLED),
        error_data_type_ids: vec![
            field_number(DataType::Bookmarks),
            field_number(DataType::HistoryDeleteDirectives),
            -1,
        ],
        ..ClientToServerResponse_Error::default()
    };
    let error = convert_error_pb_to_sync_protocol_error(&error_pb);
    assert_eq!(
        error.error_data_types,
        DataTypeSet::from_iter([DataType::Bookmarks, DataType::HistoryDeleteDirectives])
    );
}

#[test]
fn verify_response_birthday() {
    let mut harness = Harness::new(FeatureList::default());
    let mut context = harness.context();
    // Both sides empty.
    assert!(context.birthday().is_empty());
    let mut response = ClientToServerResponse {
        error_code: Some(SyncEnums_ErrorType::SUCCESS),
        ..ClientToServerResponse::default()
    };
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::NotMyBirthday);
    assert_eq!(error.action, ClientAction::DisableSyncOnClient);

    // Remote set, local empty.
    response.store_birthday = Some("flan".to_string());
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::SyncSuccess);
    assert_eq!(error.action, ClientAction::UnknownAction);
    assert_eq!(context.birthday(), "flan");

    // Remote empty, local set.
    response.store_birthday = None;
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::SyncSuccess);
    assert_eq!(error.action, ClientAction::UnknownAction);
    assert_eq!(context.birthday(), "flan");

    // Doesn't match.
    response.store_birthday = Some("meat".to_string());
    response.error_code = Some(SyncEnums_ErrorType::NOT_MY_BIRTHDAY);
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::NotMyBirthday);
    assert_eq!(error.action, ClientAction::DisableSyncOnClient);

    // Doesn't match, and CLIENT_DATA_OBSOLETE is set.
    response.error_code = Some(SyncEnums_ErrorType::CLIENT_DATA_OBSOLETE);
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::ClientDataObsolete);
    assert_eq!(error.action, ClientAction::ResetLocalSyncData);
}

#[test]
fn verify_disabled_by_admin() {
    let mut harness = Harness::new(FeatureList::default());
    let mut context = harness.context();
    context.set_birthday("flan");
    // No error code.
    let mut response = ClientToServerResponse {
        error_code: Some(SyncEnums_ErrorType::SUCCESS),
        ..ClientToServerResponse::default()
    };
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::SyncSuccess);
    assert_eq!(error.action, ClientAction::UnknownAction);

    // An error code, but not disabled.
    response.error_code = Some(SyncEnums_ErrorType::NOT_MY_BIRTHDAY);
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::NotMyBirthday);
    assert_ne!(error.action, ClientAction::UnknownAction);

    // An error code, and disabled by the admin.
    response.error_code = Some(SyncEnums_ErrorType::DISABLED_BY_ADMIN);
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::DisabledByAdmin);
    assert_eq!(error.action, ClientAction::StopSyncForDisabledAccount);
}

#[test]
fn verify_upgrade_client() {
    let mut harness = Harness::new(FeatureList::default());
    let mut context = harness.context();
    assert!(context.birthday().is_empty());
    let response = ClientToServerResponse {
        error_code: Some(SyncEnums_ErrorType::SUCCESS),
        error: Some(ClientToServerResponse_Error {
            error_type: Some(SyncEnums_ErrorType::THROTTLED),
            action: Some(SyncEnums_Action::UPGRADE_CLIENT),
            error_description: Some("Legacy client needs to be upgraded.".to_string()),
            ..ClientToServerResponse_Error::default()
        }),
        ..ClientToServerResponse::default()
    };
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::Throttled);
    assert_eq!(error.action, ClientAction::UpgradeClient);
}

#[test]
fn verify_encryption_obsolete() {
    let mut harness = Harness::new(FeatureList::default());
    let mut context = harness.context();
    let response = ClientToServerResponse {
        error_code: Some(SyncEnums_ErrorType::ENCRYPTION_OBSOLETE),
        store_birthday: Some("flan".to_string()),
        ..ClientToServerResponse::default()
    };
    let error = protocol_error(&mut context, &response);
    assert_eq!(error.error_type, SyncProtocolErrorType::EncryptionObsolete);
    assert_eq!(error.action, ClientAction::DisableSyncOnClient);
}

#[test]
fn post_and_process_headers() {
    let mut features = FeatureList::default();
    features.set_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN, false);
    let msg = get_updates_message();
    let mut response = ClientToServerResponse::default();
    let histograms = Histograms::default();
    let mut harness = Harness::new(features.clone());
    harness.scm.set_access_token_info(AccessTokenInfo::new(
        VALID_ACCESS_TOKEN.to_string(),
        fake_now() + TimeDelta::from_hours(1),
        String::new(),
    ));
    // FailNextPostBufferToPathCall.
    harness.countdown_to_postbuffer_fail.set(1);
    let get_updates = i64::from(ClientToServerMessage_Contents::GET_UPDATES.0);

    assert!(!SyncerProtoUtil::post_and_process_headers(
        &mut harness.scm,
        &features,
        &histograms,
        &msg,
        &mut response,
        &AccessTokenInfo::default(),
    ));
    assert_eq!(
        histograms.count("Sync.PostedClientToServerMessage", get_updates),
        1
    );

    assert!(SyncerProtoUtil::post_and_process_headers(
        &mut harness.scm,
        &features,
        &histograms,
        &msg,
        &mut response,
        &AccessTokenInfo::default(),
    ));
    assert_eq!(
        histograms.count("Sync.PostedClientToServerMessage", get_updates),
        2
    );
}

#[test]
fn post_and_process_headers_with_propagated_token() {
    let mut features = FeatureList::default();
    features.set_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN, true);
    let msg = get_updates_message();
    let mut response = ClientToServerResponse::default();
    let histograms = Histograms::default();
    let mut harness = Harness::new(features.clone());

    // An empty token fails with an auth error.
    assert!(!SyncerProtoUtil::post_and_process_headers(
        &mut harness.scm,
        &features,
        &histograms,
        &msg,
        &mut response,
        &AccessTokenInfo::default(),
    ));

    // A valid token succeeds.
    let valid_token = AccessTokenInfo::new(
        VALID_ACCESS_TOKEN.to_string(),
        fake_now() + TimeDelta::from_hours(1),
        String::new(),
    );
    assert!(SyncerProtoUtil::post_and_process_headers(
        &mut harness.scm,
        &features,
        &histograms,
        &msg,
        &mut response,
        &valid_token,
    ));
    assert_eq!(
        harness.scm.server_status(),
        ServerConnectionCode::ServerConnectionOk
    );
}

/// A `SyncCycle` delegate that ignores every call.
struct NoDelegate;

impl Delegate for NoDelegate {
    fn on_throttled(&self, _throttle_duration: TimeDelta) {}
    fn on_types_throttled(&self, _types: DataTypeSet, _throttle_duration: TimeDelta) {}
    fn on_types_backed_off(&self, _types: DataTypeSet) {}
    fn is_any_throttle_or_backoff(&self) -> bool {
        false
    }
    fn on_received_poll_interval_update(&self, _new_interval: TimeDelta) {}
    fn on_received_custom_nudge_delays(&self, _nudge_delays: &BTreeMap<DataType, TimeDelta>) {}
    fn on_sync_protocol_error(&self, _sync_protocol_error: &SyncProtocolError) {}
    fn on_received_migration_request(&self, _types: DataTypeSet) {}
    fn on_received_quota_params_for_extension_types(
        &self,
        _max_tokens: Option<i32>,
        _refill_interval: Option<TimeDelta>,
        _depleted_quota_nudge_delay: Option<TimeDelta>,
    ) {
    }
}

/// The bag of chips of a response is sent back in the next message, byte for
/// byte. A response without one keeps the last.
#[test]
fn bag_of_chips_round_trip() {
    let mut harness = Harness::new(FeatureList::default());
    let mut context = harness.context();
    context.set_birthday("birthday");
    let mut cycle = SyncCycle::new(&mut context, &NoDelegate, AccessTokenInfo::default());

    // The bytes are not UTF-8.
    let chips = ChipBag {
        server_chips: Some(vec![0xff, 0x00, 0xc3, 0x28]),
        ..ChipBag::default()
    };
    let with_chips = ClientToServerResponse {
        error_code: Some(SyncEnums_ErrorType::SUCCESS),
        new_bag_of_chips: Some(chips.clone()),
        ..ClientToServerResponse::default()
    };
    let without_chips = ClientToServerResponse {
        error_code: Some(SyncEnums_ErrorType::SUCCESS),
        ..ClientToServerResponse::default()
    };
    for response in [&with_chips, &without_chips] {
        SyncerProtoUtil::handle_client_to_server_message_response(response, &mut cycle, None);
        assert_eq!(cycle.context().bag_of_chips(), chips.encode());

        let mut msg = get_updates_message();
        SyncerProtoUtil::add_required_fields_to_client_to_server_message(
            &cycle, "api_key", &mut msg,
        );
        assert_eq!(msg.bag_of_chips, Some(chips.clone()));
    }
}
