// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A loopback version of the Sync server, used for local profile
//! serialization.
//!
//! Port of `loopback_server.h` and `loopback_server.cc`. The C++ class is a
//! `DataSerializer` for `ImportantFileWriter`. Here, [`LoopbackServer::serialize_data`]
//! gives the same bytes, and the write happens in [`LoopbackServer::flush_to_disk`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chromium_proto::components::sync::protocol::{
    client_commands::ClientCommand,
    data_type_progress_marker::DataTypeProgressMarker,
    data_type_progress_marker::GarbageCollectionDirective,
    deletion_origin::DeletionOrigin,
    entity_specifics::EntitySpecifics,
    entity_specifics::EntitySpecifics_SpecificsVariantOneof as Variant,
    loopback_server::{LoopbackServerEntity as ProtoEntity, LoopbackServerProto},
    nigori_specifics::NigoriSpecifics_PassphraseType,
    sync::{
        ChipBag, ClearServerDataResponse, ClientToServerMessage, ClientToServerMessage_Contents,
        ClientToServerResponse, ClientToServerResponse_Error, CommitMessage, CommitResponse,
        CommitResponse_EntryResponse, CommitResponse_ResponseType, GetUpdatesMessage,
        GetUpdatesResponse,
    },
    sync_entity::SyncEntity,
    sync_enums::SyncEnums_ErrorType,
};
use chromium_proto::wire::Message;
use components_sync_base_2::{
    commit_only_types, data_type_to_debug_string, data_type_to_protocol_root_tag,
    get_data_type_from_specifics, get_data_type_from_specifics_field_number,
    get_specifics_field_number_from_data_type, DataType, DataTypeSet,
};

use net_http_s1::http_status_code::HttpStatusCode;

use crate::entity_id;
use crate::environment::LoopbackEnv;
use crate::loopback_server_bookmark_migration::migrate_loopback_server_legacy_bookmarks;
use crate::loopback_server_entity::{create_entity_from_proto, LoopbackServerEntity};
use crate::persistent_bookmark_entity::PersistentBookmarkEntity;
use crate::persistent_permanent_entity::PersistentPermanentEntity;

/// The histogram of the size of the state file, in kilobytes.
const HISTOGRAM_FILE_SIZE_KB: &str = "Sync.Local.FileSizeKB";
/// The histogram of the error when the state file cannot be opened.
const HISTOGRAM_READ_PLATFORM_FILE_ERROR: &str = "Sync.Local.ReadPlatformFileError";
const CURRENT_LOOPBACK_SERVER_PROTO_VERSION: i64 = 1;
const KEYSTORE_KEY_LENGTH: usize = 16;

// Properties of the bookmark bar permanent folders.
const BOOKMARK_BAR_FOLDER_SERVER_TAG: &str = "bookmark_bar";
const BOOKMARK_BAR_FOLDER_NAME: &str = "Bookmark Bar";
const OTHER_BOOKMARKS_FOLDER_SERVER_TAG: &str = "other_bookmarks";
const OTHER_BOOKMARKS_FOLDER_NAME: &str = "Other Bookmarks";
const SYNCED_BOOKMARKS_FOLDER_SERVER_TAG: &str = "synced_bookmarks";
const SYNCED_BOOKMARKS_FOLDER_NAME: &str = "Synced Bookmarks";

/// The default for `max_get_updates_batch_size_`.
const DEFAULT_MAX_GET_UPDATES_BATCH_SIZE: i32 = 1_000_000;

/// The protobuf value of the KEYSTORE_PASSPHRASE nigori passphrase type.
const KEYSTORE_PASSPHRASE: i32 = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE.0;

/// `GetServerMigrationVersion`: the migration version of `data_type` on the
/// server, or 0 if it has none.
fn get_server_migration_version(
    server_migration_versions: &BTreeMap<DataType, i32>,
    data_type: DataType,
) -> i32 {
    server_migration_versions
        .get(&data_type)
        .copied()
        .unwrap_or(0)
}

/// Parses a base::StringToInt64 result. The C++ writes the value even when the
/// parse fails, and callers may keep it: it is the digits read before the first
/// invalid one, saturated at the limits on overflow. Returns whether the whole
/// text was a valid number.
fn parse_i64_partial(text: &[u8]) -> (bool, i64) {
    // Leading ASCII whitespace is skipped, but makes the number invalid.
    let start = text
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .unwrap_or(text.len());
    let (skipped, trimmed) = text.split_at(start);
    let no_whitespace = skipped.is_empty();
    let (negative, digits) = match trimmed.split_first() {
        Some((b'-', rest)) => (true, rest),
        Some((b'+', rest)) => (false, rest),
        _ => (false, trimmed),
    };
    if digits.is_empty() {
        return (false, 0);
    }
    let mut value: i64 = 0;
    for &byte in digits {
        if !byte.is_ascii_digit() {
            return (false, value);
        }
        let digit = i64::from(byte - b'0');
        // Accumulate downwards for negative numbers, so that i64::MIN parses.
        let next = value.checked_mul(10).and_then(|scaled| {
            if negative {
                scaled.checked_sub(digit)
            } else {
                scaled.checked_add(digit)
            }
        });
        match next {
            Some(next) => value = next,
            None => return (false, if negative { i64::MIN } else { i64::MAX }),
        }
    }
    (no_whitespace, value)
}

/// `base::StringToInt` on bytes, with the same partial value as
/// [`parse_i64_partial`]. A value that does not fit an `i32` is saturated.
fn parse_i32_partial(text: &[u8]) -> (bool, i32) {
    let (valid, value) = parse_i64_partial(text);
    let saturated = i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX });
    (valid && i64::from(saturated) == value, saturated)
}

/// `ProgressMarkerToken`: a progress token, which is either empty or holds a
/// migration version and an entity version.
#[derive(Clone, Debug, PartialEq)]
struct ProgressMarkerToken {
    // Whether the token was empty, representing first sync. In that case,
    // `entity_version` will be zero (but non-empty tokens can have a version of
    // zero too).
    is_empty: bool,
    migration_version: i32,
    entity_version: i64,
}

impl Default for ProgressMarkerToken {
    fn default() -> Self {
        Self {
            is_empty: true,
            migration_version: 0,
            entity_version: 0,
        }
    }
}

impl ProgressMarkerToken {
    fn from_empty(migration_version: i32) -> Self {
        Self {
            migration_version,
            ..Self::default()
        }
    }

    fn from_string(text: &[u8]) -> Self {
        let splits: Vec<&[u8]> = text
            .split(|&byte| byte == b'/')
            .filter(|part| !part.is_empty())
            .collect();
        match splits.as_slice() {
            [migration, entity] => {
                let (migration_valid, migration_version) = parse_i32_partial(migration);
                let (entity_valid, entity_version) = parse_i64_partial(entity);
                if !migration_valid || !entity_valid {
                    return Self::default();
                }
                Self {
                    is_empty: false,
                    migration_version,
                    entity_version,
                }
            }
            _ => Self {
                is_empty: false,
                migration_version: 0,
                entity_version: parse_i64_partial(text).1,
            },
        }
    }

    fn to_string_token(&self) -> String {
        if self.migration_version == 0 {
            self.entity_version.to_string()
        } else {
            format!("{}/{}", self.migration_version, self.entity_version)
        }
    }

    fn update_with_entity(&mut self, other_entity_version: i64) {
        self.entity_version = self.entity_version.max(other_entity_version);
    }
}

/// `MessageToVersionMap`: the progress token of each data type that the request
/// asks for.
fn message_to_version_map(
    get_updates_message: &GetUpdatesMessage,
    server_migration_versions: &BTreeMap<DataType, i32>,
) -> BTreeMap<DataType, ProgressMarkerToken> {
    let mut request_version_map = BTreeMap::new();
    for marker in &get_updates_message.from_progress_marker {
        let data_type = get_data_type_from_specifics_field_number(marker.data_type_id());
        let server_migration_version =
            get_server_migration_version(server_migration_versions, data_type);
        let version = match &marker.token {
            Some(token) if !token.is_empty() => ProgressMarkerToken::from_string(token),
            _ => ProgressMarkerToken::from_empty(server_migration_version),
        };
        debug_assert!(
            !request_version_map.contains_key(&data_type),
            "A GetUpdates request has one progress marker per data type."
        );
        request_version_map.insert(data_type, version);
    }
    request_version_map
}

/// `UpdateSieve`: a filter used during GetUpdates calls to determine what
/// information to send back to the client. It filters out old entities, and
/// tracks versions to use in response progress markers. Only the progress
/// markers of the request are used.
struct UpdateSieve {
    // The largest versions the client has seen before this request. The
    // presence of a type in this map is a proxy for the desire to receive
    // results about this type.
    request_version_map: BTreeMap<DataType, ProgressMarkerToken>,
    // The largest versions seen between client and server, ultimately used to
    // send progress markers back to the client.
    response_version_map: BTreeMap<DataType, ProgressMarkerToken>,
    // Data types for which a full update response (all non-deleted entities and
    // a GC directive) is forced for the current request.
    force_full_update_types: DataTypeSet,
}

