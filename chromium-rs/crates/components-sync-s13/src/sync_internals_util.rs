// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers of the sync-internals page: the text and the values of its about
//! information.
//!
//! Port of `sync_internals_util.h` and `sync_internals_util.cc`. The result is
//! the dictionary of [`Value`]s that the C++ `base::DictValue` holds.
//!
//! Two texts come from the platform, and the caller supplies them through
//! traits: the version information ([`VersionInfo`]) and the localized durations
//! of `base::TimeDurationFormat` ([`SyncUiText`]). The current time is also
//! passed in, as `base::Time::Now()`.

use std::collections::BTreeMap;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_sync_base_2::data_type::{data_type_set_to_debug_string, data_type_to_debug_string};
use components_sync_s1::base::time::{get_time_debug_string, proto_time_to_time};
use components_sync_s1::engine::connection_status::ConnectionStatus;
use components_sync_s2::engine::sync_protocol_error::{
    get_client_action_string, get_sync_error_type_string, SyncProtocolErrorType,
};
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s2::engine::syncer_error::{SyncerError, SyncerErrorType};
use components_sync_s3::engine::sync_string_conversions::passphrase_type_to_string;
use components_sync_s3::service::sync_token_status::SyncTokenStatus;
use components_sync_s3::service::trusted_vault_synthetic_field_trial::TrustedVaultAutoUpgradeSyntheticFieldTrialGroup;
use components_sync_s5::type_status_map_for_debugging::{Severity, TypeStatusMapForDebugging};
use components_sync_s6::service::sync_service::{
    DisableReason, DisableReasonSet, SyncService, TransportState, UserActionableError,
};
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
use components_sync_s8::proto_enum_conversions::ProtoEnumToString;

pub const IDENTITY_TITLE: &str = "Identity";
pub const DETAILS_KEY: &str = "details";
pub const ABOUT_JS: &str = "about.js";
pub const CHROME_SYNC_JS: &str = "chrome_sync.js";
pub const DATA_JS: &str = "data.js";
pub const EVENTS_JS: &str = "events.js";
pub const SEARCH_JS: &str = "search.js";
pub const SYNC_INDEX_JS: &str = "sync_index.js";
pub const SYNC_LOG_JS: &str = "sync_log.js";
pub const SYNC_NODE_BROWSER_JS: &str = "sync_node_browser.js";
pub const SYNC_SEARCH_JS: &str = "sync_search.js";
pub const USER_EVENTS_JS: &str = "user_events.js";
pub const TRAFFIC_LOG_JS: &str = "traffic_log.js";
pub const INVALIDATIONS_JS: &str = "invalidations.js";
pub const GET_ALL_NODES: &str = "getAllNodes";
pub const REQUEST_DATA_AND_REGISTER_FOR_UPDATES: &str = "requestDataAndRegisterForUpdates";
pub const REQUEST_INCLUDE_SPECIFICS_INITIAL_STATE: &str = "requestIncludeSpecificsInitialState";
pub const REQUEST_LIST_OF_TYPES: &str = "requestListOfTypes";
pub const REQUEST_START: &str = "requestStart";
pub const SET_INCLUDE_SPECIFICS: &str = "setIncludeSpecifics";
pub const TRIGGER_REFRESH: &str = "triggerRefresh";
pub const WRITE_USER_EVENT: &str = "writeUserEvent";
pub const ENTITY_COUNTS: &str = "entityCounts";
pub const ENTITIES: &str = "entities";
pub const NON_TOMBSTONE_ENTITIES: &str = "nonTombstoneEntities";
pub const INCLUDE_SPECIFICS: &str = "includeSpecifics";
pub const DATA_TYPE: &str = "dataType";
pub const ON_ABOUT_INFO_UPDATED: &str = "onAboutInfoUpdated";
pub const ON_ENTITY_COUNTS_UPDATED: &str = "onEntityCountsUpdated";
pub const ON_PROTOCOL_EVENT: &str = "onProtocolEvent";
pub const ON_RECEIVED_INCLUDE_SPECIFICS_INITIAL_STATE: &str =
    "onReceivedIncludeSpecificsInitialState";
pub const ON_RECEIVED_LIST_OF_TYPES: &str = "onReceivedListOfTypes";
pub const TYPES: &str = "types";
pub const ON_INVALIDATION_RECEIVED: &str = "onInvalidationReceived";

