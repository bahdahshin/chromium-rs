// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/policy/messaging_layer/upload/record_upload_request_builder.{h,cc}`.
//!
//! `BUILDFLAG(IS_CHROMEOS)` is a parameter, `is_chromeos`, so that both the
//! Linux and the ChromeOS branches are here. The C++ `base::FeatureList::IsEnabled`
//! reads the feature list that the caller passes in.
//!
//! Each `Build()` returns the dictionary that the C++ `std::move` returns: when
//! a dictionary was built, it is taken out and the builder keeps an empty one,
//! as a moved-from `std::optional` does.

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::strings::base64_encode;
use chromium_base::token::{Random, SystemRandom, Token};
use chromium_base::value::{Dict, List, Value};
use chromium_proto::components::reporting::proto::synced::record::{
    CompressionInformation, EncryptedRecord, EncryptionInfo, SequenceInformation,
};
use components_reporting_s1::resource_manager::ScopedReservation;
use components_skills_s1::encrypted_reporting_json_keys as json_keys;

/// `BASE_FEATURE(kShouldRequestConfigurationFile, base::FEATURE_DISABLED_BY_DEFAULT)`.
pub const SHOULD_REQUEST_CONFIGURATION_FILE: Feature = Feature {
    name: "ShouldRequestConfigurationFile",
    enabled_by_default: false,
};

/// `BASE_FEATURE(kClientAutomatedTest, base::FEATURE_DISABLED_BY_DEFAULT)`.
pub const CLIENT_AUTOMATED_TEST: Feature = Feature {
    name: "ClientAutomatedTest",
    enabled_by_default: false,
};

/// Makes a random token as `base::Token::CreateRandom()`, which is never zero.
fn create_random_token() -> Token {
    let random = SystemRandom;
    loop {
        let token = Token {
            high: random.next_u64(),
            low: random.next_u64(),
        };
        if !token.is_zero() {
            return token;
        }
    }
}

/// Returns `value` as an `i64` number string, as `base::NumberToString`.
fn number_to_string(value: i64) -> String {
    value.to_string()
}

/// `UploadEncryptedReportingRequestBuilder`: builds the body of an upload
/// request from encrypted records.
#[derive(Debug)]
pub struct UploadEncryptedReportingRequestBuilder {
    /// `is_generation_guid_required_`.
    pub is_generation_guid_required: bool,
    /// Whether the build is for ChromeOS.
    is_chromeos: bool,
    /// `result_`: `None` once an error was found.
    pub result: Option<Dict>,
}

impl UploadEncryptedReportingRequestBuilder {
    /// `UploadEncryptedReportingRequestBuilder(is_generation_guid_required)`,
    /// with the default `attach_encryption_settings` of false and the default
    /// `config_file_version` of -1.
    pub fn new(
        features: &FeatureList,
        is_chromeos: bool,
        is_generation_guid_required: bool,
    ) -> UploadEncryptedReportingRequestBuilder {
        Self::new_with_options(
            features,
            is_chromeos,
            is_generation_guid_required,
            false,
            -1,
        )
    }

    /// The constructor with every argument.
    ///
    /// The default values signal the server that it shouldn't attach the
    /// encryption settings and that the config file version hasn't been set.
    pub fn new_with_options(
        features: &FeatureList,
        is_chromeos: bool,
        is_generation_guid_required: bool,
        attach_encryption_settings: bool,
        config_file_version: i32,
    ) -> UploadEncryptedReportingRequestBuilder {
        let mut result = Dict::new();
        if attach_encryption_settings {
            result.insert(
                json_keys::ATTACH_ENCRYPTION_SETTINGS.to_string(),
                Value::Bool(true),
            );
        }
        // Only attach the configuration file version to the request if the feature
        // is enabled. The server will only return the configuration file if there is
        // a mismatch between the version in the request and the version that it
        // holds.
        if features.is_enabled(&SHOULD_REQUEST_CONFIGURATION_FILE) {
            result.insert(
                json_keys::CONFIGURATION_FILE_VERSION.to_string(),
                Value::Int(config_file_version),
            );
        }
        // This feature signals the server that this is an automated client test.
        if features.is_enabled(&CLIENT_AUTOMATED_TEST) {
            result.insert(json_keys::SOURCE.to_string(), Value::from("tast"));
        }
        UploadEncryptedReportingRequestBuilder {
            is_generation_guid_required,
            is_chromeos,
            result: Some(result),
        }
    }

    /// `AddRecord`: converts `record` to a dictionary, and adds it to the list of
    /// records. It reserves the memory of the record in `scoped_reservation`.
    /// If the record cannot be converted, the builder is in an error state.
    pub fn add_record(
        &mut self,
        record: EncryptedRecord,
        scoped_reservation: &mut ScopedReservation,
    ) -> &mut Self {
        let Some(result) = self.result.as_mut() else {
            // Some errors were already detected.
            return self;
        };
        if !matches!(
            result.get(json_keys::ENCRYPTED_RECORD_LIST),
            Some(Value::List(_))
        ) {
            result.insert(
                json_keys::ENCRYPTED_RECORD_LIST.to_string(),
                Value::List(List::new()),
            );
        }
        let record_result = EncryptedRecordDictionaryBuilder::new(
            record,
            scoped_reservation,
            self.is_generation_guid_required,
            self.is_chromeos,
        )
        .build();
        let Some(record_value) = record_result else {
            // Record has errors. Stop here.
            self.result = None;
            return self;
        };
        if let Some(Value::List(records_list)) = self
            .result
            .as_mut()
            .and_then(|r| r.get_mut(json_keys::ENCRYPTED_RECORD_LIST))
        {
            records_list.push(Value::Dict(record_value));
        }
        self
    }