impl UpdateSieve {
    fn new(
        message: &GetUpdatesMessage,
        server_migration_versions: &BTreeMap<DataType, i32>,
    ) -> Self {
        let request_version_map = message_to_version_map(message, server_migration_versions);
        Self {
            response_version_map: request_version_map.clone(),
            request_version_map,
            force_full_update_types: DataTypeSet::new(),
        }
    }

    /// Verifies if MIGRATION_DONE should be exercised. The types are returned in
    /// the order of the request map, which is the order of the data types.
    fn should_trigger_migration(
        &self,
        server_migration_versions: &BTreeMap<DataType, i32>,
        datatypes_to_migrate: &mut Vec<DataType>,
    ) -> bool {
        datatypes_to_migrate.clear();
        for (data_type, request_version) in &self.request_version_map {
            let client_migration_version = request_version.migration_version;
            let server_migration_version =
                get_server_migration_version(server_migration_versions, *data_type);
            if client_migration_version < server_migration_version {
                datatypes_to_migrate.push(*data_type);
            }
        }
        !datatypes_to_migrate.is_empty()
    }

    /// Configures the set of data types for which a full update is returned in
    /// this request cycle.
    fn set_force_full_update_types(&mut self, types: DataTypeSet) {
        self.force_full_update_types = types;
    }

    /// Sets the progress markers in `response` based on the highest version
    /// between request progress markers and response entities.
    fn set_progress_markers(&self, response: &mut GetUpdatesResponse) {
        for (data_type, response_version) in &self.response_version_map {
            let mut new_marker = DataTypeProgressMarker {
                data_type_id: get_specifics_field_number_from_data_type(*data_type),
                token: Some(response_version.to_string_token().into_bytes()),
                ..DataTypeProgressMarker::default()
            };
            if self.force_full_update_types.has(*data_type) {
                new_marker
                    .gc_directive
                    .get_or_insert_with(GarbageCollectionDirective::default)
                    .version_watermark = Some(0);
            }
            response.new_progress_marker.push(new_marker);
        }
    }

    /// Determines whether the server should send `entity` to the client as part
    /// of a GetUpdatesResponse.
    fn client_wants_item(&self, entity: &dyn LoopbackServerEntity) -> bool {
        let data_type = entity.data_type();
        let Some(request_version) = self.request_version_map.get(&data_type) else {
            return false;
        };
        debug_assert!(self.response_version_map.contains_key(&data_type));
        if self.force_full_update_types.has(data_type) {
            return !entity.is_deleted();
        }
        // If this is the initial download for the data type (i.e. there was no
        // progress token), then don't return tombstones.
        if request_version.is_empty && entity.is_deleted() {
            return false;
        }
        request_version.entity_version < entity.version()
    }

    /// Updates the internal tracking of the largest versions, which is used later
    /// to set the response progress markers.
    fn update_progress_marker(&mut self, entity: &dyn LoopbackServerEntity) {
        self.response_version_map
            .entry(entity.data_type())
            .or_default()
            .update_with_entity(entity.version());
    }
}

/// Observes the commits of the server, for tests. The C++ server holds a raw
/// pointer to the observer; here the server owns it.
pub trait ObserverForTests {
    /// Called after the server has processed a successful commit.
    /// `committer_cache_guid` is the committing client's cache GUID for client
    /// COMMIT requests, or empty for server-initiated changes.
    fn on_commit(&mut self, committer_cache_guid: &str, committed_data_types: DataTypeSet);

    /// Called when a committed tombstone includes a deletion origin.
    fn on_committed_deletion_origin(
        &mut self,
        data_type: DataType,
        deletion_origin: &DeletionOrigin,
    );
}

/// The types of update that a data type gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateMode {
    Incremental,
    Full,
}

/// A decides the response type of a committed entity, for tests.
pub type ResponseTypeProvider =
    Box<dyn Fn(&dyn LoopbackServerEntity) -> CommitResponse_ResponseType>;

/// A loopback version of the Sync server used for local profile serialization.
pub struct LoopbackServer {
    env: Box<dyn LoopbackEnv>,
    strong_consistency_model_enabled: bool,
    // This is the last version number assigned to an entity. The next entity
    // will have a version number of version + 1.
    version: i64,
    store_birthday: i64,
    bookmarks_migrated_to_client_tag_hash: bool,
    throttled_types: DataTypeSet,
    full_update_types: DataTypeSet,
    bag_of_chips: Option<ChipBag>,
    migration_versions: BTreeMap<DataType, i32>,
    use_gc_directive_for_migration: bool,
    max_get_updates_batch_size: i32,
    // The entities, by ID, in the order of the IDs.
    entities: BTreeMap<String, Box<dyn LoopbackServerEntity>>,
    keystore_keys: Vec<Vec<u8>>,
    // The file used to store the local sync data.
    persistent_file: PathBuf,
    // Whether a write of the state is scheduled. See `flush_to_disk`.
    write_pending: bool,
    observer_for_tests: Option<Box<dyn ObserverForTests>>,
    // Response type override callback used in tests.
    response_type_override: Option<ResponseTypeProvider>,
}

impl LoopbackServer {
    /// The C++ constructor, which takes a task runner for the writes. Here the
    /// writes happen at `flush_to_disk`, which the destructor calls.
    ///
    /// # Panics
    ///
    /// Panics if `persistent_file` is empty, as the C++ `DCHECK` checks.
    pub fn new(persistent_file: PathBuf, env: Box<dyn LoopbackEnv>) -> Self {
        assert!(
            !persistent_file.as_os_str().is_empty(),
            "The loopback server needs a file."
        );
        let mut server = Self {
            env,
            strong_consistency_model_enabled: false,
            version: 0,
            store_birthday: 0,
            bookmarks_migrated_to_client_tag_hash: false,
            throttled_types: DataTypeSet::new(),
            full_update_types: DataTypeSet::new(),
            bag_of_chips: None,
            migration_versions: BTreeMap::new(),
            use_gc_directive_for_migration: false,
            max_get_updates_batch_size: DEFAULT_MAX_GET_UPDATES_BATCH_SIZE,
            entities: BTreeMap::new(),
            keystore_keys: Vec::new(),
            persistent_file,
            write_pending: false,
            observer_for_tests: None,
            response_type_override: None,
        };
        server.init();
        server
    }

    /// `Init`: gets the server ready for syncing.
    fn init(&mut self) {
        if self.load_state_from_file() {
            return;
        }
        self.store_birthday = self.env.now_millis();
        let key = self.generate_new_keystore_key();
        self.keystore_keys.push(key);
        self.bookmarks_migrated_to_client_tag_hash = self.env.migrate_bookmarks_feature_enabled();
        let create_result = self.create_default_permanent_items();
        debug_assert!(
            create_result,
            "Permanent items were not created successfully."
        );
    }

    /// `GenerateNewKeystoreKey`. The key may contain any bytes.
    fn generate_new_keystore_key(&self) -> Vec<u8> {
        let mut generated_key = vec![0u8; KEYSTORE_KEY_LENGTH];
        self.env.random_bytes(&mut generated_key);
        generated_key
    }

    /// `CreatePermanentBookmarkFolder`: creates and saves a permanent folder for
    /// bookmarks, such as the bookmark bar.
    fn create_permanent_bookmark_folder(&mut self, server_tag: &str, name: &str) -> bool {
        let migration_version = self.get_migration_version(DataType::Bookmarks);
        if let Some(existing_folder) = self.find_permanent_bookmark_folder(server_tag) {
            debug_assert_eq!(
                migration_version,
                entity_id::migration_version_from_id(existing_folder.id())
            );
            return true;
        }
        let root_tag = data_type_to_protocol_root_tag(DataType::Bookmarks).unwrap_or_default();
        let Some(entity) = PersistentPermanentEntity::create_new(
            DataType::Bookmarks,
            server_tag,
            name,
            &root_tag,
            migration_version,
        ) else {
            return false;
        };
        self.save_entity(entity);
        true
    }

    /// `FindPermanentBookmarkFolder`: the permanent bookmark folder with
    /// `server_tag`, if it exists.
    fn find_permanent_bookmark_folder(
        &self,
        server_tag: &str,
    ) -> Option<&dyn LoopbackServerEntity> {
        self.entities
            .iter()
            .find(|(id, entity)| {
                entity.data_type() == DataType::Bookmarks
                    && entity.is_permanent()
                    && entity_id::inner_id_from_id(id) == server_tag
            })
            .map(|(_, entity)| entity.as_ref())
    }

    /// `CreateDefaultPermanentItems`: inserts the permanent items in `entities`.
    /// Permanent folders are always required for Bookmarks (hierarchical
    /// structure) and Nigori (data stored in permanent root folder).
    fn create_default_permanent_items(&mut self) -> bool {
        for data_type in [DataType::Bookmarks, DataType::Nigori] {
            let Some(top_level_entity) = PersistentPermanentEntity::create_top_level(data_type)
            else {
                return false;
            };
            self.save_entity(top_level_entity);
        }
        true
    }

    /// `SaveEntity`: stores `entity` under its ID, with a new version.
    fn save_entity(&mut self, mut entity: Box<dyn LoopbackServerEntity>) {
        self.version += 1;
        entity.set_version(self.version);
        self.entities.insert(entity.id().to_string(), entity);
    }