/// `base::StrongAlias<IncludeSensitiveDataTag, bool>`: whether the sections
/// that hold personal data are included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncludeSensitiveData(pub bool);

/// The version of the product, which `GetVersionString` reads. It is the
/// `version_info` of Chromium.
pub trait VersionInfo {
    /// `version_info::GetProductName`.
    fn product_name(&self) -> String;
    /// `version_info::GetOSType`.
    fn os_type(&self) -> String;
    /// `version_info::GetVersionNumber`.
    fn version_number(&self) -> String;
    /// `version_info::GetLastChange`.
    fn last_change(&self) -> String;
    /// `version_info::IsOfficialBuild`.
    fn is_official_build(&self) -> bool;
}

/// The text that the C++ code takes from ICU and from `base::TimeDurationFormat`.
pub trait SyncUiText {
    /// `base::TimeDurationFormat` with `DURATION_WIDTH_NUMERIC`. Returns `None`
    /// if the format fails, and the caller then shows "Invalid TimeDelta?!".
    fn format_time_delta_numeric(&self, delta: TimeDelta) -> Option<String>;
}

/// `Stat<T>` of the C++ code, with its `stat_status`.
#[derive(Clone, Debug, PartialEq)]
struct Stat {
    key: String,
    value: Value,
    /// "uninitialized" until the stat is set. Then "" when it is good, and
    /// "in_bad_state" when it is not.
    status: &'static str,
}

const UNINITIALIZED_CSS_CLASS: &str = "uninitialized";
const BAD_STATE_CSS_CLASS: &str = "in_bad_state";
const UNINITIALIZED: &str = "Uninitialized";

impl Stat {
    fn new(key: &str, default_value: Value) -> Self {
        Self {
            key: key.to_string(),
            value: default_value,
            status: UNINITIALIZED_CSS_CLASS,
        }
    }

    /// `StatBase::SetFromValue`.
    fn set_from_value(&mut self, value: Value, is_good: bool) {
        self.value = value;
        self.status = if is_good { "" } else { BAD_STATE_CSS_CLASS };
    }

    /// `Stat::Set`.
    fn set(&mut self, value: Value, is_good: bool) {
        self.set_from_value(value, is_good);
    }

    /// `StatBase::ToValue`.
    fn to_value(&self) -> Value {
        dict([
            ("stat_name", Value::String(self.key.clone())),
            ("stat_value", self.value.clone()),
            ("stat_status", Value::String(self.status.to_string())),
        ])
    }
}

/// A `Stat<std::string>` that starts as "Uninitialized".
fn string_stat(key: &str) -> Stat {
    Stat::new(key, Value::String(UNINITIALIZED.to_string()))
}

/// A `Stat<bool>`.
fn bool_stat(key: &str) -> Stat {
    Stat::new(key, Value::Bool(false))
}

/// A `Stat<int>`.
fn int_stat(key: &str) -> Stat {
    Stat::new(key, Value::Int(0))
}

/// Builds a `base::DictValue` from its entries.
fn dict<const N: usize>(entries: [(&str, Value); N]) -> Value {
    Value::Dict(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect::<BTreeMap<_, _>>(),
    )
}

/// The position of a stat in a [`SectionList`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StatId {
    section: usize,
    stat: usize,
}

/// `Section`: a titled list of stats.
#[derive(Clone, Debug)]
struct Section {
    title: String,
    is_sensitive: bool,
    stats: Vec<Stat>,
}

impl Section {
    /// `Section::ToValue`.
    fn to_value(&self) -> Value {
        let stats = self.stats.iter().map(Stat::to_value).collect();
        dict([
            ("title", Value::String(self.title.clone())),
            ("data", Value::List(stats)),
            ("is_sensitive", Value::Bool(self.is_sensitive)),
        ])
    }
}

/// `SectionList`: the sections of the about information, in their order.
#[derive(Clone, Debug, Default)]
struct SectionList {
    sections: Vec<Section>,
}

impl SectionList {
    /// `AddSection`. Sections with personal data are marked as sensitive.
    fn add_section(&mut self, title: &str, is_sensitive: bool) -> usize {
        self.sections.push(Section {
            title: title.to_string(),
            is_sensitive,
            stats: Vec::new(),
        });
        self.sections.len() - 1
    }

