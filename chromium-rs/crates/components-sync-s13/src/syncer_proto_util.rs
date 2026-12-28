// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the messages that the syncer sends to the server and reads back.
//!
//! Port of `syncer_proto_util.h` and `syncer_proto_util.cc`. The C++ class
//! with static functions becomes [`SyncerProtoUtil`], and the two free functions
//! of the header are module functions.
//!
//! The UMA histograms are written to a [`Histograms`] that the caller passes.
//! The C++ `FeatureList` is the one that the connection manager holds, and the
//! caller passes it as `features`.

use std::collections::BTreeMap;
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_proto::components::sync::protocol::sync::{
    ClientToServerMessage, ClientToServerResponse, ClientToServerResponse_Error,
};
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_Action, SyncEnums_ErrorType,
};
use chromium_proto::wire::Message;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::data_type::{
    data_type_histogram_value, get_data_type_from_specifics_field_number,
    get_data_type_set_from_specifics_field_number_list, DataType, DataTypeSet,
};
use components_sync_s1::base::features::SYNC_USE_PROPAGATED_ACCESS_TOKEN;
use components_sync_s1::base::time::{get_time_debug_string, proto_time_to_time};
use components_sync_s12::cycle::sync_cycle_context::SyncCycleContext;
use components_sync_s2::engine::sync_protocol_error::{
    ClientAction, SyncProtocolError, SyncProtocolErrorType,
};
use components_sync_s2::engine::syncer_error::SyncerError;
use components_sync_s7::engine::net::server_connection_manager::{
    PostBufferTransport, ServerConnectionCode, ServerConnectionManager,
};
use net_http_s1::http_status_code::HttpStatusCode;
use services_on_device_model_s3::sync_cycle::SyncCycle;

/// `kSyncDelayAfterThrottled`: the delay of a throttled client, when the
/// server does not send one.
const SYNC_DELAY_AFTER_THROTTLED: TimeDelta = TimeDelta::from_hours(2);

/// `ServerConnectionErrorAsSyncerError`. The C++ code treats `OK` and `NONE` as
/// unreachable. Here they panic, and the callers never pass these two codes.
///
/// # Panics
///
/// Panics if `server_status` is `ServerConnectionOk` or `Uninitialized`.
fn server_connection_error_as_syncer_error(
    server_status: ServerConnectionCode,
    net_error_code: i32,
    http_status_code: i32,
) -> SyncerError {
    match server_status {
        ServerConnectionCode::ConnectionUnavailable => SyncerError::network_error(net_error_code),
        // This means the server returned an HTTP error.
        ServerConnectionCode::SyncServerError | ServerConnectionCode::SyncAuthError => {
            SyncerError::http_error(HttpStatusCode(http_status_code))
        }
        ServerConnectionCode::ServerConnectionOk | ServerConnectionCode::Uninitialized => {
            panic!("NOTREACHED: {server_status:?} is not an error")
        }
    }
}

/// `PBErrorTypeToSyncProtocolErrorType`. The server can send any number, and a
/// number that is not known maps to `UnknownError`. The C++ code treats such
/// a number as unreachable.
fn pb_error_type_to_sync_protocol_error_type(
    error_type: SyncEnums_ErrorType,
) -> SyncProtocolErrorType {
    if error_type == SyncEnums_ErrorType::SUCCESS {
        SyncProtocolErrorType::SyncSuccess
    } else if error_type == SyncEnums_ErrorType::NOT_MY_BIRTHDAY {
        SyncProtocolErrorType::NotMyBirthday
    } else if error_type == SyncEnums_ErrorType::THROTTLED {
        SyncProtocolErrorType::Throttled
    } else if error_type == SyncEnums_ErrorType::TRANSIENT_ERROR {
        SyncProtocolErrorType::TransientError
    } else if error_type == SyncEnums_ErrorType::MIGRATION_DONE {
        SyncProtocolErrorType::MigrationDone
    } else if error_type == SyncEnums_ErrorType::DISABLED_BY_ADMIN {
        SyncProtocolErrorType::DisabledByAdmin
    } else if error_type == SyncEnums_ErrorType::PARTIAL_FAILURE {
        SyncProtocolErrorType::PartialFailure
    } else if error_type == SyncEnums_ErrorType::CLIENT_DATA_OBSOLETE {
        SyncProtocolErrorType::ClientDataObsolete
    } else if error_type == SyncEnums_ErrorType::UNKNOWN {
        SyncProtocolErrorType::UnknownError
    } else if error_type == SyncEnums_ErrorType::ENCRYPTION_OBSOLETE {
        SyncProtocolErrorType::EncryptionObsolete
    } else {
        SyncProtocolErrorType::UnknownError
    }
}