    /// `SetRequestId`: sets the `requestId` field.
    pub fn set_request_id(&mut self, request_id: &str) -> &mut Self {
        if let Some(result) = self.result.as_mut() {
            result.insert(json_keys::REQUEST_ID.to_string(), Value::from(request_id));
        }
        self
    }

    /// `Build()`: returns the built dictionary. Also sets `requestId` to a random
    /// string if it has not been set yet.
    ///
    /// # Panics
    ///
    /// Panics if `requestId` is set to something that is not a string, as the
    /// CHECK does.
    pub fn build(&mut self) -> Option<Dict> {
        if let Some(result) = &self.result {
            if result.is_empty() {
                // Request is empty.
                return None;
            }
            if result.len() == 1 && result.contains_key(json_keys::REQUEST_ID) {
                // Nothing but request id in the request.
                return None;
            }
            let has_string_request_id =
                matches!(result.get(json_keys::REQUEST_ID), Some(Value::String(_)));
            if !has_string_request_id {
                assert!(
                    !result.contains_key(json_keys::REQUEST_ID),
                    "Non-string request id"
                );
                self.set_request_id(&create_random_token().to_string());
            }
        }
        self.result.as_mut().map(std::mem::take)
    }

    /// `GetEncryptedRecordListPath()`.
    pub fn get_encrypted_record_list_path() -> &'static str {
        json_keys::ENCRYPTED_RECORD_LIST
    }

    /// `GetAttachEncryptionSettingsPath()`.
    pub fn get_attach_encryption_settings_path() -> &'static str {
        json_keys::ATTACH_ENCRYPTION_SETTINGS
    }

    /// `GetConfigurationFileVersionPath()`.
    pub fn get_configuration_file_version_path() -> &'static str {
        json_keys::CONFIGURATION_FILE_VERSION
    }

    /// `GetSourcePath()`.
    pub fn get_source_path() -> &'static str {
        json_keys::SOURCE
    }
}

/// `EncryptedRecordDictionaryBuilder`: the dictionary of one encrypted record.
#[derive(Debug)]
pub struct EncryptedRecordDictionaryBuilder {
    /// `result_`: `None` if the record cannot be uploaded.
    result: Option<Dict>,
}

impl EncryptedRecordDictionaryBuilder {
    /// Converts `record` to a dictionary. The reservation of the record is
    /// changed to the reservation of its base64 encoding, if there is one.
    pub fn new(
        record: EncryptedRecord,
        scoped_reservation: &mut ScopedReservation,
        is_generation_guid_required: bool,
        is_chromeos: bool,
    ) -> EncryptedRecordDictionaryBuilder {
        let mut record_dictionary = Dict::new();
        // A record without sequence information cannot be uploaded - deny it.
        let Some(sequence_information) = record.sequence_information.as_ref() else {
            return EncryptedRecordDictionaryBuilder { result: None };
        };
        let Some(sequence_information_result) = SequenceInformationDictionaryBuilder::new(
            sequence_information,
            is_generation_guid_required,
            is_chromeos,
        )
        .build() else {
            // Sequencing information was improperly configured. Record cannot be
            // uploaded. Deny it.
            return EncryptedRecordDictionaryBuilder { result: None };
        };
        record_dictionary.insert(
            Self::get_sequence_information_key_path().to_string(),
            Value::Dict(sequence_information_result),
        );

        // Encryption information can be missing until we set up encryption as
        // mandatory.
        if let Some(encryption_info) = record.encryption_info.as_ref() {
            let Some(encryption_info_result) =
                EncryptionInfoDictionaryBuilder::new(encryption_info).build()
            else {
                // Encryption info has been corrupted or set improperly. Deny it.
                return EncryptedRecordDictionaryBuilder { result: None };
            };
            record_dictionary.insert(
                Self::get_encryption_info_path().to_string(),
                Value::Dict(encryption_info_result),
            );
        }

        // Compression information can be missing until we set up compression as
        // mandatory.
        if let Some(compression_information) = record.compression_information.as_ref() {
            let Some(compression_information_result) =
                CompressionInformationDictionaryBuilder::new(compression_information).build()
            else {
                // Compression info has been corrupted or set improperly. Deny it.
                return EncryptedRecordDictionaryBuilder { result: None };
            };
            record_dictionary.insert(
                Self::get_compression_information_path().to_string(),
                Value::Dict(compression_information_result),
            );
        }

        // Gap records won't fill in this field, so it can be missing.
        if record.encrypted_wrapped_record.is_some() {
            let base64_encode_text = base64_encode(record.encrypted_wrapped_record());
            let mut base64_encode_reservation = ScopedReservation::new_on_same_resource(
                base64_encode_text.len() as u64,
                scoped_reservation,
            );
            if !base64_encode_reservation.reserved() {
                // Insufficient memory
                return EncryptedRecordDictionaryBuilder { result: None };
            }
            record_dictionary.insert(
                Self::get_encrypted_wrapped_record_path().to_string(),
                Value::from(base64_encode_text),
            );
            // Replace record reservation with base64_encode.
            scoped_reservation.reduce(0);
            scoped_reservation.hand_over(&mut base64_encode_reservation);
        }

        // Result complete.
        EncryptedRecordDictionaryBuilder {
            result: Some(record_dictionary),
        }
    }