    /// `HandleCommand`: handles a `/command` POST with `message`. Fills in
    /// `response`, and returns the HTTP status code.
    pub fn handle_command(
        &mut self,
        message: &ClientToServerMessage,
        response: &mut ClientToServerResponse,
    ) -> HttpStatusCode {
        *response = ClientToServerResponse::default();
        if let Some(bag_of_chips) = &self.bag_of_chips {
            response.new_bag_of_chips = Some(bag_of_chips.clone());
        }
        if message.has_store_birthday() && message.store_birthday() != self.get_store_birthday() {
            // The birthday provided by the client does not match the
            // authoritative value server-side, which in the absence of
            // client-side bugs means that the birthday was reset (e.g. via
            // ClearServerDataMessage) since the last time the client interacted
            // with the server.
            response.error_code = Some(SyncEnums_ErrorType::NOT_MY_BIRTHDAY);
        } else {
            let mut success = false;
            let mut datatypes_to_migrate = Vec::new();
            let mut throttled_datatypes_in_request = DataTypeSet::new();
            let contents = message.message_contents();
            if contents == ClientToServerMessage_Contents::GET_UPDATES {
                let get_updates_response = response
                    .get_updates
                    .get_or_insert_with(GetUpdatesResponse::default);
                success = self.handle_get_updates_request(
                    message.get_updates(),
                    message.store_birthday(),
                    get_updates_response,
                    &mut datatypes_to_migrate,
                );
            } else if contents == ClientToServerMessage_Contents::COMMIT {
                let commit_response = response.commit.get_or_insert_with(CommitResponse::default);
                success = self.handle_commit_request(
                    message.commit(),
                    commit_response,
                    &mut throttled_datatypes_in_request,
                );
            } else if contents == ClientToServerMessage_Contents::CLEAR_SERVER_DATA {
                self.clear_server_data();
                response.clear_server_data = Some(ClearServerDataResponse::default());
                success = true;
            }
            // DEPRECATED_3 and DEPRECATED_4 are not expected here.

            if success {
                response.error_code = Some(SyncEnums_ErrorType::SUCCESS);
            } else if !datatypes_to_migrate.is_empty() {
                if self.use_gc_directive_for_migration {
                    self.populate_gc_directive_migration_response(
                        message.get_updates(),
                        &datatypes_to_migrate,
                        response
                            .get_updates
                            .get_or_insert_with(GetUpdatesResponse::default),
                    );
                    response.error_code = Some(SyncEnums_ErrorType::SUCCESS);
                } else {
                    response.error_code = Some(SyncEnums_ErrorType::MIGRATION_DONE);
                    for data_type in &datatypes_to_migrate {
                        if let Some(field_number) =
                            get_specifics_field_number_from_data_type(*data_type)
                        {
                            response.migrated_data_type_id.push(field_number);
                        }
                    }
                }
            } else if !throttled_datatypes_in_request.empty() {
                response.error_code = Some(SyncEnums_ErrorType::THROTTLED);
                let error: &mut ClientToServerResponse_Error = response
                    .error
                    .get_or_insert_with(ClientToServerResponse_Error::default);
                error.error_type = Some(SyncEnums_ErrorType::THROTTLED);
                for data_type in throttled_datatypes_in_request.iter() {
                    if let Some(field_number) = get_specifics_field_number_from_data_type(data_type)
                    {
                        error.error_data_type_ids.push(field_number);
                    }
                }
                // Avoid tests waiting too long after throttling is disabled.
                response
                    .client_command
                    .get_or_insert_with(ClientCommand::default)
                    .throttle_delay_seconds = Some(1);
            } else {
                return HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR;
            }
        }
        response.store_birthday = Some(self.get_store_birthday());
        self.schedule_save_state_to_file();
        HttpStatusCode::HTTP_OK
    }

    /// `EnableStrongConsistencyWithConflictDetectionModel`.
    pub fn enable_strong_consistency_with_conflict_detection_model(&mut self) {
        self.strong_consistency_model_enabled = true;
    }

    /// `SetUpdateMode`: for `data_type`, `Full` returns a full update and a GC
    /// directive whenever there are new or updated entities.
    pub fn set_update_mode(&mut self, data_type: DataType, update_mode: UpdateMode) {
        if update_mode == UpdateMode::Full {
            self.full_update_types.put(data_type);
        } else {
            self.full_update_types.remove(data_type);
        }
    }

    /// Sets a maximum batch size for GetUpdates requests.
    pub fn set_max_get_updates_batch_size(&mut self, batch_size: i32) {
        self.max_get_updates_batch_size = batch_size;
    }

    /// Sets the bag of chips that every response carries.
    pub fn set_bag_of_chips_for_testing(&mut self, bag_of_chips: ChipBag) {
        self.bag_of_chips = Some(bag_of_chips);
    }

    /// `TriggerMigrationForTesting`: moves the entities of `data_types` to a new
    /// migration version.
    ///
    /// # Panics
    ///
    /// Panics if an entity already has the new migration version, or if its new
    /// ID is the same as its old one. The C++ code `CHECK`s both.
    pub fn trigger_migration_for_testing(&mut self, data_types: DataTypeSet) {
        for data_type in data_types.iter() {
            *self.migration_versions.entry(data_type).or_insert(0) += 1;
        }
        let old_ids: Vec<String> = self
            .entities
            .iter()
            .filter(|(_, entity)| data_types.has(entity.data_type()))
            .map(|(id, _)| id.clone())
            .collect();
        for old_id in old_ids {
            let Some(mut entity) = self.entities.remove(&old_id) else {
                continue;
            };
            let data_type = entity.data_type();
            let new_migration_version = self.get_migration_version(data_type);
            assert_ne!(
                new_migration_version,
                entity_id::migration_version_from_id(&old_id),
                "The migration version must change."
            );
            let inner_id = entity_id::inner_id_from_id(&old_id);
            let Some(new_id) = entity_id::create_id(data_type, &inner_id, new_migration_version)
            else {
                self.entities.insert(old_id, entity);
                continue;
            };
            assert_ne!(old_id, new_id, "The migrated ID must change.");
            entity.migrate_to_new_version_for_testing(new_migration_version);
            self.entities.insert(new_id, entity);
        }
        self.flush_to_disk();
    }

    /// `GetMigrationVersion`: the migration version of `data_type`.
    pub fn get_migration_version(&self, data_type: DataType) -> i32 {
        get_server_migration_version(&self.migration_versions, data_type)
    }

    /// `GetMigrationVersionFromProgressTokenForTesting`.
    pub fn get_migration_version_from_progress_token_for_testing(token: &[u8]) -> i32 {
        if token.is_empty() {
            return 0;
        }
        ProgressMarkerToken::from_string(token).migration_version
    }

    /// `GetKeystoreKeysForTesting`.
    pub fn get_keystore_keys_for_testing(&self) -> &[Vec<u8>] {
        &self.keystore_keys
    }

    /// `AddNewKeystoreKeyForTesting`.
    pub fn add_new_keystore_key_for_testing(&mut self) {
        let key = self.generate_new_keystore_key();
        self.keystore_keys.push(key);
    }

    /// `SetThrottledTypesForTesting`.
    pub fn set_throttled_types_for_testing(&mut self, data_types: DataTypeSet) {
        self.throttled_types = data_types;
    }

    /// `set_observer_for_tests`.
    pub fn set_observer_for_tests(&mut self, observer: Option<Box<dyn ObserverForTests>>) {
        self.observer_for_tests = observer;
    }

    /// `OverrideResponseType`: the response type that the client sees for each
    /// committed entity. Entities are still stored as normal.
    pub fn override_response_type(&mut self, response_type_override: ResponseTypeProvider) {
        self.response_type_override = Some(response_type_override);
    }

    /// `EnableGcDirectiveForMigration`: uses a GC directive instead of the
    /// MIGRATION_DONE error to trigger a migration.
    pub fn enable_gc_directive_for_migration(&mut self) {
        self.use_gc_directive_for_migration = true;
    }

    /// `FlushToDisk`: writes the state if a write is pending. The C++ writer
    /// does this later on its task runner, and at shutdown.
    fn flush_to_disk(&mut self) {
        if self.write_pending {
            self.write_pending = false;
            if let Some(data) = self.serialize_data() {
                self.env.write_file(&self.persistent_file, &data);
            }
        }
    }

    /// `SerializeData`: the state as the file stores it.
    pub fn serialize_data(&self) -> Option<Vec<u8>> {
        let mut proto = LoopbackServerProto::default();
        self.serialize_state(&mut proto);
        let data = proto.encode();
        let size_kb = data.len().saturating_add(512) / 1024;
        let sample = i32::try_from(size_kb).unwrap_or(i32::MAX);
        self.env
            .record_histogram(HISTOGRAM_FILE_SIZE_KB, i64::from(sample));
        Some(data)
    }

    /// `ScheduleSaveStateToFile`: schedules the state to be written. Returns
    /// false if the storage directory cannot be created.
    fn schedule_save_state_to_file(&mut self) -> bool {
        let directory = match self.persistent_file.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        if !self.env.create_directory(directory) {
            return false;
        }
        self.write_pending = true;
        true
    }