/// `PBActionToClientAction`. An action that is not known maps to
/// `UnknownAction`.
fn pb_action_to_client_action(action: SyncEnums_Action) -> ClientAction {
    if action == SyncEnums_Action::UPGRADE_CLIENT {
        ClientAction::UpgradeClient
    } else {
        ClientAction::UnknownAction
    }
}

/// `IsVeryFirstGetUpdates`: a GetUpdates whose progress markers all have no
/// token.
fn is_very_first_get_updates(message: &ClientToServerMessage) -> bool {
    if !message.has_get_updates() {
        return false;
    }
    let markers = &message.get_updates().from_progress_marker;
    // The C++ code checks that there is at least one marker.
    debug_assert!(!markers.is_empty());
    markers.iter().all(|marker| marker.token().is_empty())
}

/// `IsBirthdayRequired`. For a message that is neither a commit, a GetUpdates
/// nor a clear, the C++ code calls `NOTIMPLEMENTED` and returns true.
fn is_birthday_required(message: &ClientToServerMessage) -> bool {
    if message.has_clear_server_data() {
        return false;
    }
    if message.has_commit() {
        return true;
    }
    if message.has_get_updates() {
        return !is_very_first_get_updates(message);
    }
    true
}

/// `ErrorCodeToSyncProtocolError`: the error of a legacy server, which sends
/// only an error code.
fn error_code_to_sync_protocol_error(error_type: SyncEnums_ErrorType) -> SyncProtocolError {
    let mut error = SyncProtocolError {
        error_type: pb_error_type_to_sync_protocol_error_type(error_type),
        ..SyncProtocolError::default()
    };
    if error_type == SyncEnums_ErrorType::NOT_MY_BIRTHDAY
        || error_type == SyncEnums_ErrorType::ENCRYPTION_OBSOLETE
    {
        error.action = ClientAction::DisableSyncOnClient;
    } else if error_type == SyncEnums_ErrorType::CLIENT_DATA_OBSOLETE {
        error.action = ClientAction::ResetLocalSyncData;
    } else if error_type == SyncEnums_ErrorType::DISABLED_BY_ADMIN {
        error.action = ClientAction::StopSyncForDisabledAccount;
    }
    // There is no other action that can be computed for a legacy server.
    error
}

/// `ProcessResponseBirthday`. Returns false if the store birthday of the
/// response does not match the one of the context, or if the first response
/// has none. The context takes the birthday of the first response.
fn process_response_birthday(
    response: &ClientToServerResponse,
    context: &mut SyncCycleContext<'_, impl PostBufferTransport>,
) -> bool {
    let local_birthday = context.birthday().to_string();
    if local_birthday.is_empty() {
        if !response.has_store_birthday() {
            return false;
        }
        context.set_birthday(response.store_birthday());
        return true;
    }
    // An error, but the syncer is not stuck.
    if !response.has_store_birthday() {
        return true;
    }
    response.store_birthday() == local_birthday
}

/// `SaveBagOfChipsFromResponse`.
fn save_bag_of_chips_from_response<T: PostBufferTransport>(
    response: &ClientToServerResponse,
    context: &mut SyncCycleContext<'_, T>,
) {
    if !response.has_new_bag_of_chips() {
        return;
    }
    context.set_bag_of_chips(&response.new_bag_of_chips().encode());
}