    /// `Build()`: takes the dictionary out, as `std::move` does.
    pub fn build(&mut self) -> Option<Dict> {
        self.result.as_mut().map(std::mem::take)
    }

    /// `GetEncryptedWrappedRecordPath()`.
    pub fn get_encrypted_wrapped_record_path() -> &'static str {
        json_keys::ENCRYPTED_WRAPPED_RECORD
    }

    /// `GetSequenceInformationKeyPath()`.
    pub fn get_sequence_information_key_path() -> &'static str {
        json_keys::SEQUENCE_INFORMATION
    }

    /// `GetEncryptionInfoPath()`.
    pub fn get_encryption_info_path() -> &'static str {
        json_keys::ENCRYPTION_INFO
    }

    /// `GetCompressionInformationPath()`.
    pub fn get_compression_information_path() -> &'static str {
        json_keys::COMPRESSION_INFORMATION
    }
}

/// `SequenceInformationDictionaryBuilder`.
#[derive(Debug)]
pub struct SequenceInformationDictionaryBuilder {
    result: Option<Dict>,
}

impl SequenceInformationDictionaryBuilder {
    /// `SequenceInformationDictionaryBuilder(sequence_information,
    /// is_generation_guid_required)`.
    pub fn new(
        sequence_information: &SequenceInformation,
        is_generation_guid_required: bool,
        is_chromeos: bool,
    ) -> SequenceInformationDictionaryBuilder {
        let mut generation_guid_is_invalid = false;
        if is_chromeos && is_generation_guid_required {
            generation_guid_is_invalid = !sequence_information.has_generation_guid()
                || sequence_information.generation_guid().is_empty();
        }
        // SequenceInformation requires these fields be set. `generation_guid` is
        // required only for unmanaged ChromeOS devices.
        if !sequence_information.has_sequencing_id()
            || !sequence_information.has_generation_id()
            || !sequence_information.has_priority()
            || generation_guid_is_invalid
        {
            return SequenceInformationDictionaryBuilder { result: None };
        }
        let mut result = Dict::new();
        result.insert(
            Self::get_sequencing_id_path().to_string(),
            Value::from(number_to_string(sequence_information.sequencing_id())),
        );
        result.insert(
            Self::get_generation_id_path().to_string(),
            Value::from(number_to_string(sequence_information.generation_id())),
        );
        result.insert(
            Self::get_priority_path().to_string(),
            Value::Int(sequence_information.priority().0),
        );
        if is_chromeos {
            result.insert(
                Self::get_generation_guid_path().to_string(),
                Value::from(sequence_information.generation_guid()),
            );
        }
        SequenceInformationDictionaryBuilder {
            result: Some(result),
        }
    }

    /// `Build()`: takes the dictionary out, as `std::move` does.
    pub fn build(&mut self) -> Option<Dict> {
        self.result.as_mut().map(std::mem::take)
    }

    /// `GetSequencingIdPath()`.
    pub fn get_sequencing_id_path() -> &'static str {
        json_keys::SEQUENCING_ID
    }

    /// `GetGenerationIdPath()`.
    pub fn get_generation_id_path() -> &'static str {
        json_keys::GENERATION_ID
    }

    /// `GetPriorityPath()`.
    pub fn get_priority_path() -> &'static str {
        json_keys::PRIORITY
    }

    /// `GetGenerationGuidPath()`: only written on ChromeOS.
    pub fn get_generation_guid_path() -> &'static str {
        json_keys::GENERATION_GUID
    }
}

/// `EncryptionInfoDictionaryBuilder`.
#[derive(Debug)]
pub struct EncryptionInfoDictionaryBuilder {
    result: Option<Dict>,
}

impl EncryptionInfoDictionaryBuilder {
    /// `EncryptionInfoDictionaryBuilder(encryption_info)`.
    pub fn new(encryption_info: &EncryptionInfo) -> EncryptionInfoDictionaryBuilder {
        // EncryptionInfo requires both fields are set.
        if !encryption_info.has_encryption_key() || !encryption_info.has_public_key_id() {
            return EncryptionInfoDictionaryBuilder { result: None };
        }
        let base64_key = base64_encode(encryption_info.encryption_key());
        let mut encryption_info_dictionary = Dict::new();
        encryption_info_dictionary.insert(
            Self::get_encryption_key_path().to_string(),
            Value::from(base64_key),
        );
        encryption_info_dictionary.insert(
            Self::get_public_key_id_path().to_string(),
            Value::from(number_to_string(encryption_info.public_key_id())),
        );
        EncryptionInfoDictionaryBuilder {
            result: Some(encryption_info_dictionary),
        }
    }

