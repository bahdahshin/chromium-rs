// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/commit_util.h` and `.cc`.

use chromium_proto::components::sync::protocol::sync::ClientConfigParams;
use chromium_proto::components::sync::protocol::sync::{ChromiumExtensionsActivity, CommitMessage};
use components_sync_base_2::data_type::{
    get_specifics_field_number_from_data_type, protocol_types, DataTypeSet,
};
use components_sync_s3::base::extensions_activity::{ExtensionsActivity, Records};

/// `AddExtensionsActivityToMessage`. Moves the activity into
/// `extensions_activity_buffer`, which keeps the records of this cycle so that
/// they can be pushed back if the commit fails. Each record goes into `message`.
pub fn add_extensions_activity_to_message(
    activity: &ExtensionsActivity,
    extensions_activity_buffer: &mut Records,
    message: &mut CommitMessage,
) {
    // This isn't perfect, since the set of extensions activity may not correlate
    // exactly with the items being committed. That's OK as long as we're looking
    // for a rough estimate of extensions activity, not an precise mapping of
    // which commits were triggered by which extension.
    //
    // The records are kept in the buffer, so that they can be pushed back into
    // the ExtensionsActivityMonitor if this commit fails.
    activity.get_and_clear_records(extensions_activity_buffer);
    for record in extensions_activity_buffer.values() {
        message
            .extensions_activity
            .push(ChromiumExtensionsActivity {
                extension_id: Some(record.extension_id.clone()),
                bookmark_writes_since_last_commit: Some(record.bookmark_write_count),
                unknown_fields: Vec::new(),
            });
    }
}

/// `AddClientConfigParamsToMessage`: fills the `config_params` field of
/// `message`.
#[allow(clippy::too_many_arguments)]
pub fn add_client_config_params_to_message(
    enabled_types: DataTypeSet,
    cookie_jar_mismatch: bool,
    single_client: bool,
    single_client_with_standalone_invalidations: bool,
    single_client_with_old_invalidations: bool,
    all_fcm_registration_tokens: &[String],
    fcm_registration_tokens_for_interested_clients: &[String],
    message: &mut CommitMessage,
) {
    debug_assert!(enabled_types
        .iter()
        .all(|data_type| protocol_types().has(data_type)));
    let config_params = message
        .config_params
        .get_or_insert_with(ClientConfigParams::default);
    // Every type in `enabled_types` is a protocol type, so each has a field
    // number. A type without one would be left out.
    config_params.enabled_type_ids.extend(
        enabled_types
            .iter()
            .filter_map(get_specifics_field_number_from_data_type),
    );
    config_params.cookie_jar_mismatch = Some(cookie_jar_mismatch);
    config_params.single_client = Some(single_client);
    config_params.single_client_with_standalone_invalidations =
        Some(single_client_with_standalone_invalidations);
    config_params.single_client_with_old_invalidations = Some(single_client_with_old_invalidations);
    config_params
        .devices_fcm_registration_tokens
        .extend(all_fcm_registration_tokens.iter().cloned());
    config_params
        .fcm_registration_tokens_for_interested_clients
        .extend(
            fcm_registration_tokens_for_interested_clients
                .iter()
                .cloned(),
        );
}