    /// `LoadStateFromFile`: loads the entities and the server state from the
    /// file. Returns true on success.
    fn load_state_from_file(&mut self) -> bool {
        // Ensures local sync file can be opened and read.
        if let Err(state_file_error) = self.env.open_state_file(&self.persistent_file) {
            self.env.record_histogram(
                HISTOGRAM_READ_PLATFORM_FILE_ERROR,
                -i64::from(state_file_error),
            );
            return false;
        }
        let Some(serialized) = self.env.read_file(&self.persistent_file) else {
            return false;
        };
        if serialized.is_empty() {
            return false;
        }
        let Ok(mut proto) = LoopbackServerProto::decode(&serialized) else {
            return false;
        };
        let mut was_migrated = false;
        if self.env.migrate_bookmarks_feature_enabled()
            && !proto.bookmarks_migrated_to_client_tag_hash()
        {
            migrate_loopback_server_legacy_bookmarks(self.env.as_ref(), &mut proto);
            proto.bookmarks_migrated_to_client_tag_hash = Some(true);
            was_migrated = true;
        }
        if !self.deserialize_state(&proto) {
            return false;
        }
        if was_migrated {
            // Save a backup of the pre-migration state file before scheduling a
            // rewrite with the migrated state.
            let backup_path = backup_path(&self.persistent_file);
            self.env.copy_file(&self.persistent_file, &backup_path);
            self.schedule_save_state_to_file();
        }
        true
    }

    /// `SerializeState`: writes the server state into `proto`.
    pub fn serialize_state(&self, proto: &mut LoopbackServerProto) {
        proto.version = Some(CURRENT_LOOPBACK_SERVER_PROTO_VERSION);
        proto.store_birthday = Some(self.store_birthday);
        proto.last_version_assigned = Some(self.version);
        proto.bookmarks_migrated_to_client_tag_hash =
            Some(self.bookmarks_migrated_to_client_tag_hash);
        for key in &self.keystore_keys {
            proto.keystore_keys.push(key.clone());
        }
        for entity in self.entities.values() {
            let mut new_entity = ProtoEntity::default();
            entity.serialize_as_loopback_server_entity(&mut new_entity);
            proto.entities.push(new_entity);
        }
    }

    /// `DeSerializeState`: populates the server state from `proto`. Entities that
    /// cannot be read, or whose ID does not match, are dropped. Returns true.
    pub fn deserialize_state(&mut self, proto: &LoopbackServerProto) -> bool {
        debug_assert_eq!(
            proto.version(),
            CURRENT_LOOPBACK_SERVER_PROTO_VERSION,
            "The state file has another version."
        );
        self.bookmarks_migrated_to_client_tag_hash = proto.bookmarks_migrated_to_client_tag_hash();
        self.store_birthday = proto.store_birthday();
        self.version = proto.last_version_assigned();
        for key in &proto.keystore_keys {
            self.keystore_keys.push(key.clone());
        }
        for entity_proto in &proto.entities {
            // Silently drop entities that cannot be successfully deserialized or
            // have a mismatched ID.
            let Some(entity) = create_entity_from_proto(self.env.as_ref(), entity_proto) else {
                continue;
            };
            if entity.id() == entity_proto.entity().id_string() {
                let id = entity.id().to_string();
                self.entities.insert(id, entity);
            }
        }
        // Report success regardless of if some entities were dropped.
        true
    }

    /// `GetStoreBirthday`.
    fn get_store_birthday(&self) -> String {
        self.store_birthday.to_string()
    }

    /// `ClearServerData`: removes all entities and the file, and starts again
    /// with a new store birthday.
    fn clear_server_data(&mut self) {
        self.entities.clear();
        self.keystore_keys.clear();
        self.store_birthday = self.env.now_millis();
        self.env.delete_file(&self.persistent_file);
        self.init();
    }

    /// `DeleteAllEntitiesForDataType`. Used by the fake server in C++.
    pub fn delete_all_entities_for_data_type(&mut self, data_type: DataType) {
        self.entities
            .retain(|_, entity| entity.data_type() != data_type);
        self.schedule_save_state_to_file();
    }

    /// `ModifyEntitySpecifics`: replaces the EntitySpecifics of the entity `id`,
    /// and gives it a new version. Returns false if the entity does not exist,
    /// or if the DataType of `updated_specifics` differs.
    pub fn modify_entity_specifics(
        &mut self,
        id: &str,
        updated_specifics: &EntitySpecifics,
    ) -> bool {
        let Some(entity) = self.entities.get_mut(id) else {
            return false;
        };
        if entity.data_type() != get_data_type_from_specifics(updated_specifics) {
            return false;
        }
        entity.set_specifics(updated_specifics);
        self.version += 1;
        entity.set_version(self.version);
        self.schedule_save_state_to_file();
        true
    }

    /// `ModifyBookmarkEntity`: like [`Self::modify_entity_specifics`], for a
    /// bookmark, which also gets a new parent and name.
    pub fn modify_bookmark_entity(
        &mut self,
        id: &str,
        parent_id: &str,
        updated_specifics: &EntitySpecifics,
    ) -> bool {
        let Some(entity) = self.entities.get_mut(id) else {
            return false;
        };
        if get_data_type_from_specifics(updated_specifics) != DataType::Bookmarks {
            return false;
        }
        let Some(bookmark) = entity.as_bookmark_entity_mut() else {
            return false;
        };
        bookmark.set_parent_id(parent_id);
        bookmark.set_specifics(updated_specifics);
        if updated_specifics.has_bookmark() {
            bookmark.set_name(updated_specifics.bookmark().legacy_canonicalized_title());
        }
        self.version += 1;
        bookmark.set_version(self.version);
        self.schedule_save_state_to_file();
        true
    }

    /// `AreProgressMarkersUpToDateForTesting`. The progress markers are the
    /// serialized `DataTypeProgressMarker` of each type.
    pub fn are_progress_markers_up_to_date_for_testing(
        &self,
        progress_markers: &BTreeMap<DataType, Vec<u8>>,
    ) -> bool {
        let mut get_updates = GetUpdatesMessage::default();
        for (data_type, serialized_marker) in progress_markers {
            if commit_only_types().has(*data_type) {
                continue;
            }
            let Ok(marker) = DataTypeProgressMarker::decode(serialized_marker) else {
                return false;
            };
            let token_is_empty = match &marker.token {
                None => true,
                Some(token) => token.is_empty(),
            };
            if token_is_empty {
                return false;
            }
            get_updates.from_progress_marker.push(marker);
        }
        if get_updates.from_progress_marker.is_empty() {
            return false;
        }
        let sieve = UpdateSieve::new(&get_updates, &self.migration_versions);
        let mut datatypes_to_migrate = Vec::new();
        if sieve.should_trigger_migration(&self.migration_versions, &mut datatypes_to_migrate) {
            return false;
        }
        for entity in self.entities.values() {
            if sieve.client_wants_item(entity.as_ref()) {
                return false;
            }
        }
        true
    }

    /// `GetSyncEntitiesByDataType`: the entities of `data_type`, except
    /// permanent ones and tombstones. Used by tests.
    pub fn get_sync_entities_by_data_type(&self, data_type: DataType) -> Vec<SyncEntity> {
        let mut sync_entities = Vec::new();
        for entity in self.entities.values() {
            if !(entity.is_deleted() || entity.is_permanent()) && entity.data_type() == data_type {
                let mut sync_entity = SyncEntity::default();
                entity.serialize_as_proto(&mut sync_entity);
                sync_entities.push(sync_entity);
            }
        }
        sync_entities
    }

    /// `GetPermanentSyncEntitiesByDataType`: the permanent entities of
    /// `data_type`. Used by tests.
    pub fn get_permanent_sync_entities_by_data_type(&self, data_type: DataType) -> Vec<SyncEntity> {
        let mut sync_entities = Vec::new();
        for entity in self.entities.values() {
            if !entity.is_deleted() && entity.is_permanent() && entity.data_type() == data_type {
                let mut sync_entity = SyncEntity::default();
                entity.serialize_as_proto(&mut sync_entity);
                sync_entities.push(sync_entity);
            }
        }
        sync_entities
    }

    /// `GetEntitiesAsDictForTesting`: the names of the current entities of each
    /// data type, under the debug string of the type. Permanent entities and
    /// tombstones are excluded. Used by tests. The C++ value is a
    /// `base::DictValue`, and this is a map with the same keys.
    pub fn get_entities_as_dict_for_testing(&self) -> BTreeMap<String, Vec<String>> {
        let mut dictionary: BTreeMap<String, Vec<String>> = BTreeMap::new();
        // Initialize an empty list for all DataTypes.
        for data_type in DataTypeSet::all().iter() {
            dictionary.insert(data_type_to_debug_string(data_type).to_string(), Vec::new());
        }
        for entity in self.entities.values() {
            if entity.is_deleted() || entity.is_permanent() {
                // Tombstones are ignored as they don't represent current data.
                // Folders are also ignored as current verification
                // infrastructure does not consider them.
                continue;
            }
            if let Some(list) = dictionary.get_mut(data_type_to_debug_string(entity.data_type())) {
                list.push(entity.name().to_string());
            }
        }
        dictionary
    }