    /// `Build()`: takes the dictionary out, as `std::move` does.
    pub fn build(&mut self) -> Option<Dict> {
        self.result.as_mut().map(std::mem::take)
    }

    /// `GetEncryptionKeyPath()`.
    pub fn get_encryption_key_path() -> &'static str {
        json_keys::ENCRYPTION_KEY
    }

    /// `GetPublicKeyIdPath()`.
    pub fn get_public_key_id_path() -> &'static str {
        json_keys::PUBLIC_KEY_ID
    }
}

/// `CompressionInformationDictionaryBuilder`.
#[derive(Debug)]
pub struct CompressionInformationDictionaryBuilder {
    result: Option<Dict>,
}

impl CompressionInformationDictionaryBuilder {
    /// `CompressionInformationDictionaryBuilder(compression_information)`.
    pub fn new(
        compression_information: &CompressionInformation,
    ) -> CompressionInformationDictionaryBuilder {
        // Ensure that compression_algorithm is valid.
        if !is_valid_compression_algorithm(compression_information.compression_algorithm()) {
            return CompressionInformationDictionaryBuilder { result: None };
        }
        let mut compression_information_dictionary = Dict::new();
        compression_information_dictionary.insert(
            Self::get_compression_algorithm_path().to_string(),
            Value::Int(compression_information.compression_algorithm().0),
        );
        CompressionInformationDictionaryBuilder {
            result: Some(compression_information_dictionary),
        }
    }

    /// `Build()`: takes the dictionary out, as `std::move` does.
    pub fn build(&mut self) -> Option<Dict> {
        self.result.as_mut().map(std::mem::take)
    }

    /// `GetCompressionAlgorithmPath()`.
    pub fn get_compression_algorithm_path() -> &'static str {
        json_keys::COMPRESSION_ALGORITHM
    }
}