    /// `Section::AddStat` and its typed variants.
    fn add_stat(&mut self, section: usize, stat: Stat) -> StatId {
        let Some(target) = self.sections.get_mut(section) else {
            panic!("CHECK failed: section {section} exists");
        };
        target.stats.push(stat);
        StatId {
            section,
            stat: target.stats.len() - 1,
        }
    }

    /// `Set` of the stat at `id`.
    fn set(&mut self, id: StatId, value: Value, is_good: bool) {
        if let Some(stat) = self
            .sections
            .get_mut(id.section)
            .and_then(|section| section.stats.get_mut(id.stat))
        {
            stat.set(value, is_good);
        }
    }

    /// `SectionList::ToValue`: all the sections, or only those that are not
    /// sensitive when `include_sensitive_data` is false.
    fn to_value(&self, include_sensitive_data: IncludeSensitiveData) -> Value {
        Value::List(
            self.sections
                .iter()
                .filter(|section| include_sensitive_data.0 || !section.is_sensitive)
                .map(Section::to_value)
                .collect(),
        )
    }
}

/// `SeverityToString`.
fn severity_to_string(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "severity_error",
        Severity::Warning => "severity_warning",
        Severity::Info => "severity_info",
        Severity::Transitioning => "transitioning",
        Severity::Ok => "ok",
    }
}

/// `TypeStatusMapToValueList`: a header row, then one row per data type.
fn type_status_map_to_value_list(map: &TypeStatusMapForDebugging) -> Value {
    let mut result = vec![dict([
        ("status", Value::String("header".to_string())),
        ("name", Value::String("Data Type".to_string())),
        ("num_entries", Value::String("Total Entries".to_string())),
        ("num_live", Value::String("Live Entries".to_string())),
        ("message", Value::String("Message".to_string())),
        ("state", Value::String("State".to_string())),
    ])];
    for (data_type, status) in map {
        result.push(dict([
            (
                "name",
                Value::String(data_type_to_debug_string(*data_type).to_string()),
            ),
            (
                "status",
                Value::String(severity_to_string(status.severity).to_string()),
            ),
            ("state", Value::String(status.state.clone())),
            ("message", Value::String(status.message.clone())),
        ]));
    }
    Value::List(result)
}

/// `GetUserActionableErrorString`.
fn get_user_actionable_error_string(state: UserActionableError) -> &'static str {
    match state {
        UserActionableError::None => "None",
        UserActionableError::SignInNeedsUpdate => "Sign-in needs update",
        UserActionableError::NeedsPassphrase => "Needs passphrase",
        UserActionableError::NeedsTrustedVaultKeyForPasswords => {
            "Needs trusted vault key for passwords"
        }
        UserActionableError::NeedsTrustedVaultKeyForEverything => {
            "Needs trusted vault key for everything"
        }
        UserActionableError::TrustedVaultRecoverabilityDegradedForPasswords => {
            "Trusted vault recoverability degraded for passwords"
        }
        UserActionableError::TrustedVaultRecoverabilityDegradedForEverything => {
            "Trusted vault recoverability degraded for everything"
        }
        UserActionableError::NeedsSettingsConfirmation => "Needs settings confirmation",
        UserActionableError::UnrecoverableError => "Unrecoverable error",
        UserActionableError::PasskeysLocked => "Passkeys locked",
        UserActionableError::NeedsClientUpgrade => "Client version is too old and needs upgrade",
        UserActionableError::BookmarksLimitExceeded => "Bookmarks limit exceeded",
    }
}

/// `GetVersionString`: the product, the OS, the version and the last change,
/// with the channel. The `-devel` suffix is for unofficial builds without a
/// channel.
fn get_version_string(version: &dyn VersionInfo, channel: &str) -> String {
    let version_modifier = if channel.is_empty() {
        if version.is_official_build() {
            String::new()
        } else {
            "-devel".to_string()
        }
    } else {
        format!(" {channel}")
    };
    format!(
        "{} {} {} ({}){}",
        version.product_name(),
        version.os_type(),
        version.version_number(),
        version.last_change(),
        version_modifier
    )
}

/// `GetTimeStr`: the time in debug form, or `default_msg` for a null time.
fn get_time_str(time: Time, default_msg: &str) -> String {
    if time.is_null() {
        return default_msg.to_string();
    }
    get_time_debug_string(time, TimeDelta::ZERO)
}