/// `ProcessClientCommand`: applies the settings that the server sends with a
/// response, and tells the delegate of them.
///
fn process_client_command<T: PostBufferTransport>(
    command: &chromium_proto::components::sync::protocol::client_commands::ClientCommand,
    cycle: &mut SyncCycle<'_, '_, '_, T>,
) {
    // Update our state for any other commands we have received.
    if command.has_max_commit_batch_size() {
        cycle
            .context_mut()
            .set_max_commit_batch_size(command.max_commit_batch_size());
    }
    if command.has_max_target_commit_batch_specifics_bytes()
        && command.max_target_commit_batch_specifics_bytes() > 0
    {
        if let Ok(batch_bytes) = usize::try_from(command.max_target_commit_batch_specifics_bytes())
        {
            cycle
                .context_mut()
                .set_max_target_commit_batch_specifics_bytes(batch_bytes);
        }
    }
    if command.has_set_sync_poll_interval() {
        let interval = TimeDelta::from_secs(i64::from(command.set_sync_poll_interval()));
        // A zero interval is ignored, and the C++ code logs a warning for it.
        if interval != TimeDelta::ZERO {
            cycle.context_mut().set_poll_interval(interval);
            cycle.delegate().on_received_poll_interval_update(interval);
        }
    }
    if !command.custom_nudge_delays.is_empty() {
        let mut delay_map = BTreeMap::new();
        for nudge_delay in &command.custom_nudge_delays {
            let data_type = get_data_type_from_specifics_field_number(nudge_delay.datatype_id());
            if data_type != DataType::Unspecified {
                delay_map.insert(
                    data_type,
                    TimeDelta::from_millis(i64::from(nudge_delay.delay_ms())),
                );
            }
        }
        cycle.delegate().on_received_custom_nudge_delays(&delay_map);
    }
    let max_tokens = command
        .has_extension_types_max_tokens()
        .then(|| command.extension_types_max_tokens());
    let refill_interval = command
        .has_extension_types_refill_interval_seconds()
        .then(|| {
            TimeDelta::from_secs(i64::from(command.extension_types_refill_interval_seconds()))
        });
    let depleted_quota_nudge_delay = command
        .has_extension_types_depleted_quota_nudge_delay_seconds()
        .then(|| {
            TimeDelta::from_secs(i64::from(
                command.extension_types_depleted_quota_nudge_delay_seconds(),
            ))
        });
    if max_tokens.is_some() || refill_interval.is_some() || depleted_quota_nudge_delay.is_some() {
        cycle
            .delegate()
            .on_received_quota_params_for_extension_types(
                max_tokens,
                refill_interval,
                depleted_quota_nudge_delay,
            );
    }
}

/// `GetTypesToMigrate`: the types that the response migrates. Nigori is never
/// migrated.
pub fn get_types_to_migrate(response: &ClientToServerResponse) -> DataTypeSet {
    let mut types = get_data_type_set_from_specifics_field_number_list(
        response.migrated_data_type_id.iter().copied(),
    );
    types.remove(DataType::Nigori);
    types
}

/// `ConvertErrorPBToSyncProtocolError`.
pub fn convert_error_pb_to_sync_protocol_error(
    error: &ClientToServerResponse_Error,
) -> SyncProtocolError {
    SyncProtocolError {
        error_type: pb_error_type_to_sync_protocol_error_type(error.error_type()),
        error_description: error.error_description().to_string(),
        action: pb_action_to_client_action(error.action()),
        // THROTTLED and PARTIAL_FAILURE are the only error codes that use
        // `error_data_types`. In both cases, the types are throttled.
        error_data_types: if error.error_data_type_ids.is_empty() {
            DataTypeSet::default()
        } else {
            get_data_type_set_from_specifics_field_number_list(
                error.error_data_type_ids.iter().copied(),
            )
        },
    }
}

/// `SyncerProtoUtil`: the static functions for the messages of the syncer.
#[derive(Debug)]
pub struct SyncerProtoUtil;