    /// `HandleGetUpdatesRequest`. Returns false if the request cannot be served,
    /// and then `datatypes_to_migrate` lists the types that must migrate.
    fn handle_get_updates_request(
        &mut self,
        get_updates: &GetUpdatesMessage,
        store_birthday: &str,
        response: &mut GetUpdatesResponse,
        datatypes_to_migrate: &mut Vec<DataType>,
    ) -> bool {
        response.changes_remaining = Some(0);

        let mut is_initial_bookmark_sync = false;
        for marker in &get_updates.from_progress_marker {
            if get_data_type_from_specifics_field_number(marker.data_type_id())
                != DataType::Bookmarks
            {
                continue;
            }
            let token_is_empty = match &marker.token {
                None => true,
                Some(token) => token.is_empty(),
            };
            if token_is_empty {
                is_initial_bookmark_sync = true;
                break;
            }
        }

        if is_initial_bookmark_sync {
            if !self.create_permanent_bookmark_folder(
                BOOKMARK_BAR_FOLDER_SERVER_TAG,
                BOOKMARK_BAR_FOLDER_NAME,
            ) {
                return false;
            }
            if !self.create_permanent_bookmark_folder(
                OTHER_BOOKMARKS_FOLDER_SERVER_TAG,
                OTHER_BOOKMARKS_FOLDER_NAME,
            ) {
                return false;
            }
            // This folder is called "Synced Bookmarks" by sync and is renamed
            // "Mobile Bookmarks" by the mobile client UIs.
            if !self.create_permanent_bookmark_folder(
                SYNCED_BOOKMARKS_FOLDER_SERVER_TAG,
                SYNCED_BOOKMARKS_FOLDER_NAME,
            ) {
                return false;
            }
        }

        // It's a protocol-level contract that the birthday should only be empty
        // during the initial sync cycle, which requires all progress markers to
        // be empty.
        if store_birthday.is_empty() {
            for marker in &get_updates.from_progress_marker {
                if marker.token.as_ref().is_some_and(|token| !token.is_empty()) {
                    // Non-empty progress marker without birthday.
                    return false;
                }
            }
        }

        let mut sieve = UpdateSieve::new(get_updates, &self.migration_versions);
        if sieve.should_trigger_migration(&self.migration_versions, datatypes_to_migrate) {
            debug_assert!(!datatypes_to_migrate.is_empty());
            return false;
        }

        // For data types configured as full update types, check if there is at
        // least one entity with a newer version on the server.
        let mut full_update_types_with_new_updates = DataTypeSet::new();
        for entity in self.entities.values() {
            let data_type = entity.data_type();
            if self.full_update_types.has(data_type) && sieve.client_wants_item(entity.as_ref()) {
                full_update_types_with_new_updates.put(data_type);
            }
        }
        sieve.set_force_full_update_types(full_update_types_with_new_updates);

        // Note that for data types configured as full update types and having
        // new updates, `client_wants_item` behaviour changes after
        // `set_force_full_update_types` is called.
        let mut wanted_entities: Vec<&dyn LoopbackServerEntity> = Vec::new();
        for entity in self.entities.values() {
            if sieve.client_wants_item(entity.as_ref()) {
                wanted_entities.push(entity.as_ref());
            }
            if full_update_types_with_new_updates.has(entity.data_type()) {
                // For full update types, track the highest entity version
                // (including tombstones) in the progress marker. Even if
                // tombstones are filtered out from the response entries payload
                // by GC directives, the progress marker version should advance.
                sieve.update_progress_marker(entity.as_ref());
            }
        }

        let max_batch_size = usize::try_from(self.max_get_updates_batch_size).unwrap_or(0);
        if wanted_entities.len() > max_batch_size {
            response.changes_remaining = Some((wanted_entities.len() - max_batch_size) as i64);
            // The C++ code uses partial_sort. A stable sort gives the same
            // first entries, and the ties keep the order of the IDs.
            wanted_entities.sort_by_key(|entity| entity.version());
            wanted_entities.truncate(max_batch_size);
        }

        let mut send_encryption_keys_based_on_nigori = false;
        for entity in &wanted_entities {
            sieve.update_progress_marker(*entity);
            let mut response_entity = SyncEntity::default();
            entity.serialize_as_proto(&mut response_entity);
            if entity.data_type() == DataType::Nigori {
                send_encryption_keys_based_on_nigori =
                    response_entity.specifics().nigori().passphrase_type() == KEYSTORE_PASSPHRASE;
            }
            response.entries.push(response_entity);
        }

        if send_encryption_keys_based_on_nigori || get_updates.need_encryption_key.unwrap_or(false)
        {
            for key in &self.keystore_keys {
                response.encryption_keys.push(key.clone());
            }
        }

        sieve.set_progress_markers(response);

        // During initial bookmark sync, we create new entities for bookmark
        // permanent folders, and hence we should inform the observers.
        if is_initial_bookmark_sync {
            if let Some(observer) = self.observer_for_tests.as_mut() {
                observer.on_commit("", DataTypeSet::from_types(&[DataType::Bookmarks]));
            }
        }
        true
    }

    /// `PopulateGcDirectiveMigrationResponse`: tells the client to clear its
    /// metadata for the migrating types, and keeps the tokens of the others.
    fn populate_gc_directive_migration_response(
        &self,
        get_updates: &GetUpdatesMessage,
        datatypes_to_migrate: &[DataType],
        response: &mut GetUpdatesResponse,
    ) {
        let to_migrate = DataTypeSet::from_types(datatypes_to_migrate);
        for marker in &get_updates.from_progress_marker {
            let data_type = get_data_type_from_specifics_field_number(marker.data_type_id());
            let mut new_marker = DataTypeProgressMarker {
                data_type_id: Some(marker.data_type_id()),
                ..DataTypeProgressMarker::default()
            };
            if to_migrate.has(data_type) {
                new_marker
                    .gc_directive
                    .get_or_insert_with(GarbageCollectionDirective::default)
                    .clear_metadata = Some(true);
            } else {
                new_marker.token = Some(marker.token.clone().unwrap_or_default());
            }
            response.new_progress_marker.push(new_marker);
        }
        response.changes_remaining = Some(1);
    }

    /// `CommitEntity`: commits a client-side SyncEntity to the server as a
    /// LoopbackServerEntity, and returns its ID. The ID is empty if the commit
    /// failed. The `parent_id` replaces the parent ID of `client_entity`.
    fn commit_entity(
        &mut self,
        client_entity: &SyncEntity,
        entry_response: &mut CommitResponse_EntryResponse,
        client_guid: &str,
        parent_id: &str,
    ) -> String {
        if client_entity.version() == 0 && client_entity.deleted() {
            return String::new();
        }

        let data_type = get_data_type_from_specifics(client_entity.specifics());
        let migration_version = self.get_migration_version(data_type);
        let client_id = client_entity.id_string();

        // Verify that updates (version > 0) committed after a migration has
        // occurred (migration_version > 0) use the expected versioned ID prefix.
        // This prevents committing legacy IDs post-migration. Creations
        // (version == 0) are skipped because they use temporary client IDs which
        // the server replaces anyway.
        if migration_version > 0 && client_entity.version() > 0 && !client_id.is_empty() {
            let expected_prefix =
                entity_id::create_id(data_type, "", migration_version).unwrap_or_default();
            if !client_id.starts_with(&expected_prefix) {
                entry_response.response_type = Some(CommitResponse_ResponseType::INVALID_MESSAGE);
                return String::new();
            }
        }

        // If the strong consistency model is enabled, the server detects version
        // mismatches and responds with CONFLICT.
        if self.strong_consistency_model_enabled {
            if let Some(server_entity) = self.entities.get(client_id) {
                if server_entity.version() != client_entity.version() {
                    entry_response.response_type = Some(CommitResponse_ResponseType::CONFLICT);
                    return client_id.to_string();
                }
            }
        }

        let entity: Option<Box<dyn LoopbackServerEntity>> = if client_entity.deleted() {
            let tombstone = self.env.tombstone_from_entity(client_entity);
            if tombstone.is_some() && !self.bookmarks_migrated_to_client_tag_hash {
                self.delete_children(client_id);
            }
            tombstone
        } else if data_type == DataType::Nigori {
            // NIGORI is the only permanent item type that should be updated by
            // the client. The C++ code CHECKs that the server entity exists; here
            // a missing entity is a failed commit.
            let Some(server_entity) = self.entities.get(client_id) else {
                return String::new();
            };
            PersistentPermanentEntity::create_updated_nigori_entity(
                client_entity,
                server_entity.as_ref(),
            )
        } else if data_type == DataType::Bookmarks && !self.bookmarks_migrated_to_client_tag_hash {
            // The C++ code does not check the parent ID of the entity here.
            match self.entities.get(client_id) {
                Some(server_entity) => PersistentBookmarkEntity::create_updated_version(
                    self.env.as_ref(),
                    client_entity,
                    server_entity.as_ref(),
                    parent_id,
                    client_guid,
                )
                .map(|bookmark| Box::new(bookmark) as Box<dyn LoopbackServerEntity>),
                None => PersistentBookmarkEntity::create_new(
                    self.env.as_ref(),
                    client_entity,
                    parent_id,
                    client_guid,
                    migration_version,
                )
                .map(|bookmark| Box::new(bookmark) as Box<dyn LoopbackServerEntity>),
            }
        } else if data_type == DataType::Passwords {
            let mut entity = self
                .env
                .unique_client_from_entity(client_entity, migration_version);
            // If the commit is coming from a legacy client that doesn't support
            // password notes, carry over an existing note backup. The same logic
            // is implemented on the production sync server.
            if !client_entity
                .specifics()
                .password()
                .has_encrypted_notes_backup()
            {
                if let (Some(server_entity), Some(entity)) =
                    (self.entities.get(client_id), entity.as_mut())
                {
                    let server_specifics = server_entity.specifics();
                    if server_specifics.password().has_encrypted_notes_backup() {
                        let mut specifics = entity.specifics();
                        let mut password = specifics.password().clone();
                        password.encrypted_notes_backup =
                            Some(server_specifics.password().encrypted_notes_backup().clone());
                        specifics.specifics_variant = Some(Variant::Password(password));
                        entity.set_specifics(&specifics);
                    }
                }
            }
            entity
        } else {
            self.env
                .unique_client_from_entity(client_entity, migration_version)
        };

        let Some(entity) = entity else {
            return String::new();
        };
        let id = entity.id().to_string();
        self.save_entity(entity);
        self.build_entry_response_for_successful_commit(&id, entry_response);
        id
    }