/// `GetTimeStrFromProto`: the time of a proto field, or `default_msg` for 0.
fn get_time_str_from_proto(proto_time: i64, default_msg: &str) -> String {
    if proto_time == 0 {
        return default_msg.to_string();
    }
    get_time_debug_string(proto_time_to_time(proto_time), TimeDelta::ZERO)
}

/// `GetTimeDeltaDebugString`.
fn get_time_delta_debug_string(text: &dyn SyncUiText, delta: TimeDelta) -> String {
    text.format_time_delta_numeric(delta)
        .unwrap_or_else(|| "Invalid TimeDelta?!".to_string())
}

/// `GetLastSyncedTimeString`: how long ago the last sync was, relative to `now`.
fn get_last_synced_time_string(text: &dyn SyncUiText, last_synced_time: Time, now: Time) -> String {
    if last_synced_time.is_null() {
        return "Never".to_string();
    }
    let time_since_last_sync = now - last_synced_time;
    if time_since_last_sync < TimeDelta::from_minutes(1) {
        return "Just now".to_string();
    }
    format!(
        "{} ago",
        get_time_delta_debug_string(text, time_since_last_sync)
    )
}

/// `GetConnectionStatus`: the connection status, with the time of its last
/// update.
fn get_connection_status(status: &SyncTokenStatus) -> String {
    match status.connection_status {
        ConnectionStatus::NotAttempted => "not attempted".to_string(),
        ConnectionStatus::Ok => format!(
            "OK since {}",
            get_time_str(status.connection_status_update_time, "n/a")
        ),
        ConnectionStatus::AuthError => format!(
            "auth error since {}",
            get_time_str(status.connection_status_update_time, "n/a")
        ),
        ConnectionStatus::ServerError => format!(
            "server error since {}",
            get_time_str(status.connection_status_update_time, "n/a")
        ),
    }
}

/// `GetDisableReasonsDebugString`: the reasons that disable sync, or "None".
pub fn get_disable_reasons_debug_string(disable_reasons: DisableReasonSet) -> String {
    if disable_reasons.is_empty() {
        return "None".to_string();
    }
    let mut reason_strings = Vec::new();
    if disable_reasons.has(DisableReason::EnterprisePolicy) {
        reason_strings.push("Enterprise policy");
    }
    if disable_reasons.has(DisableReason::NotSignedIn) {
        reason_strings.push("Not signed in");
    }
    if disable_reasons.has(DisableReason::UnrecoverableError) {
        reason_strings.push("Unrecoverable error");
    }
    reason_strings.join(", ")
}

/// `TransportStateStringToDebugString`.
pub fn transport_state_string_to_debug_string(state: TransportState) -> &'static str {
    match state {
        TransportState::Disabled => "Disabled",
        TransportState::Paused => "Paused",
        TransportState::StartDeferred => "Start deferred",
        TransportState::Initializing => "Initializing",
        TransportState::PendingDesiredConfiguration => "Pending desired configuration",
        TransportState::Configuring => "Configuring data types",
        TransportState::Active => "Active",
    }
}