impl SyncerProtoUtil {
    /// `HandleClientToServerMessageResponse`: tells the delegate of the error
    /// of a response, and returns whether the message counts as a success.
    ///
    /// The traffic logging of the C++ code is left out: see the `traffic_logger`
    /// module.
    ///
    /// # Panics
    ///
    /// Panics if the error type is `Conflict` or `InvalidMessage`, which the
    /// C++ code treats as unreachable. No response of this port has one.
    pub fn handle_client_to_server_message_response<T: PostBufferTransport>(
        response: &ClientToServerResponse,
        cycle: &mut SyncCycle<'_, '_, '_, T>,
        partial_failure_data_types: Option<&mut DataTypeSet>,
    ) -> SyncerError {
        // Remember a bag of chips if it has been sent by the server.
        save_bag_of_chips_from_response(response, cycle.context_mut());

        let sync_protocol_error =
            Self::get_protocol_error_from_response(response, cycle.context_mut());

        // Inform the delegate of the error we got.
        cycle
            .delegate()
            .on_sync_protocol_error(&sync_protocol_error);

        if response.has_client_command() {
            process_client_command(response.client_command(), cycle);
        }

        // Now do any special handling for the error type, and decide on the
        // return value. Partial failures, such as data types that are throttled
        // or a server PARTIAL_FAILURE, are reported as success.
        let mut should_report_success = false;
        match sync_protocol_error.error_type {
            SyncProtocolErrorType::UnknownError => {
                // The sync protocol is out of date. The server uses a more
                // recent version.
            }
            SyncProtocolErrorType::SyncSuccess => {
                should_report_success = true;
            }
            SyncProtocolErrorType::Throttled => {
                if sync_protocol_error.error_data_types.empty() {
                    cycle
                        .delegate()
                        .on_throttled(Self::get_throttle_delay(response));
                } else {
                    // The server throttles only some data types, so this is a
                    // partial failure.
                    cycle.delegate().on_types_throttled(
                        sync_protocol_error.error_data_types,
                        Self::get_throttle_delay(response),
                    );
                    if let Some(types) = partial_failure_data_types {
                        *types = sync_protocol_error.error_data_types;
                    }
                    should_report_success = true;
                }
            }
            SyncProtocolErrorType::MigrationDone => {
                // The C++ code logs an error when no type is given.
                cycle
                    .delegate()
                    .on_received_migration_request(get_types_to_migrate(response));
            }
            SyncProtocolErrorType::PartialFailure => {
                // This only happens with a partial backoff during GetUpdates.
                if !sync_protocol_error.error_data_types.empty() {
                    cycle
                        .delegate()
                        .on_types_backed_off(sync_protocol_error.error_data_types);
                }
                if let Some(types) = partial_failure_data_types {
                    *types = sync_protocol_error.error_data_types;
                }
                should_report_success = true;
            }
            SyncProtocolErrorType::TransientError
            | SyncProtocolErrorType::NotMyBirthday
            | SyncProtocolErrorType::DisabledByAdmin
            | SyncProtocolErrorType::ClientDataObsolete
            | SyncProtocolErrorType::EncryptionObsolete => {}
            SyncProtocolErrorType::Conflict | SyncProtocolErrorType::InvalidMessage => {
                panic!(
                    "NOTREACHED: {:?} is not used at this stage",
                    sync_protocol_error.error_type
                );
            }
        }

        if should_report_success {
            return SyncerError::success();
        }
        SyncerError::protocol_error(sync_protocol_error.error_type)
    }

    /// `IsSyncDisabledByAdmin`.
    pub fn is_sync_disabled_by_admin(response: &ClientToServerResponse) -> bool {
        response.has_error_code() && response.error_code() == SyncEnums_ErrorType::DISABLED_BY_ADMIN
    }

    /// `GetProtocolErrorFromResponse`: the error of a response, which is also
    /// checked against the store birthday of the context.
    pub fn get_protocol_error_from_response(
        response: &ClientToServerResponse,
        context: &mut SyncCycleContext<'_, impl PostBufferTransport>,
    ) -> SyncProtocolError {
        let mut sync_protocol_error;
        // DISABLED_BY_ADMIN overrides the other errors that the server sends.
        if Self::is_sync_disabled_by_admin(response) {
            sync_protocol_error = SyncProtocolError {
                error_type: SyncProtocolErrorType::DisabledByAdmin,
                action: ClientAction::StopSyncForDisabledAccount,
                ..SyncProtocolError::default()
            };
        } else if response.has_error() {
            // If the server gives explicit error information, honor it.
            sync_protocol_error = convert_error_pb_to_sync_protocol_error(response.error());
        } else if !process_response_birthday(response, context) {
            // Without a DISABLED_BY_ADMIN, first check for a birthday mismatch.
            if response.error_code() == SyncEnums_ErrorType::CLIENT_DATA_OBSOLETE {
                // The server says that the client needs to reset its sync data.
                sync_protocol_error = SyncProtocolError {
                    error_type: SyncProtocolErrorType::ClientDataObsolete,
                    action: ClientAction::ResetLocalSyncData,
                    ..SyncProtocolError::default()
                };
            } else {
                sync_protocol_error = SyncProtocolError {
                    error_type: SyncProtocolErrorType::NotMyBirthday,
                    action: ClientAction::DisableSyncOnClient,
                    ..SyncProtocolError::default()
                };
            }
        } else {
            // A legacy server: the error is computed from `error_code`.
            sync_protocol_error = error_code_to_sync_protocol_error(response.error_code());
        }

        // Trivially inferred actions.
        if sync_protocol_error.action == ClientAction::UnknownAction
            && sync_protocol_error.error_type == SyncProtocolErrorType::EncryptionObsolete
        {
            sync_protocol_error.action = ClientAction::DisableSyncOnClient;
        }
        sync_protocol_error
    }