/// `CompressionInformation::CompressionAlgorithm_IsValid`.
fn is_valid_compression_algorithm(
    algorithm: chromium_proto::components::reporting::proto::synced::record::CompressionInformation_CompressionAlgorithm,
) -> bool {
    use chromium_proto::wire::EnumType;
    algorithm.is_valid()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;

    use chromium_proto::components::reporting::proto::synced::record::{
        CompressionInformation_CompressionAlgorithm, EncryptionInfo, SequenceInformation,
    };
    use chromium_proto::components::reporting::proto::synced::record_constants::Priority as RecordPriority;
    use chromium_proto::wire::Message;
    use components_reporting_s1::resource_manager::ResourceManager;

    use super::*;

    const GENERATION_ID: i64 = 4321;
    const PRIORITY: RecordPriority = RecordPriority::IMMEDIATE;
    const ENCRYPTION_KEY: &[u8] = b"abcdef";
    const PUBLIC_KEY_ID: i64 = 9876;
    const COMPRESSION_ALGORITHM: CompressionInformation_CompressionAlgorithm =
        CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY;
    /// A fixed UUID in lowercase, which stands for the generation GUID.
    const GENERATION_GUID: &str = "3f9a0c1e-5b7d-4c2a-9e8f-1a2b3c4d5e6f";
    const MEMORY_SIZE: u64 = 4 * 1024 * 1024;

    static SEQUENCING_ID: AtomicI64 = AtomicI64::new(0);

    fn get_next_sequencing_id() -> i64 {
        SEQUENCING_ID.fetch_add(1, Ordering::SeqCst)
    }

    /// `ByteSizeLong()` of a message.
    fn byte_size<M: Message>(message: &M) -> u64 {
        let mut bytes = Vec::new();
        message.encode_to(&mut bytes);
        bytes.len() as u64
    }

    /// The parameters of the TEST_P cases: (need_encryption_key,
    /// is_generation_guid_required, is_chromeos).
    fn parameter_sets() -> Vec<(bool, bool, bool)> {
        let mut sets = Vec::new();
        for need_encryption_key in [false, true] {
            for is_generation_guid_required in [false, true] {
                for is_chromeos in [false, true] {
                    sets.push((
                        need_encryption_key,
                        is_generation_guid_required,
                        is_chromeos,
                    ));
                }
            }
        }
        sets
    }

    fn features() -> FeatureList {
        FeatureList::default()
    }

    fn generate_encrypted_record(
        encrypted_wrapped_record: &[u8],
        set_compression: bool,
    ) -> EncryptedRecord {
        let mut record = EncryptedRecord {
            encrypted_wrapped_record: Some(encrypted_wrapped_record.to_vec()),
            ..EncryptedRecord::default()
        };
        record.sequence_information = Some(SequenceInformation {
            sequencing_id: Some(get_next_sequencing_id()),
            generation_id: Some(GENERATION_ID),
            generation_guid: Some(GENERATION_GUID.to_string()),
            priority: Some(PRIORITY),
            ..SequenceInformation::default()
        });
        record.encryption_info = Some(EncryptionInfo {
            encryption_key: Some(ENCRYPTION_KEY.to_vec()),
            public_key_id: Some(PUBLIC_KEY_ID),
            ..EncryptionInfo::default()
        });
        if set_compression {
            record.compression_information = Some(CompressionInformation {
                compression_algorithm: Some(COMPRESSION_ALGORITHM),
                ..CompressionInformation::default()
            });
        }
        record
    }

    /// `GetRecordListWithCorruptionAtIndex`: the records, with the generation
    /// id of one of them cleared, and the reservation of all of them.
    fn get_record_list_with_corruption_at_index(
        memory: &Arc<ResourceManager>,
        num_records: usize,
        corrupted_record_index: usize,
    ) -> (ScopedReservation, Vec<EncryptedRecord>) {
        assert!(corrupted_record_index < num_records);
        let mut records = Vec::with_capacity(num_records);
        let mut total_reservation = ScopedReservation::new(0, Arc::clone(memory));
        for counter in 0..num_records {
            records.push(generate_encrypted_record(
                format!("TEST_INFO_{counter}").as_bytes(),
                false,
            ));
            let last = records.last().expect("just pushed");
            let mut record_reservation =
                ScopedReservation::new(byte_size(last), Arc::clone(memory));
            assert!(record_reservation.reserved());
            total_reservation.hand_over(&mut record_reservation);
        }
        // Corrupt one record.
        if let Some(sequence_information) = records[corrupted_record_index]
            .sequence_information
            .as_mut()
        {
            sequence_information.generation_id = None;
        }
        (total_reservation, records)
    }

    /// `IsPositiveInteger`.
    fn is_positive_integer(text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        if text.len() == 1 {
            return text.as_bytes()[0].is_ascii_digit();
        }
        !text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit())
    }

    /// `RequestIdMatcher`: a non-empty hexadecimal string.
    fn has_valid_request_id(dict: &Dict) -> bool {
        match dict.get(json_keys::REQUEST_ID) {
            Some(Value::String(request_id)) => {
                !request_id.is_empty() && request_id.bytes().all(|b| b.is_ascii_hexdigit())
            }
            _ => false,
        }
    }

    /// `SequenceInformationRecordMatcher` on a record.
    fn has_valid_sequence_information(record: &Dict, generation_guid_is_required: bool) -> bool {
        let Some(Value::Dict(sequence_information)) = record.get(json_keys::SEQUENCE_INFORMATION)
        else {
            return false;
        };
        if !matches!(
            sequence_information.get(json_keys::PRIORITY),
            Some(Value::Int(_))
        ) {
            return false;
        }
        for id in [json_keys::SEQUENCING_ID, json_keys::GENERATION_ID] {
            match sequence_information.get(id) {
                Some(Value::String(id_value)) if is_positive_integer(id_value) => {}
                _ => return false,
            }
        }
        if generation_guid_is_required {
            match sequence_information.get(json_keys::GENERATION_GUID) {
                Some(Value::String(guid)) if !guid.is_empty() => {}
                _ => return false,
            }
        }
        true
    }

    /// `CompressionInformationRecordMatcher` on a record.
    fn has_valid_compression_information(record: &Dict) -> bool {
        let Some(Value::Dict(compression)) = record.get(json_keys::COMPRESSION_INFORMATION) else {
            return false;
        };
        match compression.get(json_keys::COMPRESSION_ALGORITHM) {
            Some(Value::Int(algorithm)) => (0..=1).contains(algorithm),
            _ => false,
        }
    }

    /// `IsRecordValid()`: the encrypted wrapped record and the sequence information.
    fn is_record_valid(record: &Dict, generation_guid_is_required: bool) -> bool {
        matches!(
            record.get(json_keys::ENCRYPTED_WRAPPED_RECORD),
            Some(Value::String(_))
        ) && has_valid_sequence_information(record, generation_guid_is_required)
    }

    /// `IsDataUploadRequestValid()`: a request id, the list of records, and for
    /// each record the encrypted wrapped record and the sequence information.
    fn is_data_upload_request_valid(request: &Dict, generation_guid_is_required: bool) -> bool {
        if !has_valid_request_id(request) {
            return false;
        }
        let Some(Value::List(records)) = request.get(json_keys::ENCRYPTED_RECORD_LIST) else {
            return false;
        };
        records.iter().all(|record| match record {
            Value::Dict(record) => is_record_valid(record, generation_guid_is_required),
            _ => false,
        })
    }

    /// `IsEncryptionKeyRequestUploadRequestValid(need_key)`.
    fn is_encryption_key_request_valid(request: &Dict, need_key: bool) -> bool {
        if !has_valid_request_id(request) {
            return false;
        }
        let attach = request.get(json_keys::ATTACH_ENCRYPTION_SETTINGS);
        if need_key {
            matches!(attach, Some(Value::Bool(true)))
        } else {
            attach.is_none()
        }
    }

    /// `IsConfigurationFileRequestUploadRequestValid(request_config_file)`.
    fn is_configuration_file_request_valid(request: &Dict, request_config_file: bool) -> bool {
        if !has_valid_request_id(request) {
            return false;
        }
        let version = request.get(json_keys::CONFIGURATION_FILE_VERSION);
        if request_config_file {
            matches!(version, Some(Value::Int(_)))
        } else {
            version.is_none()
        }
    }

    /// `IsSourceRequestUploadRequestValid(client_automated_test)`.
    fn is_source_request_valid(request: &Dict, client_automated_test: bool) -> bool {
        if !has_valid_request_id(request) {
            return false;
        }
        let source = request.get(json_keys::SOURCE);
        if client_automated_test {
            matches!(source, Some(Value::String(_)))
        } else {
            source.is_none()
        }
    }

    /// The records of a request, as dictionaries.
    fn records_of(request: &Dict) -> Vec<Dict> {
        match request.get(json_keys::ENCRYPTED_RECORD_LIST) {
            Some(Value::List(records)) => records
                .iter()
                .filter_map(|record| match record {
                    Value::Dict(dict) => Some(dict.clone()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn generation_guid_not_required_for_managed_browsers_on_non_chromeos_devices() {
        // Set up as CBCM enrolled browser on non-ChromeOS device.
        let sequence_info = SequenceInformation {
            generation_id: Some(12_345_678),
            priority: Some(PRIORITY),
            sequencing_id: Some(0),
            ..SequenceInformation::default()
        };
        assert!(
            SequenceInformationDictionaryBuilder::new(&sequence_info, false, false)
                .build()
                .is_some()
        );
    }

    #[test]
    fn generation_guid_required_for_unmanaged_chromeos_devices() {
        // Set up as an unmanaged ChromeOS device: the generation GUID is required.
        let sequence_info = SequenceInformation {
            generation_id: Some(12_345_678),
            priority: Some(PRIORITY),
            sequencing_id: Some(0),
            ..SequenceInformation::default()
        };
        assert_eq!(
            SequenceInformationDictionaryBuilder::new(&sequence_info, true, true).build(),
            None
        );
    }

    #[test]
    fn accept_encrypted_records_list() {
        for (need_encryption_key, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let memory = ResourceManager::new(MEMORY_SIZE);
            {
                const NUM_RECORDS: usize = 10;
                let mut records = Vec::with_capacity(NUM_RECORDS);
                let mut total_reservation = ScopedReservation::new(0, Arc::clone(&memory));
                for counter in 0..NUM_RECORDS {
                    records.push(generate_encrypted_record(
                        format!("TEST_INFO_{counter}").as_bytes(),
                        false,
                    ));
                    let last = records.last().expect("just pushed");
                    let mut record_reservation =
                        ScopedReservation::new(byte_size(last), Arc::clone(&memory));
                    assert!(record_reservation.reserved());
                    total_reservation.hand_over(&mut record_reservation);
                }
                let mut builder = UploadEncryptedReportingRequestBuilder::new_with_options(
                    &features(),
                    is_chromeos,
                    is_generation_guid_required,
                    need_encryption_key,
                    -1,
                );
                for record in records.clone() {
                    builder.add_record(record, &mut total_reservation);
                }
                let request_payload = builder.build().expect("all records are valid");
                assert!(total_reservation.reserved());
                let generation_guid_required = is_chromeos && is_generation_guid_required;
                assert!(is_data_upload_request_valid(
                    &request_payload,
                    generation_guid_required
                ));
                assert!(is_encryption_key_request_valid(
                    &request_payload,
                    need_encryption_key
                ));

                let record_list = records_of(&request_payload);
                assert_eq!(record_list.len(), records.len());
                let mut verify_reservation = ScopedReservation::new(0, Arc::clone(&memory));
                for (counter, record) in records.into_iter().enumerate() {
                    let mut record_reservation =
                        ScopedReservation::new(byte_size(&record), Arc::clone(&memory));
                    assert!(record_reservation.reserved());
                    verify_reservation.hand_over(&mut record_reservation);
                    let record_value = EncryptedRecordDictionaryBuilder::new(
                        record,
                        &mut verify_reservation,
                        is_generation_guid_required,
                        is_chromeos,
                    )
                    .build()
                    .expect("the record is valid");
                    assert_eq!(record_list[counter], record_value);
                }
            }
            assert_eq!(memory.get_used(), 0);
        }
    }

    #[test]
    fn break_list_on_single_bad_record() {
        for (need_encryption_key, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let memory = ResourceManager::new(MEMORY_SIZE);
            {
                const NUM_RECORDS: usize = 10;
                let (mut reservation, records) =
                    get_record_list_with_corruption_at_index(&memory, NUM_RECORDS, NUM_RECORDS - 2);
                let mut builder = UploadEncryptedReportingRequestBuilder::new_with_options(
                    &features(),
                    is_chromeos,
                    is_generation_guid_required,
                    need_encryption_key,
                    -1,
                );
                for record in records {
                    builder.add_record(record, &mut reservation);
                    assert!(reservation.reserved());
                }
                assert_eq!(builder.build(), None);
            }
            assert_eq!(memory.get_used(), 0);
        }
    }

    #[test]
    fn deny_poorly_formed_encrypted_records() {
        for (_, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let memory = ResourceManager::new(MEMORY_SIZE);
            {
                // Reject empty record.
                let mut record = EncryptedRecord::default();
                let mut empty_record_reservation =
                    ScopedReservation::new(byte_size(&record), Arc::clone(&memory));
                assert!(!empty_record_reservation.reserved()); // Size is 0
                assert_eq!(
                    EncryptedRecordDictionaryBuilder::new(
                        record.clone(),
                        &mut empty_record_reservation,
                        false,
                        is_chromeos,
                    )
                    .build(),
                    None
                );
                assert!(!empty_record_reservation.reserved()); // Reservation is still 0

                // Reject encrypted_wrapped_record without sequence information.
                record.encrypted_wrapped_record = Some(b"Enterprise".to_vec());
                let mut record_reservation =
                    ScopedReservation::new(byte_size(&record), Arc::clone(&memory));
                assert!(record_reservation.reserved());
                assert_eq!(
                    EncryptedRecordDictionaryBuilder::new(
                        record.clone(),
                        &mut record_reservation,
                        false,
                        is_chromeos,
                    )
                    .build(),
                    None
                );

                // Reject incorrectly set sequence information by only setting sequencing id.
                let mut sequence_information = SequenceInformation {
                    sequencing_id: Some(1701),
                    ..SequenceInformation::default()
                };
                record.sequence_information = Some(sequence_information.clone());
                assert_eq!(
                    EncryptedRecordDictionaryBuilder::new(
                        record.clone(),
                        &mut record_reservation,
                        false,
                        is_chromeos,
                    )
                    .build(),
                    None
                );

                // Finish correctly setting sequence information but incorrectly set
                // encryption info.
                sequence_information.generation_id = Some(12_345_678);
                sequence_information.priority = Some(PRIORITY);
                record.sequence_information = Some(sequence_information.clone());
                record.encryption_info = Some(EncryptionInfo {
                    encryption_key: Some(b"Key".to_vec()),
                    ..EncryptionInfo::default()
                });
                assert_eq!(
                    EncryptedRecordDictionaryBuilder::new(
                        record.clone(),
                        &mut record_reservation,
                        false,
                        is_chromeos,
                    )
                    .build(),
                    None
                );

                // Finish correctly setting encryption info - expect complete call.
                if let Some(encryption_info) = record.encryption_info.as_mut() {
                    encryption_info.public_key_id = Some(1234);
                }
                let record_dict = EncryptedRecordDictionaryBuilder::new(
                    record.clone(),
                    &mut record_reservation,
                    false,
                    is_chromeos,
                )
                .build()
                .expect("complete record");
                assert!(is_record_valid(&record_dict, false));
                assert!(record_reservation.reserved());

                // Generation guid is required on an unmanaged ChromeOS device. The
                // generation guid is not set, so the record is refused.
                if is_chromeos && is_generation_guid_required {
                    assert_eq!(
                        EncryptedRecordDictionaryBuilder::new(
                            record.clone(),
                            &mut record_reservation,
                            true,
                            is_chromeos,
                        )
                        .build(),
                        None
                    );
                }

                // Set the generation guid - expect complete call.
                sequence_information.generation_guid = Some(GENERATION_GUID.to_string());
                record.sequence_information = Some(sequence_information);
                let record_dict = EncryptedRecordDictionaryBuilder::new(
                    record,
                    &mut record_reservation,
                    is_generation_guid_required,
                    is_chromeos,
                )
                .build()
                .expect("complete record");
                assert!(is_record_valid(
                    &record_dict,
                    is_chromeos && is_generation_guid_required
                ));
                assert!(record_reservation.reserved());
            }
            assert_eq!(memory.get_used(), 0);
        }
    }

    #[test]
    fn accept_request_id() {
        for (need_encryption_key, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let request_id = create_random_token().to_string();
            let mut builder = UploadEncryptedReportingRequestBuilder::new_with_options(
                &features(),
                is_chromeos,
                is_generation_guid_required,
                need_encryption_key,
                -1,
            );
            builder.set_request_id(&request_id);
            let request_payload = builder.build();
            if need_encryption_key {
                let request_payload = request_payload.expect("request with a key");
                assert!(is_encryption_key_request_valid(
                    &request_payload,
                    need_encryption_key
                ));
                assert_eq!(
                    request_payload.get(json_keys::REQUEST_ID),
                    Some(&Value::from(request_id.as_str()))
                );
            } else {
                // With no `need_encryption_key` request is invalid.
                assert_eq!(request_payload, None);
            }
        }
    }

    #[test]
    fn deny_request_id_when_bad_record_set() {
        for (_, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let memory = ResourceManager::new(MEMORY_SIZE);
            {
                const NUM_RECORDS: usize = 5;
                let (mut reservation, records) =
                    get_record_list_with_corruption_at_index(&memory, NUM_RECORDS, NUM_RECORDS - 2);
                let mut builder = UploadEncryptedReportingRequestBuilder::new_with_options(
                    &features(),
                    is_chromeos,
                    is_generation_guid_required,
                    false,
                    -1,
                );
                for record in records {
                    builder.add_record(record, &mut reservation);
                    assert!(reservation.reserved());
                }
                builder.set_request_id(&create_random_token().to_string());
                assert_eq!(builder.build(), None);
            }
            assert_eq!(memory.get_used(), 0);
        }
    }

    #[test]
    fn dont_build_compression_request_if_no_information() {
        for (_, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let memory = ResourceManager::new(MEMORY_SIZE);
            {
                let compressionless_record = generate_encrypted_record(b"TEST_INFO", false);
                assert!(compressionless_record.compression_information.is_none());
                let mut record_reservation =
                    ScopedReservation::new(byte_size(&compressionless_record), Arc::clone(&memory));
                assert!(record_reservation.reserved());
                let compressionless_payload = EncryptedRecordDictionaryBuilder::new(
                    compressionless_record,
                    &mut record_reservation,
                    is_generation_guid_required,
                    is_chromeos,
                )
                .build()
                .expect("complete record");
                assert!(is_record_valid(
                    &compressionless_payload,
                    is_chromeos && is_generation_guid_required
                ));
                assert!(!compressionless_payload.contains_key(
                    EncryptedRecordDictionaryBuilder::get_compression_information_path()
                ));
            }
            assert_eq!(memory.get_used(), 0);
        }
    }

    #[test]
    fn include_compression_request() {
        for (_, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let memory = ResourceManager::new(MEMORY_SIZE);
            {
                let compressed_record = generate_encrypted_record(b"TEST_INFO", true);
                assert!(compressed_record.compression_information.is_some());
                let mut record_reservation =
                    ScopedReservation::new(byte_size(&compressed_record), Arc::clone(&memory));
                assert!(record_reservation.reserved());
                let compressed_record_payload = EncryptedRecordDictionaryBuilder::new(
                    compressed_record,
                    &mut record_reservation,
                    is_generation_guid_required,
                    is_chromeos,
                )
                .build()
                .expect("complete record");
                assert!(is_record_valid(
                    &compressed_record_payload,
                    is_chromeos && is_generation_guid_required
                ));
                assert!(has_valid_compression_information(
                    &compressed_record_payload
                ));
            }
            assert_eq!(memory.get_used(), 0);
        }
    }

    #[test]
    fn config_file_request_experiment_enabled() {
        for (need_encryption_key, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let mut features = FeatureList::default();
            features.set_enabled(&SHOULD_REQUEST_CONFIGURATION_FILE, true);
            let mut builder = UploadEncryptedReportingRequestBuilder::new_with_options(
                &features,
                is_chromeos,
                is_generation_guid_required,
                need_encryption_key,
                -1,
            );
            let payload_result = builder.build();
            let payload = payload_result.expect("the version is set");
            assert!(is_configuration_file_request_valid(&payload, true));
        }
    }

    #[test]
    fn config_file_request_experiment_disabled() {
        for (need_encryption_key, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let mut features = FeatureList::default();
            features.set_enabled(&SHOULD_REQUEST_CONFIGURATION_FILE, false);
            let mut builder = UploadEncryptedReportingRequestBuilder::new_with_options(
                &features,
                is_chromeos,
                is_generation_guid_required,
                need_encryption_key,
                -1,
            );
            let payload_result = builder.build();
            if need_encryption_key {
                let payload = payload_result.expect("the key is requested");
                assert!(is_configuration_file_request_valid(&payload, false));
            } else {
                // With no `need_encryption_key` the request is invalid - empty.
                assert_eq!(payload_result, None);
            }
        }
    }

    #[test]
    fn client_automated_test_experiment_enabled() {
        for (need_encryption_key, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let mut features = FeatureList::default();
            features.set_enabled(&CLIENT_AUTOMATED_TEST, true);
            let mut builder = UploadEncryptedReportingRequestBuilder::new_with_options(
                &features,
                is_chromeos,
                is_generation_guid_required,
                need_encryption_key,
                -1,
            );
            let payload_result = builder.build();
            let payload = payload_result.expect("the source is set");
            assert!(is_source_request_valid(&payload, true));
            assert_eq!(payload.get(json_keys::SOURCE), Some(&Value::from("tast")));
        }
    }

    #[test]
    fn client_automated_test_experiment_disabled() {
        for (need_encryption_key, is_generation_guid_required, is_chromeos) in parameter_sets() {
            let mut features = FeatureList::default();
            features.set_enabled(&CLIENT_AUTOMATED_TEST, false);
            let mut builder = UploadEncryptedReportingRequestBuilder::new_with_options(
                &features,
                is_chromeos,
                is_generation_guid_required,
                need_encryption_key,
                -1,
            );
            let payload_result = builder.build();
            if need_encryption_key {
                let payload = payload_result.expect("the key is requested");
                assert!(is_source_request_valid(&payload, false));
            } else {
                // With no `need_encryption_key` the request is invalid - empty.
                assert_eq!(payload_result, None);
            }
        }
    }
}