/// `ConstructAboutInformation`: the about information of the sync service.
/// Without a service, only the summary says that there is none.
///
/// `now` is the time of `base::Time::Now()`, which the last-synced stat uses.
pub fn construct_about_information(
    include_sensitive_data: IncludeSensitiveData,
    service: Option<&dyn SyncService>,
    channel: &str,
    version: &dyn VersionInfo,
    text: &dyn SyncUiText,
    now: Time,
) -> Value {
    let mut about_info: BTreeMap<String, Value> = BTreeMap::new();
    let mut sections = SectionList::default();

    let summary = sections.add_section("Summary", false);
    let transport_state = sections.add_stat(summary, string_stat("Transport State"));
    let error_state = sections.add_stat(summary, string_stat("User Actionable Error"));
    let disable_reasons = sections.add_stat(summary, string_stat("Disable Reasons"));
    let feature_enabled = sections.add_stat(summary, bool_stat("Sync Feature Enabled"));
    let setup_in_progress = sections.add_stat(summary, bool_stat("Setup In Progress"));
    let auth_error = sections.add_stat(summary, string_stat("Auth Error"));

    let version_section = sections.add_section("Version Info", false);
    let client_version = sections.add_stat(version_section, string_stat("Client Version"));
    let server_url = sections.add_stat(version_section, string_stat("Server URL"));

    let identity = sections.add_section(IDENTITY_TITLE, true);
    let sync_client_id = sections.add_stat(identity, string_stat("Sync Client ID"));
    let username = sections.add_stat(identity, string_stat("Username"));
    let user_has_consent = sections.add_stat(identity, bool_stat("Sync Consent"));

    let credentials = sections.add_section("Credentials", false);
    let token_request_time = sections.add_stat(credentials, string_stat("Requested Token"));
    let token_response_time =
        sections.add_stat(credentials, string_stat("Received Token Response"));
    let last_token_request_result =
        sections.add_stat(credentials, string_stat("Last Token Request Result"));
    let has_token = sections.add_stat(credentials, bool_stat("Has Token"));
    let next_token_request = sections.add_stat(credentials, string_stat("Next Token Request"));

    let local = sections.add_section("Local State", false);
    let server_connection = sections.add_stat(local, string_stat("Server Connection"));
    let last_synced = sections.add_stat(local, string_stat("Last Synced"));
    let is_setup_complete = sections.add_stat(local, bool_stat("Sync First-Time Setup Complete"));
    let is_syncing = sections.add_stat(local, bool_stat("Sync Cycle Ongoing"));
    let is_local_sync_enabled = sections.add_stat(local, bool_stat("Local Sync Backend Enabled"));
    let local_backend_path = sections.add_stat(local, string_stat("Local Backend Path"));

    let network = sections.add_section("Network", false);
    let is_any_throttled_or_backoff = sections.add_stat(network, bool_stat("Throttled or Backoff"));
    let retry_time = sections.add_stat(network, string_stat("Retry Time"));
    let are_notifications_enabled = sections.add_stat(network, bool_stat("Notifications Enabled"));

    let encryption = sections.add_section("Encryption", false);
    let is_using_explicit_passphrase =
        sections.add_stat(encryption, bool_stat("Explicit Passphrase"));
    let is_passphrase_required = sections.add_stat(encryption, bool_stat("Passphrase Required"));
    let cryptographer_can_encrypt =
        sections.add_stat(encryption, bool_stat("Cryptographer Ready To Encrypt"));
    let has_pending_keys =
        sections.add_stat(encryption, bool_stat("Cryptographer Has Pending Keys"));
    let encrypted_types = sections.add_stat(encryption, string_stat("Encrypted Types"));
    let has_keystore_key = sections.add_stat(encryption, bool_stat("Has Keystore Key"));
    let keystore_migration_time =
        sections.add_stat(encryption, string_stat("Keystore Migration Time"));
    let passphrase_type = sections.add_stat(encryption, string_stat("Passphrase Type"));
    let explicit_passphrase_time =
        sections.add_stat(encryption, string_stat("Explicit passphrase Time"));
    let trusted_vault_migration_time =
        sections.add_stat(encryption, string_stat("Trusted Vault Migration Time"));
    let trusted_vault_key_version =
        sections.add_stat(encryption, int_stat("Trusted Vault Version/Epoch"));
    let trusted_vault_auto_upgrade_experiment_group =
        sections.add_stat(encryption, string_stat("Trusted Vault Auto Upgrade Group"));

    let last_session = sections.add_section("Status from Last Completed Session", false);
    let session_source = sections.add_stat(last_session, string_stat("Sync Source"));
    let get_key_failed = sections.add_stat(last_session, bool_stat("GetKey Step Failed"));
    let download_result = sections.add_stat(last_session, string_stat("Download Step Result"));
    let commit_result = sections.add_stat(last_session, string_stat("Commit Step Result"));

    let counters = sections.add_section("Running Totals", false);
    let notifications_received = sections.add_stat(counters, int_stat("Notifications Received"));
    let updates_received = sections.add_stat(counters, int_stat("Updates Downloaded"));
    let tombstone_updates = sections.add_stat(counters, int_stat("Tombstone Updates"));
    let successful_commits = sections.add_stat(counters, int_stat("Successful Commits"));

    let this_cycle = sections.add_section("Transient Counters (this cycle)", false);
    let server_conflicts = sections.add_stat(this_cycle, int_stat("Server Conflicts"));
    let committed_items = sections.add_stat(this_cycle, int_stat("Committed Items"));

    let that_cycle = sections.add_section(
        "Transient Counters (last cycle of last completed session)",
        false,
    );
    let updates_downloaded = sections.add_stat(that_cycle, int_stat("Updates Downloaded"));
    let committed_count = sections.add_stat(that_cycle, int_stat("Committed Count"));

    // Populate all the fields declared above.
    sections.set(
        client_version,
        Value::String(get_version_string(version, channel)),
        true,
    );
    let Some(service) = service else {
        sections.set(
            transport_state,
            Value::String("Sync service does not exist".to_string()),
            true,
        );
        sections.set(
            error_state,
            Value::String("Sync service does not exist".to_string()),
            true,
        );
        about_info.insert(
            DETAILS_KEY.to_string(),
            sections.to_value(include_sensitive_data),
        );
        return Value::Dict(about_info);
    };

    // Summary.
    sections.set(
        transport_state,
        Value::String(
            transport_state_string_to_debug_string(service.get_transport_state()).to_string(),
        ),
        true,
    );
    let user_actionable_error = service.get_user_actionable_error();
    sections.set(
        error_state,
        Value::String(get_user_actionable_error_string(user_actionable_error).to_string()),
        user_actionable_error == UserActionableError::None,
    );
    sections.set(
        disable_reasons,
        Value::String(get_disable_reasons_debug_string(
            service.get_disable_reasons(),
        )),
        true,
    );
    // Note: this stays until ConsentLevel::kSync is deleted in the C++ code.
    sections.set(
        feature_enabled,
        Value::Bool(service.is_sync_feature_enabled()),
        true,
    );
    sections.set(
        setup_in_progress,
        Value::Bool(service.is_setup_in_progress()),
        true,
    );
    let auth_error_str = service.get_auth_error().to_string();
    let auth_error_text = if auth_error_str.is_empty() {
        "OK"
    } else {
        auth_error_str.as_str()
    };
    sections.set(
        auth_error,
        Value::String(format!(
            "{} since {}",
            auth_error_text,
            get_time_str(service.get_auth_error_time(), "browser startup")
        )),
        auth_error_str.is_empty(),
    );

    let mut full_status = SyncStatus::default();
    let is_status_valid = service.query_detailed_sync_status_for_debugging(&mut full_status);
    let snapshot: SyncCycleSnapshot = service.get_last_cycle_snapshot_for_debugging();
    let token_status: SyncTokenStatus = service.get_sync_token_status_for_debugging();
    let is_local_sync_enabled_state = service.is_local_sync_enabled();

    // Version Info. `client_version` was already set above.
    if !is_local_sync_enabled_state {
        sections.set(
            server_url,
            Value::String(
                String::from_utf8_lossy(service.get_sync_service_url_for_debugging().spec())
                    .into_owned(),
            ),
            true,
        );
    }

    // Identity.
    if is_status_valid && !full_status.cache_guid.is_empty() {
        sections.set(
            sync_client_id,
            Value::String(full_status.cache_guid.clone()),
            true,
        );
    }
    if !is_local_sync_enabled_state {
        sections.set(
            username,
            Value::String(service.get_account_info().email.clone()),
            true,
        );
        // Note: this stays until ConsentLevel::kSync is deleted in the C++ code.
        sections.set(
            user_has_consent,
            Value::Bool(service.has_sync_consent()),
            true,
        );
    }

    // Credentials.
    sections.set(
        token_request_time,
        Value::String(get_time_str(token_status.token_request_time, "n/a")),
        true,
    );
    sections.set(
        token_response_time,
        Value::String(get_time_str(token_status.token_response_time, "n/a")),
        true,
    );
    let err = token_status.last_get_token_error.error_message();
    sections.set(
        last_token_request_result,
        Value::String(if err.is_empty() { "OK" } else { err }.to_string()),
        err.is_empty(),
    );
    sections.set(has_token, Value::Bool(token_status.has_token), true);
    sections.set(
        next_token_request,
        Value::String(get_time_str(
            token_status.next_token_request_time,
            "not scheduled",
        )),
        true,
    );

    // Local State.
    sections.set(
        server_connection,
        Value::String(get_connection_status(&token_status)),
        token_status.connection_status == ConnectionStatus::NotAttempted
            || token_status.connection_status == ConnectionStatus::Ok,
    );
    sections.set(
        last_synced,
        Value::String(get_last_synced_time_string(
            text,
            service.get_last_synced_time_for_debugging(),
            now,
        )),
        true,
    );
    // Note: this stays until ConsentLevel::kSync is deleted in the C++ code.
    sections.set(
        is_setup_complete,
        Value::Bool(
            service
                .get_user_settings()
                .is_initial_sync_feature_setup_complete(),
        ),
        true,
    );
    if is_status_valid {
        sections.set(is_syncing, Value::Bool(full_status.syncing), true);
    }
    sections.set(
        is_local_sync_enabled,
        Value::Bool(is_local_sync_enabled_state),
        true,
    );
    if is_local_sync_enabled_state {
        sections.set(
            local_backend_path,
            Value::String(
                service
                    .get_local_sync_backend_folder_for_debugging()
                    .to_string_lossy()
                    .into_owned(),
            ),
            true,
        );
    }

    // Network.
    if snapshot.is_initialized() {
        sections.set(
            is_any_throttled_or_backoff,
            Value::Bool(snapshot.is_silenced()),
            true,
        );
    }
    if is_status_valid {
        sections.set(
            retry_time,
            Value::String(get_time_str(
                full_status.retry_time,
                "Scheduler is not in backoff or throttled",
            )),
            true,
        );
    }
    if is_status_valid {
        sections.set(
            are_notifications_enabled,
            Value::Bool(full_status.notifications_enabled),
            full_status.notifications_enabled,
        );
    }

    // Encryption.
    if service.is_engine_initialized() {
        let user_settings = service.get_user_settings();
        sections.set(
            is_using_explicit_passphrase,
            Value::Bool(user_settings.is_using_explicit_passphrase()),
            true,
        );
        sections.set(
            is_passphrase_required,
            Value::Bool(user_settings.is_passphrase_required()),
            true,
        );
        sections.set(
            explicit_passphrase_time,
            Value::String(get_time_str(
                user_settings.get_explicit_passphrase_time(),
                "n/a",
            )),
            true,
        );
    }
    if is_status_valid {
        sections.set(
            cryptographer_can_encrypt,
            Value::Bool(full_status.cryptographer_can_encrypt),
            true,
        );
        sections.set(
            has_pending_keys,
            Value::Bool(full_status.crypto_has_pending_keys),
            true,
        );
        sections.set(
            encrypted_types,
            Value::String(data_type_set_to_debug_string(full_status.encrypted_types)),
            true,
        );
        sections.set(
            has_keystore_key,
            Value::Bool(full_status.has_keystore_key),
            true,
        );
        sections.set(
            keystore_migration_time,
            Value::String(get_time_str(
                full_status.keystore_migration_time,
                "Not Migrated",
            )),
            true,
        );
        sections.set(
            passphrase_type,
            Value::String(passphrase_type_to_string(full_status.passphrase_type).to_string()),
            true,
        );
        if full_status.passphrase_type
            == components_sync_s1::base::passphrase_enums::PassphraseType::TrustedVaultPassphrase
        {
            let debug_info = &full_status.trusted_vault_debug_info;
            sections.set(
                trusted_vault_migration_time,
                Value::String(get_time_str_from_proto(debug_info.migration_time(), "n/a")),
                true,
            );
            sections.set(
                trusted_vault_key_version,
                Value::Int(debug_info.key_version()),
                true,
            );
        }
        let debug_info = &full_status.trusted_vault_debug_info;
        if debug_info.has_auto_upgrade_experiment_group() {
            let group = TrustedVaultAutoUpgradeSyntheticFieldTrialGroup::from_proto(
                debug_info.auto_upgrade_experiment_group(),
            );
            sections.set(
                trusted_vault_auto_upgrade_experiment_group,
                Value::String(if group.is_valid() {
                    group.name().to_string()
                } else {
                    "Invalid".to_string()
                }),
                true,
            );
        }
    }

    // Status from Last Completed Session.
    if snapshot.is_initialized() {
        let neutral_state = snapshot.model_neutral_state();
        if snapshot.get_updates_origin() != SyncEnums_GetUpdatesOrigin::UNKNOWN_ORIGIN {
            sections.set(
                session_source,
                Value::String(
                    snapshot
                        .get_updates_origin()
                        .proto_enum_to_string()
                        .to_string(),
                ),
                true,
            );
        }
        let get_key_failed_state = neutral_state.last_get_key_failed;
        sections.set(
            get_key_failed,
            Value::Bool(get_key_failed_state),
            !get_key_failed_state,
        );
        let download_result_err: &SyncerError = &neutral_state.last_download_updates_result;
        sections.set(
            download_result,
            Value::String(download_result_err.describe()),
            download_result_err.type_() == SyncerErrorType::Success,
        );
        let commit_result_err: &SyncerError = &neutral_state.commit_result;
        sections.set(
            commit_result,
            Value::String(commit_result_err.describe()),
            commit_result_err.type_() == SyncerErrorType::Success,
        );
    }

    // Running Totals.
    if is_status_valid {
        sections.set(
            notifications_received,
            Value::Int(full_status.notifications_received),
            true,
        );
        sections.set(
            updates_received,
            Value::Int(full_status.updates_received),
            true,
        );
        sections.set(
            tombstone_updates,
            Value::Int(full_status.tombstone_updates_received),
            true,
        );
        sections.set(
            successful_commits,
            Value::Int(full_status.num_commits_total),
            true,
        );
    }

    // Transient Counters (this cycle).
    if is_status_valid {
        sections.set(
            server_conflicts,
            Value::Int(full_status.server_conflicts),
            true,
        );
        sections.set(
            committed_items,
            Value::Int(full_status.committed_count),
            true,
        );
    }

    // Transient Counters (last cycle of last completed session).
    if snapshot.is_initialized() {
        let neutral_state = snapshot.model_neutral_state();
        sections.set(
            updates_downloaded,
            Value::Int(neutral_state.num_updates_downloaded_total),
            true,
        );
        sections.set(
            committed_count,
            Value::Int(neutral_state.num_successful_commits),
            true,
        );
    }

    // This list of sections belongs in the 'details' field of the returned
    // message.
    about_info.insert(
        DETAILS_KEY.to_string(),
        sections.to_value(include_sensitive_data),
    );

    // The values from here on do not belong in the details list. The
    // protocol error is exported directly by the service, even when the backend
    // does not exist, so `is_status_valid` is not checked.
    let actionable_error_detected = full_status.sync_protocol_error.error_type
        != SyncProtocolErrorType::UnknownError
        && full_status.sync_protocol_error.error_type != SyncProtocolErrorType::SyncSuccess;
    about_info.insert(
        "actionable_error_detected".to_string(),
        Value::Bool(actionable_error_detected),
    );

    // The next values are shown only if an actionable error is detected.
    let mut error_type = string_stat("Error Type");
    let mut action = string_stat("Action");
    let mut description = string_stat("Error Description");
    if actionable_error_detected {
        error_type.set(
            Value::String(
                get_sync_error_type_string(full_status.sync_protocol_error.error_type).to_string(),
            ),
            true,
        );
        action.set(
            Value::String(
                get_client_action_string(full_status.sync_protocol_error.action).to_string(),
            ),
            true,
        );
        description.set(
            Value::String(full_status.sync_protocol_error.error_description.clone()),
            true,
        );
    }
    about_info.insert(
        "actionable_error".to_string(),
        Value::List(vec![
            error_type.to_value(),
            action.to_value(),
            description.to_value(),
        ]),
    );

    about_info.insert(
        "unrecoverable_error_detected".to_string(),
        Value::Bool(service.has_unrecoverable_error()),
    );

    // Sync-the-feature is not enabled on mobile platforms, where the
    // sync-to-signin migration is completed. This port is for Linux.
    about_info.insert(
        "allow_enabling_sync_the_feature".to_string(),
        Value::Bool(true),
    );

    if service.has_unrecoverable_error() {
        let location = service.get_unrecoverable_error_location_for_debugging();
        let unrecoverable_error_message = format!(
            "Unrecoverable error detected at {}@{}:{}: {}",
            location.function_name,
            location.file_name,
            location.line_number,
            service.get_unrecoverable_error_message_for_debugging()
        );
        about_info.insert(
            "unrecoverable_error_message".to_string(),
            Value::String(unrecoverable_error_message),
        );
    }

    about_info.insert(
        "type_status".to_string(),
        type_status_map_to_value_list(&service.get_type_status_map_for_debugging()),
    );
    Value::Dict(about_info)
}

#[cfg(test)]
mod tests;