    /// `BuildEntryResponseForSuccessfulCommit`: fills in `entry_response` from the
    /// stored entity `entity_id`.
    fn build_entry_response_for_successful_commit(
        &self,
        entity_id: &str,
        entry_response: &mut CommitResponse_EntryResponse,
    ) {
        let Some(entity) = self.entities.get(entity_id) else {
            return;
        };
        let response_type = match &self.response_type_override {
            Some(override_fn) => override_fn(entity.as_ref()),
            None => CommitResponse_ResponseType::SUCCESS,
        };
        entry_response.response_type = Some(response_type);
        entry_response.id_string = Some(entity.id().to_string());
        entry_response.version = Some(entity.version());
    }

    /// `IsChild`: whether the entity `id` is a descendant of `potential_parent_id`.
    /// The parents are followed without recursion, and a chain that is longer
    /// than the number of entities is a cycle, which gives false. The C++ code
    /// recurses without that limit.
    fn is_child(&self, id: &str, potential_parent_id: &str) -> bool {
        let mut current = id.to_string();
        for _ in 0..=self.entities.len() {
            let Some(entity) = self.entities.get(&current) else {
                // We've hit an ID (probably the imaginary root entity) that isn't
                // stored by the server, so it can't be a child.
                return false;
            };
            let parent_id = entity.parent_id();
            if parent_id == potential_parent_id {
                return true;
            }
            current = parent_id;
        }
        false
    }

    /// `DeleteChildren`: creates and saves tombstones for all descendants of the
    /// entity with `parent_id`. A tombstone is not created for the entity itself.
    fn delete_children(&mut self, parent_id: &str) {
        let mut tombstones: Vec<SyncEntity> = Vec::new();
        // Find all the children of `parent_id`.
        for (id, entity) in &self.entities {
            if self.is_child(id, parent_id) {
                let mut proto = SyncEntity::default();
                entity.serialize_as_proto(&mut proto);
                tombstones.push(proto);
            }
        }
        for tombstone in &tombstones {
            if let Some(entity) = self.env.tombstone_from_entity(tombstone) {
                self.save_entity(entity);
            }
        }
    }

    /// `HandleCommitRequest`. Returns false if a commit failed, or if a data type
    /// of the request is throttled.
    fn handle_commit_request(
        &mut self,
        commit: &CommitMessage,
        response: &mut CommitResponse,
        throttled_datatypes_in_request: &mut DataTypeSet,
    ) -> bool {
        // Maps client IDs to the server IDs of entities that were renamed.
        let mut client_to_server_ids: BTreeMap<String, String> = BTreeMap::new();
        let guid = commit.cache_guid().to_string();
        let mut committed_data_types = DataTypeSet::new();

        // The C++ code does not validate CommitMessage.entries here.
        for client_entity in &commit.entries {
            let mut entry_response = CommitResponse_EntryResponse::default();
            let mut parent_id = client_entity.parent_id_string().to_string();
            if let Some(server_id) = client_to_server_ids.get(&parent_id) {
                parent_id = server_id.clone();
            }

            let entity_data_type = get_data_type_from_specifics(client_entity.specifics());
            if self.throttled_types.has(entity_data_type) {
                entry_response.response_type = Some(CommitResponse_ResponseType::OVER_QUOTA);
                throttled_datatypes_in_request.put(entity_data_type);
                response.entryresponse.push(entry_response);
                continue;
            }

            let entity_id =
                self.commit_entity(client_entity, &mut entry_response, &guid, &parent_id);
            response.entryresponse.push(entry_response);
            if entity_id.is_empty() {
                return false;
            }

            // Record the ID if it was renamed.
            if entity_id != client_entity.id_string() {
                client_to_server_ids
                    .insert(client_entity.id_string().to_string(), entity_id.clone());
            }

            let Some(entity) = self.entities.get(&entity_id) else {
                return false;
            };
            let data_type = entity.data_type();
            committed_data_types.put(data_type);
            if client_entity.deleted() && client_entity.has_deletion_origin() {
                if let Some(observer) = self.observer_for_tests.as_mut() {
                    observer
                        .on_committed_deletion_origin(data_type, client_entity.deletion_origin());
                }
            }
        }

        if let Some(observer) = self.observer_for_tests.as_mut() {
            observer.on_commit(&guid, committed_data_types);
        }
        throttled_datatypes_in_request.empty()
    }
}