    /// `SetProtocolVersion`: sets the version of the protocol that the default
    /// message has.
    pub fn set_protocol_version(msg: &mut ClientToServerMessage) {
        msg.protocol_version = Some(ClientToServerMessage::default_instance().protocol_version());
    }

    /// `PostAndProcessHeaders`: posts `msg` and decodes the response. Returns
    /// false if the transport fails or the response cannot be parsed.
    ///
    /// The UMA histograms of the C++ code are written to `histograms`. The
    /// access token is sent only if `features` enables
    /// `SYNC_USE_PROPAGATED_ACCESS_TOKEN`.
    ///
    /// # Panics
    ///
    /// Panics if `msg` has no protocol version, or if it is not the current
    /// version (both are DCHECKs in the C++ code).
    pub fn post_and_process_headers<T: PostBufferTransport>(
        scm: &mut ServerConnectionManager<T>,
        features: &FeatureList,
        histograms: &Histograms,
        msg: &ClientToServerMessage,
        response: &mut ClientToServerResponse,
        access_token_info: &AccessTokenInfo,
    ) -> bool {
        debug_assert!(msg.has_protocol_version());
        debug_assert_eq!(
            msg.protocol_version(),
            ClientToServerMessage::default_instance().protocol_version()
        );

        let buffer_in = msg.encode();
        histograms.record(
            "Sync.PostedClientToServerMessage",
            i64::from(msg.message_contents().0),
        );
        if msg.has_get_updates() {
            histograms.record(
                "Sync.PostedGetUpdatesOrigin",
                i64::from(msg.get_updates().get_updates_origin().0),
            );
            for progress_marker in &msg.get_updates().from_progress_marker {
                let data_type =
                    get_data_type_from_specifics_field_number(progress_marker.data_type_id());
                histograms.record(
                    "Sync.PostedDataTypeGetUpdatesRequest",
                    data_type_histogram_value(data_type) as i64,
                );
            }
        }

        let start_time = Instant::now();

        // Fills in buffer_out.
        let mut buffer_out = Vec::new();
        let http_response = if features.is_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN) {
            scm.post_buffer_with_access_token(&buffer_in, &mut buffer_out, access_token_info)
        } else {
            scm.post_buffer_with_cached_auth(&buffer_in, &mut buffer_out)
        };

        if http_response.server_status != ServerConnectionCode::ServerConnectionOk {
            return false;
        }

        // ParseFromString clears the message first. On an error, the fields
        // read before it stay, as they do in the C++ code.
        *response = ClientToServerResponse::default();
        if response.merge_partial(&buffer_out).is_err() || !response.is_initialized() {
            return false;
        }

        let elapsed_ms = i64::try_from(start_time.elapsed().as_millis()).unwrap_or(i64::MAX);
        histograms.record("Sync.PostedClientToServerMessageLatency", elapsed_ms);

        // The error can be given in two fields, and both are considered.
        let error_type = if response.has_error() {
            response.error().error_type()
        } else {
            response.error_code()
        };
        if error_type != SyncEnums_ErrorType::SUCCESS {
            histograms.record(
                "Sync.PostedClientToServerMessageError2",
                i64::from(error_type.0),
            );
        }