/// The name of the backup of the state file: the file name with ".bak" added.
fn backup_path(persistent_file: &Path) -> PathBuf {
    let mut name = persistent_file.as_os_str().to_os_string();
    name.push(".bak");
    PathBuf::from(name)
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        self.flush_to_disk();
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::sync::protocol::{
        bookmark_specifics::{BookmarkSpecifics, BookmarkSpecifics_Type},
        loopback_server::{
            LoopbackServerEntity as ProtoLoopbackServerEntity, LoopbackServerEntity_Type,
        },
        preference_specifics::PreferenceSpecifics,
    };

    use super::*;
    use crate::loopback_connection_manager::{LoopbackConnectionManager, ServerStatus};
    use crate::test_env::TestEnv;

    const BOOKMARK_FIELD: i32 = 32904;
    const PREFERENCE_FIELD: i32 = 37702;
    const URL1: &str = "http://www.one.com";
    const URL2: &str = "http://www.two.com";
    const URL3: &str = "http://www.three.com";
    const BOOKMARK_BAR: &str = "bookmark_bar";

    /// The file of the state, in a directory that the test env does not need.
    fn persistent_file() -> PathBuf {
        PathBuf::from("profile_dir/profile.pb")
    }

    fn connection(env: &TestEnv) -> LoopbackConnectionManager {
        LoopbackConnectionManager::new(persistent_file(), Box::new(env.clone()))
    }

    /// Sends `message` and returns whether the server answered with HTTP 200, and
    /// the response. The response is read only when the server answered, as the
    /// C++ `PostAndProcessHeaders` does.
    fn post(
        connection: &mut LoopbackConnectionManager,
        message: &ClientToServerMessage,
    ) -> (bool, ClientToServerResponse) {
        let mut buffer_out = Vec::new();
        let http_response = connection.post_buffer(&message.encode(), &mut buffer_out);
        if http_response.server_status != ServerStatus::ServerConnectionOk {
            return (false, ClientToServerResponse::default());
        }
        let response = ClientToServerResponse::decode(&buffer_out).expect("a valid response");
        (true, response)
    }

    fn new_uuid(env: &TestEnv) -> String {
        env.random_uuid_v4()
    }

    fn bookmark_specifics(url: &str) -> EntitySpecifics {
        EntitySpecifics {
            specifics_variant: Some(Variant::Bookmark(BookmarkSpecifics {
                url: Some(url.to_string()),
                ..BookmarkSpecifics::default()
            })),
            ..EntitySpecifics::default()
        }
    }

    fn new_bookmark_entity(env: &TestEnv, url: &str, parent_id: &str) -> SyncEntity {
        SyncEntity {
            specifics: Some(bookmark_specifics(url)),
            parent_id_string: Some(parent_id.to_string()),
            id_string: Some(new_uuid(env)),
            ..SyncEntity::default()
        }
    }

    fn updated_bookmark_entity(url: &str, id: &str, parent_id: &str, version: i64) -> SyncEntity {
        SyncEntity {
            specifics: Some(bookmark_specifics(url)),
            id_string: Some(id.to_string()),
            parent_id_string: Some(parent_id.to_string()),
            version: Some(version),
            ..SyncEntity::default()
        }
    }

    fn deleted_bookmark_entity(id: &str, version: i64) -> SyncEntity {
        SyncEntity {
            specifics: Some(EntitySpecifics {
                specifics_variant: Some(Variant::Bookmark(BookmarkSpecifics::default())),
                ..EntitySpecifics::default()
            }),
            id_string: Some(id.to_string()),
            deleted: Some(true),
            version: Some(version),
            ..SyncEntity::default()
        }
    }

    fn get_updates_message(
        field_number: i32,
        birthday: Option<&str>,
        progress_token: Option<&str>,
    ) -> ClientToServerMessage {
        let marker = DataTypeProgressMarker {
            data_type_id: Some(field_number),
            token: progress_token.map(|token| token.as_bytes().to_vec()),
            ..DataTypeProgressMarker::default()
        };
        ClientToServerMessage {
            share: Some("required".to_string()),
            store_birthday: birthday.map(str::to_string),
            message_contents: Some(ClientToServerMessage_Contents::GET_UPDATES),
            get_updates: Some(GetUpdatesMessage {
                from_progress_marker: vec![marker],
                ..GetUpdatesMessage::default()
            }),
            ..ClientToServerMessage::default()
        }
    }

    fn commit_message(entries: Vec<SyncEntity>) -> ClientToServerMessage {
        ClientToServerMessage {
            share: Some("required".to_string()),
            message_contents: Some(ClientToServerMessage_Contents::COMMIT),
            invalidator_client_id: Some("client_id".to_string()),
            commit: Some(CommitMessage {
                cache_guid: Some("cache_guid".to_string()),
                entries,
                ..CommitMessage::default()
            }),
            ..ClientToServerMessage::default()
        }
    }

    /// Gets the updates of a bookmark type, and checks that the server succeeds.
    fn get_updates_for_bookmarks(
        connection: &mut LoopbackConnectionManager,
        birthday: Option<&str>,
        progress_token: Option<&str>,
    ) -> ClientToServerResponse {
        let (ok, response) = post(
            connection,
            &get_updates_message(BOOKMARK_FIELD, birthday, progress_token),
        );
        assert!(ok);
        assert_eq!(response.error_code, Some(SyncEnums_ErrorType::SUCCESS));
        response
    }

    fn response_to_map(response: &ClientToServerResponse) -> BTreeMap<String, SyncEntity> {
        assert!(response.get_updates.is_some());
        let mut results = BTreeMap::new();
        for entity in &response.get_updates().entries {
            results.insert(entity.id_string().to_string(), entity.clone());
        }
        results
    }

    /// Commits `entity` and checks that it succeeds. Returns the server ID.
    fn commit_verify_success(
        connection: &mut LoopbackConnectionManager,
        entity: SyncEntity,
    ) -> String {
        let (ok, response) = post(connection, &commit_message(vec![entity]));
        assert!(ok);
        assert_eq!(response.error_code, Some(SyncEnums_ErrorType::SUCCESS));
        assert!(response.commit.is_some());
        response.commit().entryresponse[0]
            .id_string
            .clone()
            .unwrap_or_default()
    }

    /// Commits `entity` and checks that it fails.
    fn commit_verify_failure(connection: &mut LoopbackConnectionManager, entity: SyncEntity) {
        let (ok, response) = post(connection, &commit_message(vec![entity]));
        assert!(!ok);
        assert_ne!(response.error_code, Some(SyncEnums_ErrorType::SUCCESS));
        assert!(response.commit.is_none());
    }

    fn is_deleted(entities: &BTreeMap<String, SyncEntity>, id: &str) -> bool {
        entities.get(id).is_some_and(|entity| entity.deleted())
    }

    #[test]
    fn numbers_are_parsed_like_string_to_int() {
        // Not in the C++ tests: the values that base::StringToInt64 writes.
        assert_eq!(parse_i64_partial(b"+5"), (true, 5));
        assert_eq!(parse_i64_partial(b" 12"), (false, 12));
        assert_eq!(parse_i64_partial(b"12x"), (false, 12));
        assert_eq!(parse_i64_partial(b"-"), (false, 0));
        assert_eq!(parse_i64_partial(b"+-5"), (false, 0));
        assert_eq!(parse_i64_partial(b"-9223372036854775808"), (true, i64::MIN));
        assert_eq!(parse_i32_partial(b"2147483648"), (false, i32::MAX));
    }

    #[test]
    fn wrong_birthday() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let message = get_updates_message(BOOKMARK_FIELD, Some("not_your_birthday"), None);
        let (ok, response) = post(&mut connection, &message);
        assert!(ok);
        assert_eq!(
            response.error_code,
            Some(SyncEnums_ErrorType::NOT_MY_BIRTHDAY)
        );
    }

    #[test]
    fn get_update_command() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let response = get_updates_for_bookmarks(&mut connection, None, None);
        // Expect to see the four top-level folders in this update already.
        assert_eq!(response.get_updates().entries.len(), 4);
    }

    #[test]
    fn get_update_command_should_filter_by_data_type() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let (ok, response) = post(
            &mut connection,
            &get_updates_message(PREFERENCE_FIELD, None, None),
        );
        assert!(ok);
        // Expect bookmark nodes to be ignored.
        assert_eq!(response.get_updates().entries.len(), 0);
        assert_eq!(response.get_updates().new_progress_marker.len(), 1);
    }

    #[test]
    fn clear_server_data_command() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let message = ClientToServerMessage {
            share: Some("required".to_string()),
            message_contents: Some(ClientToServerMessage_Contents::CLEAR_SERVER_DATA),
            ..ClientToServerMessage::default()
        };
        let (ok, response) = post(&mut connection, &message);
        assert!(ok);
        assert_eq!(response.error_code, Some(SyncEnums_ErrorType::SUCCESS));
        assert!(response.clear_server_data.is_some());
    }

    #[test]
    fn commit_command() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let entity = new_bookmark_entity(&env, URL1, BOOKMARK_BAR);
        commit_verify_success(&mut connection, entity);
    }

    #[test]
    fn commit_failure_no_tag() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        // Non-bookmarks and non-commit only types must have a client_tag_hash,
        // which this entity does not set.
        let entity = SyncEntity {
            specifics: Some(EntitySpecifics {
                specifics_variant: Some(Variant::Preference(PreferenceSpecifics::default())),
                ..EntitySpecifics::default()
            }),
            ..SyncEntity::default()
        };
        commit_verify_failure(&mut connection, entity);
    }

    #[test]
    fn commit_bookmark_tombstone_success() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let id1 = commit_verify_success(
            &mut connection,
            new_bookmark_entity(&env, URL1, BOOKMARK_BAR),
        );
        let id2 = commit_verify_success(&mut connection, new_bookmark_entity(&env, URL2, &id1));
        let id3 = commit_verify_success(
            &mut connection,
            new_bookmark_entity(&env, URL3, BOOKMARK_BAR),
        );

        let original_response = get_updates_for_bookmarks(&mut connection, None, None);
        let original_bookmarks = response_to_map(&original_response);
        assert!(original_bookmarks.contains_key(&id1));
        assert!(original_bookmarks.contains_key(&id2));
        assert!(original_bookmarks.contains_key(&id3));
        assert!(!is_deleted(&original_bookmarks, &id1));
        assert!(!is_deleted(&original_bookmarks, &id2));
        assert!(!is_deleted(&original_bookmarks, &id3));

        let birthday = original_response.store_birthday.clone().unwrap_or_default();
        assert_eq!(original_response.get_updates().new_progress_marker.len(), 1);
        let progress_token = String::from_utf8(
            original_response.get_updates().new_progress_marker[0]
                .token
                .clone()
                .unwrap_or_default(),
        )
        .unwrap_or_default();

        // Because 2 is a child of 1, deleting 1 will also delete 2.
        commit_verify_success(&mut connection, deleted_bookmark_entity(&id1, 10));

        // In an incremental update, tombstones are returned for the deleted
        // entities. The remaining entity is unchanged, so is not returned.
        let incremental_update_bookmarks = response_to_map(&get_updates_for_bookmarks(
            &mut connection,
            Some(&birthday),
            Some(&progress_token),
        ));
        assert!(incremental_update_bookmarks.contains_key(&id1));
        assert!(incremental_update_bookmarks.contains_key(&id2));
        assert!(!incremental_update_bookmarks.contains_key(&id3));
        assert!(is_deleted(&incremental_update_bookmarks, &id1));
        assert!(is_deleted(&incremental_update_bookmarks, &id2));

        // In a full (non-incremental) update, no tombstones are returned - the
        // entities just aren't there anymore.
        let full_update_bookmarks =
            response_to_map(&get_updates_for_bookmarks(&mut connection, None, None));
        assert!(!full_update_bookmarks.contains_key(&id1));
        assert!(!full_update_bookmarks.contains_key(&id2));
        assert!(full_update_bookmarks.contains_key(&id3));
        assert!(!is_deleted(&full_update_bookmarks, &id3));
    }

    #[test]
    fn commit_bookmark_tombstone_failure() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let id1 = commit_verify_success(
            &mut connection,
            new_bookmark_entity(&env, URL1, BOOKMARK_BAR),
        );
        let id2 = commit_verify_success(
            &mut connection,
            new_bookmark_entity(&env, URL2, &format!("9{id1}")),
        );
        // This write is going to fail, the id is supposed to encode the data type
        // as prefix, by adding 9 we're creating a fake data type.
        let entity = deleted_bookmark_entity(&format!("9{id1}"), 1);
        commit_verify_failure(&mut connection, entity);

        let bookmarks = response_to_map(&get_updates_for_bookmarks(&mut connection, None, None));
        assert!(!is_deleted(&bookmarks, &id1));
        // This is the point of this test, making sure the child doesn't get deleted.
        assert!(!is_deleted(&bookmarks, &id2));
    }

    #[test]
    fn load_saved_state() {
        let env = TestEnv::new();
        let mut first_user = connection(&env);
        let id = commit_verify_success(
            &mut first_user,
            new_bookmark_entity(&env, URL1, BOOKMARK_BAR),
        );
        let expected_response = get_updates_for_bookmarks(&mut first_user, None, None);
        assert!(expected_response.store_birthday.is_some());
        drop(first_user);

        let mut second_user = connection(&env);
        let (ok, response) = post(
            &mut second_user,
            &get_updates_message(BOOKMARK_FIELD, None, None),
        );
        assert!(ok);
        assert_eq!(response.error_code, Some(SyncEnums_ErrorType::SUCCESS));
        assert!(response.get_updates.is_some());
        // Expect to see the four top-level folders and the newly added bookmark.
        assert_eq!(response.get_updates().entries.len(), 5);
        assert_eq!(
            response_to_map(&response)
                .keys()
                .filter(|key| **key == id)
                .count(),
            1
        );
        assert_eq!(expected_response.store_birthday, response.store_birthday);
    }

    #[test]
    fn commit_command_update() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let id = commit_verify_success(
            &mut connection,
            new_bookmark_entity(&env, URL1, BOOKMARK_BAR),
        );
        assert_eq!(
            response_to_map(&get_updates_for_bookmarks(&mut connection, None, None))
                .keys()
                .filter(|key| **key == id)
                .count(),
            1
        );
        commit_verify_success(
            &mut connection,
            updated_bookmark_entity(URL2, &id, "other_bookmarks", 1),
        );
        let response = get_updates_for_bookmarks(&mut connection, None, None);
        // Expect to see no sixth bookmark.
        assert_eq!(response.get_updates().entries.len(), 5);
        assert_eq!(
            response_to_map(&response)[&id].specifics().bookmark().url(),
            URL2
        );
    }

    #[test]
    fn commit_bookmark_creation_with_client_tag() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let guid = new_uuid(&env);
        let client_tag_hash = env.client_tag_hash(DataType::Bookmarks, &guid);
        let entity = SyncEntity {
            specifics: Some(bookmark_specifics(URL1)),
            parent_id_string: Some(BOOKMARK_BAR.to_string()),
            id_string: Some(guid.clone()),
            client_tag_hash: Some(client_tag_hash.clone()),
            ..SyncEntity::default()
        };
        let id = commit_verify_success(&mut connection, entity);
        let bookmarks = response_to_map(&get_updates_for_bookmarks(&mut connection, None, None));
        assert_eq!(bookmarks[&id].client_tag_hash(), client_tag_hash);
    }

    #[test]
    fn commit_bookmark_update_with_client_tag() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        let guid = new_uuid(&env);
        let client_tag_hash = env.client_tag_hash(DataType::Bookmarks, &guid);
        let mut entity = SyncEntity {
            specifics: Some(bookmark_specifics(URL1)),
            parent_id_string: Some(BOOKMARK_BAR.to_string()),
            id_string: Some(guid),
            ..SyncEntity::default()
        };
        let id = commit_verify_success(&mut connection, entity.clone());
        let bookmarks = response_to_map(&get_updates_for_bookmarks(&mut connection, None, None));
        assert_eq!(bookmarks[&id].specifics().bookmark().url(), URL1);
        assert!(!bookmarks[&id].has_client_tag_hash());

        // Issue an update, with the client tag being provided for the first time.
        entity.id_string = Some(id.clone());
        entity.client_tag_hash = Some(client_tag_hash);
        entity.version = Some(1);
        entity.specifics = Some(bookmark_specifics(URL2));
        commit_verify_success(&mut connection, entity);
        let bookmarks = response_to_map(&get_updates_for_bookmarks(&mut connection, None, None));
        assert_eq!(bookmarks[&id].specifics().bookmark().url(), URL2);
        assert!(!bookmarks[&id].has_client_tag_hash());
    }

    #[test]
    fn should_replace_non_bookmark_server_entity_on_bookmark_commit() {
        let env = TestEnv::new();
        let mut connection = connection(&env);
        // Ensure the permanent bookmark folders (e.g. `32904_bookmark_bar`, which
        // is a PersistentPermanentEntity) are created on the server.
        get_updates_for_bookmarks(&mut connection, None, None);
        // Committing a bookmark update when the existing server entity is not a
        // PersistentBookmarkEntity should safely replace the previous entity
        // without downcasting it to PersistentBookmarkEntity.
        let entity = SyncEntity {
            id_string: Some("32904_bookmark_bar".to_string()),
            parent_id_string: Some("32904_google_chrome_bookmarks".to_string()),
            version: Some(1),
            specifics: Some(bookmark_specifics(URL1)),
            ..SyncEntity::default()
        };
        assert_eq!(
            commit_verify_success(&mut connection, entity),
            "32904_bookmark_bar"
        );
    }

    #[test]
    fn should_migrate_legacy_bookmarks_on_load_and_persist_to_disk() {
        let env = TestEnv::new();
        env.set_migrate_feature(true);
        let guid = "22222222-2222-4222-8222-222222222222";
        let legacy_id = format!("{BOOKMARK_FIELD}_{guid}");
        let client_tag_hash = env.client_tag_hash(DataType::Bookmarks, guid);
        let modern_id = format!("{BOOKMARK_FIELD}_{client_tag_hash}");

        // Write a legacy proto to the persistent file.
        let legacy_entity = legacy_bookmark_entity(&legacy_id, guid);
        let proto = LoopbackServerProto {
            version: Some(1),
            store_birthday: Some(55555),
            last_version_assigned: Some(1),
            entities: vec![legacy_entity],
            ..LoopbackServerProto::default()
        };
        let serialized = proto.encode();
        env.write(&persistent_file(), serialized.clone());

        let birthday_after_migration;
        {
            // Loading state should trigger migration.
            let mut connection = connection(&env);
            let (ok, response) = post(
                &mut connection,
                &get_updates_message(BOOKMARK_FIELD, None, None),
            );
            assert!(ok);
            assert_eq!(response.error_code, Some(SyncEnums_ErrorType::SUCCESS));
            assert_ne!(response.store_birthday.as_deref(), Some("55555"));
            birthday_after_migration = response.store_birthday.clone().unwrap_or_default();
            let entries = response_to_map(&response);
            assert_eq!(entries.keys().filter(|key| **key == modern_id).count(), 1);
            let migrated_entity = &entries[&modern_id];
            assert!(migrated_entity.folder.is_none());
            assert_eq!(migrated_entity.client_tag_hash(), client_tag_hash);
            assert_eq!(migrated_entity.specifics().bookmark().guid(), guid);
            assert_eq!(
                migrated_entity.specifics().bookmark().parent_guid(),
                "82b081ec-3dd3-529c-8475-ab6c344590dd"
            );
            assert_eq!(
                migrated_entity.specifics().bookmark().r#type(),
                BookmarkSpecifics_Type::URL
            );
        }

        // Verify that a backup file was created with the pre-migration contents.
        let backup_path = PathBuf::from("profile_dir/profile.pb.bak");
        assert_eq!(env.read(&backup_path), Some(serialized));

        // Reload the file to verify the migrated state was flushed on drop and
        // that the migration is idempotent.
        let mut reloaded_connection = connection(&env);
        let (ok, reloaded_response) = post(
            &mut reloaded_connection,
            &get_updates_message(BOOKMARK_FIELD, None, None),
        );
        assert!(ok);
        assert_eq!(
            reloaded_response.error_code,
            Some(SyncEnums_ErrorType::SUCCESS)
        );
        assert_eq!(
            reloaded_response.store_birthday.as_deref(),
            Some(birthday_after_migration.as_str())
        );
        let reloaded_entries = response_to_map(&reloaded_response);
        assert_eq!(
            reloaded_entries
                .keys()
                .filter(|key| **key == modern_id)
                .count(),
            1
        );
    }

    /// A legacy bookmark entity of the persistent state, with a legacy ID.
    fn legacy_bookmark_entity(legacy_id: &str, guid: &str) -> ProtoLoopbackServerEntity {
        ProtoLoopbackServerEntity {
            r#type: Some(LoopbackServerEntity_Type::BOOKMARK),
            entity: Some(SyncEntity {
                id_string: Some(legacy_id.to_string()),
                version: Some(1),
                name: Some("Test URL".to_string()),
                parent_id_string: Some(BOOKMARK_BAR.to_string()),
                originator_cache_guid: Some("originator_cache".to_string()),
                originator_client_item_id: Some(guid.to_string()),
                specifics: Some(bookmark_specifics(URL1)),
                ..SyncEntity::default()
            }),
            ..ProtoLoopbackServerEntity::default()
        }
    }
}