        if response.has_error()
            && response.error().error_type() == SyncEnums_ErrorType::PARTIAL_FAILURE
        {
            let error_data_types = get_data_type_set_from_specifics_field_number_list(
                response.error().error_data_type_ids.iter().copied(),
            );
            for data_type in error_data_types.iter() {
                histograms.record(
                    "Sync.PostedClientToServerMessagePartialErrorDataType",
                    data_type_histogram_value(data_type) as i64,
                );
            }
        }
        true
    }

    /// `GetThrottleDelay`: the delay that the server asks for, or
    /// [`SYNC_DELAY_AFTER_THROTTLED`].
    pub fn get_throttle_delay(response: &ClientToServerResponse) -> TimeDelta {
        let mut throttle_delay = SYNC_DELAY_AFTER_THROTTLED;
        if response.has_client_command() {
            let command = response.client_command();
            if command.has_throttle_delay_seconds() {
                throttle_delay = TimeDelta::from_secs(i64::from(command.throttle_delay_seconds()));
            }
        }
        throttle_delay
    }

    /// `AddRequiredFieldsToClientToServerMessage`: adds the fields that every
    /// request has, which are the store birthday, the protocol version, the bag
    /// of chips, the API key and the client status.
    ///
    /// The C++ code gets the API key from `google_apis::GetAPIKey()`. Here the
    /// caller passes it as `api_key`.
    pub fn add_required_fields_to_client_to_server_message<T: PostBufferTransport>(
        cycle: &SyncCycle<'_, '_, '_, T>,
        api_key: &str,
        msg: &mut ClientToServerMessage,
    ) {
        Self::set_protocol_version(msg);
        let context = cycle.context();
        let birthday = context.birthday();
        if !birthday.is_empty() {
            msg.store_birthday = Some(birthday.to_string());
        }
        debug_assert!(msg.has_store_birthday() || !is_birthday_required(msg));
        msg.bag_of_chips = Some(Default::default());
        if let Some(bag_of_chips) = msg.bag_of_chips.as_mut() {
            let _ = bag_of_chips.merge_partial(context.bag_of_chips());
        }
        msg.api_key = Some(api_key.to_string());
        msg.client_status = Some(context.client_status().clone());
    }

    /// `PostClientToServerMessage`: posts a message and handles the response.
    /// The message must have the fields of
    /// [`Self::add_required_fields_to_client_to_server_message`].
    ///
    /// # Panics
    ///
    /// Panics if a DCHECK of the C++ code is false: the message is missing a
    /// required field.
    pub fn post_client_to_server_message<T: PostBufferTransport>(
        msg: &ClientToServerMessage,
        response: &mut ClientToServerResponse,
        cycle: &mut SyncCycle<'_, '_, '_, T>,
        partial_failure_data_types: Option<&mut DataTypeSet>,
        features: &FeatureList,
        histograms: &Histograms,
    ) -> SyncerError {
        debug_assert!(msg.has_protocol_version());
        debug_assert!(msg.has_store_birthday() || !is_birthday_required(msg));
        debug_assert!(msg.has_bag_of_chips());
        debug_assert!(msg.has_api_key());
        debug_assert!(msg.has_client_status());

        let access_token_info = cycle.access_token_info().clone();
        let posted = Self::post_and_process_headers(
            cycle.context_mut().connection_manager(),
            features,
            histograms,
            msg,
            response,
            &access_token_info,
        );
        if !posted {
            // The communication with the server failed, and there is no
            // going on from here.
            let connection_manager = cycle.context_mut().connection_manager();
            let server_status = connection_manager.server_status();
            debug_assert_ne!(server_status, ServerConnectionCode::Uninitialized);
            if server_status == ServerConnectionCode::ServerConnectionOk {
                // The server returned a response, but processing it failed.
                return SyncerError::protocol_violation_error();
            }
            return server_connection_error_as_syncer_error(
                server_status,
                connection_manager.net_error_code(),
                connection_manager.http_status_code(),
            );
        }
        Self::handle_client_to_server_message_response(response, cycle, partial_failure_data_types)
    }

    /// `SyncEntityDebugString`: the entity in a short text, for logs. The time
    /// is shown in local time, which this port takes as UTC.
    pub fn sync_entity_debug_string(entry: &SyncEntity) -> String {
        let mtime_str = get_time_debug_string(proto_time_to_time(entry.mtime()), TimeDelta::ZERO);
        let ctime_str = get_time_debug_string(proto_time_to_time(entry.ctime()), TimeDelta::ZERO);
        format!(
            "id: {}, parent_id: {}, version: {}d, mtime: {}d ({}), ctime: {}d ({}), name: {}, d, {}",
            entry.id_string(),
            entry.parent_id_string(),
            entry.version(),
            entry.mtime(),
            mtime_str,
            entry.ctime(),
            ctime_str,
            entry.name(),
            if entry.deleted() { "deleted, " } else { "" },
        ) + " "
    }

    /// `ClientToServerResponseDebugString`: a short text of the response, for
    /// logs. Only GetUpdates responses are written.
    pub fn client_to_server_response_debug_string(response: &ClientToServerResponse) -> String {
        let mut output = String::new();
        if response.has_get_updates() {
            output.push_str(&get_updates_response_string(response.get_updates()));
        }
        output
    }
}

/// `GetUpdatesResponseString`: the entries of a GetUpdates response, one per
/// line.
fn get_updates_response_string(
    response: &chromium_proto::components::sync::protocol::sync::GetUpdatesResponse,
) -> String {
    let mut output = String::from("GetUpdatesResponse:\n");
    for entry in &response.entries {
        output.push_str(&SyncerProtoUtil::sync_entity_debug_string(entry));
        output.push('\n');
    }
    output
}

#[cfg(test)]
mod tests;
