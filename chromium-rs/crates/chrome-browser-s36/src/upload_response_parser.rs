// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reads the response of a record upload. Port of
//! `chrome/browser/policy/messaging_layer/util/upload_response_parser.{h,cc}`.
//!
//! The C++ `BUILDFLAG(IS_CHROMEOS)` parts are the `Platform::ChromeOs` branch:
//! the generation GUID is read and checked there. `UploadResponseParser::new`
//! is the Linux build. `UploadResponseParser::with_platform` gives either.
//!
//! The C++ `ConfigFile` proto (`configuration_file.pb.h`) is not in
//! `chromium-proto`. The fields that the parser sets are the types of this
//! module. The C++ feature `kShouldRequestConfigurationFile` is checked through
//! the `FeatureList` passed to `config_file`.

use chromium_base::feature::Feature;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64_decode, string_to_int};
use chromium_base::value::{Dict, List, Value};
use chromium_proto::components::reporting::proto::synced::record::{
    EncryptedRecord, SequenceInformation, SignedEncryptionInfo,
};
use chromium_proto::components::reporting::proto::synced::record_constants::{
    Destination, Priority,
};
use components_reporting_s1::status::{error, Status};
use components_services_s2::reporting_errors::{DataLossErrorReason, UMA_DATA_LOSS_ERROR_REASON};
use components_skills_s1::encrypted_reporting_json_keys as json_keys;
use components_skills_s1::statusor::{ErrorStatus, StatusOr};

/// `ConfigFile::BlockedEventConfig`: the fields the parser sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockedEventConfig {
    pub destination: Option<Destination>,
    pub minimum_release_version: Option<i32>,
    pub maximum_release_version: Option<i32>,
}

/// `ConfigFile` (`configuration_file.pb.h`): the fields the parser sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigFile {
    pub version: Option<i32>,
    pub config_file_signature: Option<Vec<u8>>,
    pub blocked_event_configs: Vec<BlockedEventConfig>,
}

/// The build flavor that the C++ selects with `BUILDFLAG(IS_CHROMEOS)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    ChromeOs,
}

/// `BASE_FEATURE(kShouldRequestConfigurationFile, base::FEATURE_DISABLED_BY_DEFAULT)`.
pub const SHOULD_REQUEST_CONFIGURATION_FILE: &Feature = &Feature {
    name: "ShouldRequestConfigurationFile",
    enabled_by_default: false,
};

/// Histogram of the data loss reasons (`kUmaDataLossErrorReason`).
pub const UMA_DATA_LOSS_ERROR_REASON_HISTOGRAM: &str = UMA_DATA_LOSS_ERROR_REASON;

/// Dictionary helpers of `base::DictValue`.
mod dict {
    use super::{Dict, List, Value};

    /// `FindInt`: only an integer value counts.
    pub fn find_int(dict: &Dict, key: &str) -> Option<i32> {
        match dict.get(key) {
            Some(Value::Int(value)) => Some(*value),
            _ => None,
        }
    }

    /// `FindString`.
    pub fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
        match dict.get(key) {
            Some(Value::String(value)) => Some(value.as_str()),
            _ => None,
        }
    }

    /// `FindBool`.
    pub fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
        match dict.get(key) {
            Some(Value::Bool(value)) => Some(*value),
            _ => None,
        }
    }

    /// `FindDict`.
    pub fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
        match dict.get(key) {
            Some(Value::Dict(value)) => Some(value),
            _ => None,
        }
    }

    /// `FindList`.
    pub fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
        match dict.get(key) {
            Some(Value::List(value)) => Some(value),
            _ => None,
        }
    }

    /// `FindDictByDottedPath`: every component but the last is a dictionary.
    pub fn find_dict_by_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a Dict> {
        let mut current = dict;
        let mut parts = path.split('.').peekable();
        while let Some(part) = parts.next() {
            let value = current.get(part)?;
            if parts.peek().is_none() {
                return match value {
                    Value::Dict(found) => Some(found),
                    _ => None,
                };
            }
            match value {
                Value::Dict(inner) => current = inner,
                _ => return None,
            }
        }
        None
    }
}

/// Parses an `int` or a name of `Priority` (`GetPriorityProtoFromSequenceInformationValue`).
fn get_priority_proto_from_sequence_information_value(
    sequence_information: &Dict,
) -> Option<Priority> {
    if let Some(int_priority) = dict::find_int(sequence_information, json_keys::PRIORITY) {
        return Some(Priority(int_priority));
    }
    let text = dict::find_string(sequence_information, json_keys::PRIORITY)?;
    // `Priority_Parse`: only a name of the enum.
    (0..=PRIORITY_MAX).map(Priority).find(|p| p.name() == text)
}

/// The largest value of the `Priority` enum.
const PRIORITY_MAX: i32 = 7;

/// `Priority_IsValid`: the values of the enum.
fn priority_is_valid(priority: Priority) -> bool {
    (0..=PRIORITY_MAX).contains(&priority.0)
}

/// The largest value of the `Destination` enum.
const DESTINATION_MAX: i32 = 64;

/// `Destination_Parse`: only a name of the enum.
fn destination_parse(text: &str) -> Option<Destination> {
    (0..=DESTINATION_MAX)
        .map(Destination)
        .find(|d| !d.name().is_empty() && d.name() == text)
}

/// Returns `(sequencing_id, generation_id)` if both parse as numbers, and the
/// generation id is not zero.
fn parse_sequencing_id_and_generation_id(
    sequencing_id: &str,
    generation_id: &str,
) -> StatusOr<(i64, i64)> {
    let Some(seq_id) = string_to_int::<i64>(sequencing_id) else {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Could not parse sequencing id.",
        )));
    };
    let gen_id = match string_to_int::<i64>(generation_id) {
        Some(gen_id) if gen_id != 0 => gen_id,
        _ => {
            return Err(ErrorStatus::new(Status::new(
                error::INVALID_ARGUMENT,
                "Could not parse generation id.",
            )));
        }
    };
    Ok((seq_id, gen_id))
}

/// The `Destination` of a config. "" means missing, and `UNDEFINED_DESTINATION`
/// is rejected.
fn get_destination_proto(destination: &str) -> StatusOr<Destination> {
    if destination.is_empty() {
        return Err(ErrorStatus::new(Status::new(
            error::NOT_FOUND,
            "Field destination is missing from ConfigFile",
        )));
    }
    let Some(parsed) = destination_parse(destination) else {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Unable to parse destination from ConfigFile",
        )));
    };
    // Reject undefined destination.
    if parsed == Destination::UNDEFINED_DESTINATION {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Received UNDEFINED_DESTINATION",
        )));
    }
    Ok(parsed)
}

/// `GetConfigurationProtoFromDict`.
fn get_configuration_proto_from_dict(file: &Dict) -> StatusOr<ConfigFile> {
    let mut config_file = ConfigFile::default();

    // Handle the version.
    let Some(version) = dict::find_int(file, json_keys::CONFIGURATION_FILE_VERSION_RESPONSE) else {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Field version is missing from configurationFile",
        )));
    };
    config_file.version = Some(version);

    // Handle the signature.
    let Some(signature_text) = dict::find_string(file, json_keys::CONFIGURATION_FILE_SIGNATURE)
        .filter(|text| !text.is_empty())
    else {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Field configFileSignature is missing from configurationFile",
        )));
    };
    let Some(signature) = base64_decode(signature_text) else {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Unable to decode configFileSignature",
        )));
    };
    config_file.config_file_signature = Some(signature);

    let Some(event_configs) = dict::find_list(file, json_keys::BLOCKED_EVENT_CONFIGS) else {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Field blockedEventConfigs is missing from configurationFile",
        )));
    };

    // Parse the list of event configs.
    for entry in event_configs {
        let mut current_config = BlockedEventConfig::default();
        let Value::Dict(entry_dict) = entry else {
            return Err(ErrorStatus::new(Status::new(
                error::INVALID_ARGUMENT,
                "Empty event config in configurationFile",
            )));
        };
        if entry_dict.is_empty() {
            return Err(ErrorStatus::new(Status::new(
                error::INVALID_ARGUMENT,
                "Empty event config in configurationFile",
            )));
        }

        // Find the destination and turn it into a proto.
        let destination = dict::find_string(entry_dict, json_keys::CONFIGURATION_FILE_DESTINATION)
            .unwrap_or_default();
        current_config.destination = Some(get_destination_proto(destination)?);

        // The minimum and maximum release versions are optional.
        current_config.minimum_release_version = dict::find_int(
            entry_dict,
            json_keys::CONFIGURATION_FILE_MINIMUM_RELEASE_VERSION,
        );
        current_config.maximum_release_version = dict::find_int(
            entry_dict,
            json_keys::CONFIGURATION_FILE_MAXIMUM_RELEASE_VERSION,
        );
        config_file.blocked_event_configs.push(current_config);
    }
    Ok(config_file)
}

/// `generation_guid` can be parsed as a GUID, or need not be parsed for a
/// device that does not have one (ChromeOS).
fn generation_guid_is_valid(is_generation_guid_required: bool, generation_guid: &str) -> bool {
    if generation_guid.is_empty() && !is_generation_guid_required {
        // A legacy managed device that is not required to have a generation guid.
        return true;
    }
    parse_uuid_case_insensitive(generation_guid).is_some()
}

/// `base::Uuid::ParseCaseInsensitive(text).is_valid()`: 36 characters in the
/// form 8-4-4-4-12 with hexadecimal digits, in any case.
fn parse_uuid_case_insensitive(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    if bytes.len() != 36 {
        return None;
    }
    for (index, byte) in bytes.iter().enumerate() {
        let is_hyphen_place = matches!(index, 8 | 13 | 18 | 23);
        let valid = if is_hyphen_place {
            *byte == b'-'
        } else {
            byte.is_ascii_hexdigit()
        };
        if !valid {
            return None;
        }
    }
    Some(text)
}

/// `IsMissingGenerationGuid` (ChromeOS).
fn is_missing_generation_guid(
    is_generation_guid_required: bool,
    generation_guid: Option<&str>,
) -> bool {
    if !is_generation_guid_required {
        return false;
    }
    generation_guid.is_none_or(str::is_empty)
}

/// `IsMissingSequenceInformation`.
fn is_missing_sequence_information(
    platform: Platform,
    is_generation_guid_required: bool,
    sequencing_id: Option<&str>,
    generation_id: Option<&str>,
    priority: Option<Priority>,
    generation_guid: Option<&str>,
) -> bool {
    sequencing_id.is_none()
        || generation_id.is_none()
        || generation_id.is_some_and(str::is_empty)
        || (platform == Platform::ChromeOs
            && is_missing_generation_guid(is_generation_guid_required, generation_guid))
        || priority.is_none_or(|p| !priority_is_valid(p))
}

/// `SequenceInformationValueToProto`.
fn sequence_information_value_to_proto(
    platform: Platform,
    is_generation_guid_required: bool,
    sequence_information_dict: &Dict,
) -> StatusOr<SequenceInformation> {
    let sequencing_id = dict::find_string(sequence_information_dict, json_keys::SEQUENCING_ID);
    let generation_id = dict::find_string(sequence_information_dict, json_keys::GENERATION_ID);
    let generation_guid = dict::find_string(sequence_information_dict, json_keys::GENERATION_GUID);
    let priority = get_priority_proto_from_sequence_information_value(sequence_information_dict);

    // If required sequence information is missing or malformed, return an error.
    // `generation_guid` may be empty: managed devices may not have it.
    if is_missing_sequence_information(
        platform,
        is_generation_guid_required,
        sequencing_id,
        generation_id,
        priority,
        generation_guid,
    ) {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            format!(
                "Provided value lacks some fields required by SequenceInformation proto: {}",
                Value::Dict(sequence_information_dict.clone()).to_json()
            ),
        )));
    }
    let (Some(sequencing_id), Some(generation_id), Some(priority)) =
        (sequencing_id, generation_id, priority)
    else {
        return Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Provided value lacks some fields required by SequenceInformation proto",
        )));
    };
    let (seq_id, gen_id) = parse_sequencing_id_and_generation_id(sequencing_id, generation_id)?;

    let mut proto = SequenceInformation {
        sequencing_id: Some(seq_id),
        generation_id: Some(gen_id),
        priority: Some(priority),
        ..SequenceInformation::default()
    };

    if platform == Platform::ChromeOs {
        // If `generation_guid` does not exist, it is an empty string.
        let gen_guid = generation_guid.unwrap_or_default();
        if !generation_guid_is_valid(is_generation_guid_required, gen_guid) {
            return Err(ErrorStatus::new(Status::new(
                error::INVALID_ARGUMENT,
                format!(
                    "Provided value did not conform to a valid SequenceInformation proto. Invalid generation guid : {}",
                    Value::Dict(sequence_information_dict.clone()).to_json()
                ),
            )));
        }
        proto.generation_guid = Some(gen_guid.to_owned());
    }
    Ok(proto)
}

/// `HandleFailedUploadedSequenceInformation`: the gap record for a record that
/// failed permanently, if it is the next one after the highest successful one.
fn handle_failed_uploaded_sequence_information(
    platform: Platform,
    is_generation_guid_required: bool,
    highest_sequence_information: &SequenceInformation,
    sequence_information_dict: &Dict,
    histograms: &Histograms,
) -> StatusOr<EncryptedRecord> {
    let sequence_information = sequence_information_value_to_proto(
        platform,
        is_generation_guid_required,
        sequence_information_dict,
    )?;

    // `sequence_information` should be of the same generation, generation guid,
    // and priority as `highest_sequence_information`, and have the next
    // sequencing id.
    let highest_sequencing_id = highest_sequence_information
        .sequencing_id
        .unwrap_or_default();
    if sequence_information.generation_id.unwrap_or_default()
        != highest_sequence_information
            .generation_id
            .unwrap_or_default()
        || sequence_information
            .generation_guid
            .as_deref()
            .unwrap_or_default()
            != highest_sequence_information
                .generation_guid
                .as_deref()
                .unwrap_or_default()
        || sequence_information.priority != highest_sequence_information.priority
        || sequence_information.sequencing_id.unwrap_or_default()
            != highest_sequencing_id.wrapping_add(1)
    {
        histograms.record(
            UMA_DATA_LOSS_ERROR_REASON_HISTOGRAM,
            DataLossErrorReason::FailedUploadContainsInvalidSequenceInformation as i64,
        );
        return Err(ErrorStatus::new(Status::new(
            error::DATA_LOSS,
            format!(
                "Record was unprocessable by the server: {}",
                Value::Dict(sequence_information_dict.clone()).to_json()
            ),
        )));
    }

    // Build a gap record and return it.
    Ok(EncryptedRecord {
        sequence_information: Some(sequence_information),
        ..EncryptedRecord::default()
    })
}

/// Parses the response of an upload (`UploadResponseParser`).
///
/// The response has these fields: `lastSucceedUploadedRecord` (sequence
/// information), `firstFailedUploadedRecord` (the failed record and its
/// status), `encryptionSettings`, `forceConfirm`, `configurationFile` and
/// `enableUploadSizeAdjustment`.
#[derive(Clone, Debug)]
pub struct UploadResponseParser {
    platform: Platform,
    is_generation_guid_required: bool,
    response: Dict,
}

impl UploadResponseParser {
    /// The parser of the Linux build.
    pub fn new(is_generation_guid_required: bool, response: Dict) -> Self {
        Self::with_platform(Platform::Linux, is_generation_guid_required, response)
    }

    /// The parser of the given build flavor.
    pub fn with_platform(
        platform: Platform,
        is_generation_guid_required: bool,
        response: Dict,
    ) -> Self {
        Self {
            platform,
            is_generation_guid_required,
            response,
        }
    }

    /// The sequence information of the last successfully uploaded record.
    pub fn last_successfully_uploaded_record_sequence_info(&self) -> StatusOr<SequenceInformation> {
        let Some(last_successfully_uploaded_record_sequence_info) =
            dict::find_dict(&self.response, json_keys::LAST_SUCCEED_UPLOADED_RECORD)
        else {
            return Err(ErrorStatus::new(Status::new(
                error::NOT_FOUND,
                format!(
                    "Server responded with no lastSucceedUploadedRecord{}",
                    Value::Dict(self.response.clone()).to_json()
                ),
            )));
        };
        sequence_information_value_to_proto(
            self.platform,
            self.is_generation_guid_required,
            last_successfully_uploaded_record_sequence_info,
        )
    }

    /// The encryption settings of the response. The server can attach them to
    /// any response.
    pub fn encryption_settings(&self) -> StatusOr<SignedEncryptionInfo> {
        let Some(signed_encryption_key_record) =
            dict::find_dict(&self.response, json_keys::ENCRYPTION_SETTINGS)
        else {
            return Err(ErrorStatus::new(Status::new(
                error::NOT_FOUND,
                "No encryption settings",
            )));
        };

        let public_key = dict::find_string(signed_encryption_key_record, json_keys::PUBLIC_KEY)
            .and_then(base64_decode);
        let Some(public_key) = public_key else {
            return Err(ErrorStatus::new(Status::new(
                error::FAILED_PRECONDITION,
                "Public encryption key is malformed or missing",
            )));
        };

        let Some(public_key_id) =
            dict::find_int(signed_encryption_key_record, json_keys::PUBLIC_KEY_ID)
        else {
            return Err(ErrorStatus::new(Status::new(
                error::FAILED_PRECONDITION,
                "Public encryption key ID is missing",
            )));
        };

        let public_key_signature = dict::find_string(
            signed_encryption_key_record,
            json_keys::PUBLIC_KEY_SIGNATURE,
        )
        .and_then(base64_decode);
        let Some(public_key_signature) = public_key_signature else {
            return Err(ErrorStatus::new(Status::new(
                error::FAILED_PRECONDITION,
                "Encryption settings signature missing or malformed",
            )));
        };

        Ok(SignedEncryptionInfo {
            public_asymmetric_key: Some(public_key),
            public_key_id: Some(public_key_id),
            signature: Some(public_key_signature),
            ..SignedEncryptionInfo::default()
        })
    }

    /// The configuration file of the response. It is read only if
    /// `features` enables `kShouldRequestConfigurationFile`.
    pub fn config_file(&self, features: &FeatureList) -> StatusOr<ConfigFile> {
        if !features.is_enabled(SHOULD_REQUEST_CONFIGURATION_FILE) {
            return Err(ErrorStatus::new(Status::new(
                error::FAILED_PRECONDITION,
                "Config file attachment not enabled",
            )));
        }

        // The server attaches the configuration file if the client requested it.
        let Some(signed_configuration_file_record) =
            dict::find_dict(&self.response, json_keys::CONFIGURATION_FILE)
        else {
            return Err(ErrorStatus::new(Status::new(
                error::NOT_FOUND,
                "Config file not attached",
            )));
        };
        get_configuration_proto_from_dict(signed_configuration_file_record)
    }

    /// The gap record for a permanent failure. It stands in for the failed
    /// record, which the server accepts in the next response. Without a gap, the
    /// result is a data loss error. `histograms` receives the data loss reason.
    pub fn gap_record_for_permanent_failure(
        &self,
        histograms: &Histograms,
    ) -> StatusOr<EncryptedRecord> {
        let Some(failed_uploaded_record) = dict::find_dict_by_dotted_path(
            &self.response,
            &format!(
                "{}.{}",
                json_keys::FIRST_FAILED_UPLOADED_RECORD,
                json_keys::FAILED_UPLOADED_RECORD
            ),
        ) else {
            return Err(ErrorStatus::new(Status::new(
                error::NOT_FOUND,
                "No permanent failures reporting",
            )));
        };

        // If the record is after the current highest sequence information, the
        // gap record is returned. The server reports success for the gap record,
        // and the highest sequence information is updated in the next response.
        let last_succeed_uploaded = self.last_successfully_uploaded_record_sequence_info()?;
        handle_failed_uploaded_sequence_information(
            self.platform,
            self.is_generation_guid_required,
            &last_succeed_uploaded,
            failed_uploaded_record,
            histograms,
        )
    }

    /// True iff the response has the force confirm flag set to true.
    pub fn force_confirm_flag(&self) -> bool {
        dict::find_bool(&self.response, json_keys::FORCE_CONFIRM) == Some(true)
    }

    /// True iff the response has the upload size adjustment flag set to true.
    pub fn enable_upload_size_adjustment(&self) -> bool {
        dict::find_bool(&self.response, json_keys::ENABLE_UPLOAD_SIZE_ADJUSTMENT) == Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_reporting_s1::status::error;

    const K_PRIORITY: Priority = Priority::FAST_BATCH;
    const K_SEQUENCING_ID: i64 = 10;
    const K_GENERATION_ID: i64 = 1234;
    const K_ENCRYPTION_KEY: &str = "Encryption_Key";
    const K_PUBLIC_KEY_ID: i32 = 12345;
    const K_ENCRYPTION_SIGNATURE: &str = "Encryption_Signature";
    const K_CONFIG_VERSION: i32 = 11;
    const K_CONFIG_SIGNATURE: &str = "Config_Signature";
    const K_GENERATION_GUID: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";

    /// `ComposeSequencingInfo`. The priority is written as a number when
    /// `as_number` is set, and as its name otherwise.
    fn compose_sequencing_info(
        priority: Option<Priority>,
        as_number: bool,
        sequencing_id: Option<i64>,
        generation_id: Option<i64>,
        generation_guid: Option<&str>,
    ) -> Dict {
        let mut seq_info = Dict::new();
        if let Some(priority) = priority {
            let value = if as_number {
                Value::Int(priority.0)
            } else {
                Value::String(priority.name().to_owned())
            };
            seq_info.insert(json_keys::PRIORITY.to_owned(), value);
        }
        if let Some(id) = sequencing_id {
            seq_info.insert(
                json_keys::SEQUENCING_ID.to_owned(),
                Value::String(id.to_string()),
            );
        }
        if let Some(id) = generation_id {
            seq_info.insert(
                json_keys::GENERATION_ID.to_owned(),
                Value::String(id.to_string()),
            );
        }
        if let Some(guid) = generation_guid {
            seq_info.insert(
                json_keys::GENERATION_GUID.to_owned(),
                Value::String(guid.to_owned()),
            );
        }
        seq_info
    }

    /// `ResponseBuilder`.
    #[derive(Default)]
    struct ResponseBuilder {
        result: Dict,
    }

    impl ResponseBuilder {
        fn set_force_confirm(&mut self) {
            self.result
                .insert(json_keys::FORCE_CONFIRM.to_owned(), Value::Bool(true));
        }

        fn set_enable_upload_size_adjustment(&mut self) {
            self.result.insert(
                json_keys::ENABLE_UPLOAD_SIZE_ADJUSTMENT.to_owned(),
                Value::Bool(true),
            );
        }

        fn set_encryption_settings(&mut self) {
            let mut settings = Dict::new();
            settings.insert(
                json_keys::PUBLIC_KEY.to_owned(),
                Value::String(base64_encode(K_ENCRYPTION_KEY.as_bytes())),
            );
            settings.insert(
                json_keys::PUBLIC_KEY_ID.to_owned(),
                Value::Int(K_PUBLIC_KEY_ID),
            );
            settings.insert(
                json_keys::PUBLIC_KEY_SIGNATURE.to_owned(),
                Value::String(base64_encode(K_ENCRYPTION_SIGNATURE.as_bytes())),
            );
            self.result.insert(
                json_keys::ENCRYPTION_SETTINGS.to_owned(),
                Value::Dict(settings),
            );
        }

        fn set_config_file(&mut self) {
            let mut config = Dict::new();
            config.insert(
                json_keys::CONFIGURATION_FILE_VERSION_RESPONSE.to_owned(),
                Value::Int(K_CONFIG_VERSION),
            );
            config.insert(
                json_keys::CONFIGURATION_FILE_SIGNATURE.to_owned(),
                Value::String(base64_encode(K_CONFIG_SIGNATURE.as_bytes())),
            );
            config.insert(
                json_keys::BLOCKED_EVENT_CONFIGS.to_owned(),
                Value::List(Vec::new()),
            );
            self.result.insert(
                json_keys::CONFIGURATION_FILE.to_owned(),
                Value::Dict(config),
            );
        }

        fn set_last_successful_record(&mut self, seq_info: Dict) {
            self.result.insert(
                json_keys::LAST_SUCCEED_UPLOADED_RECORD.to_owned(),
                Value::Dict(seq_info),
            );
        }

        fn set_first_failed_record(&mut self, seq_info: Dict, status: &Status) {
            let mut failure_status = Dict::new();
            failure_status.insert(
                json_keys::ERROR_CODE.to_owned(),
                Value::Int(status.error_code()),
            );
            failure_status.insert(
                json_keys::ERROR_MESSAGE.to_owned(),
                Value::String(status.error_message().to_owned()),
            );
            let mut failure_info = Dict::new();
            failure_info.insert(
                json_keys::FAILED_UPLOADED_RECORD.to_owned(),
                Value::Dict(seq_info),
            );
            failure_info.insert(
                json_keys::FAILURE_STATUS.to_owned(),
                Value::Dict(failure_status),
            );
            self.result.insert(
                json_keys::FIRST_FAILED_UPLOADED_RECORD.to_owned(),
                Value::Dict(failure_info),
            );
        }

        fn build(self) -> Dict {
            self.result
        }
    }

    /// Standard base64, as `base::Base64Encode`.
    fn base64_encode(bytes: &[u8]) -> String {
        chromium_base::strings::base64_encode(bytes)
    }

    /// `CommonExpectation` for the Linux build, with the given flags.
    struct Flags {
        need_encryption_key: bool,
        force_confirm: bool,
        enable_upload_size_adjustment: bool,
        config_file: bool,
    }

    fn build_response(flags: &Flags) -> ResponseBuilder {
        let mut builder = ResponseBuilder::default();
        if flags.config_file {
            builder.set_config_file();
        }
        if flags.force_confirm {
            builder.set_force_confirm();
        }
        if flags.enable_upload_size_adjustment {
            builder.set_enable_upload_size_adjustment();
        }
        if flags.need_encryption_key {
            builder.set_encryption_settings();
        }
        builder
    }

    fn common_expectation(response: &UploadResponseParser, flags: &Flags, features: &FeatureList) {
        assert_eq!(response.force_confirm_flag(), flags.force_confirm);
        assert_eq!(
            response.enable_upload_size_adjustment(),
            flags.enable_upload_size_adjustment
        );
        if flags.need_encryption_key {
            let info = response.encryption_settings().expect("encryption settings");
            assert_eq!(
                info.public_asymmetric_key.as_deref(),
                Some(K_ENCRYPTION_KEY.as_bytes())
            );
            assert_eq!(info.public_key_id, Some(K_PUBLIC_KEY_ID));
            assert_eq!(
                info.signature.as_deref(),
                Some(K_ENCRYPTION_SIGNATURE.as_bytes())
            );
        } else {
            assert_eq!(
                response.encryption_settings().unwrap_err().error_code(),
                error::NOT_FOUND
            );
        }
        if flags.config_file {
            let config = response.config_file(features).expect("config file");
            assert_eq!(config.version, Some(K_CONFIG_VERSION));
            assert_eq!(
                config.config_file_signature.as_deref(),
                Some(K_CONFIG_SIGNATURE.as_bytes())
            );
        } else {
            assert_eq!(
                response.config_file(features).unwrap_err().error_code(),
                error::FAILED_PRECONDITION
            );
        }
        let histograms = Histograms::default();
        assert_eq!(
            response
                .gap_record_for_permanent_failure(&histograms)
                .unwrap_err()
                .error_code(),
            error::NOT_FOUND
        );
    }

    fn all_flag_combinations() -> Vec<Flags> {
        let mut out = Vec::new();
        for bits in 0..16u32 {
            out.push(Flags {
                need_encryption_key: bits & 1 != 0,
                force_confirm: bits & 2 != 0,
                enable_upload_size_adjustment: bits & 4 != 0,
                config_file: bits & 8 != 0,
            });
        }
        out
    }

    fn features_for(flags: &Flags) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(SHOULD_REQUEST_CONFIGURATION_FILE, flags.config_file);
        features
    }

    /// Runs `check` on every flag combination, with the config file feature
    /// matching each combination.
    fn for_each_flags(check: impl Fn(&Flags, &FeatureList, ResponseBuilder)) {
        for flags in all_flag_combinations() {
            let features = features_for(&flags);
            let builder = build_response(&flags);
            check(&flags, &features, builder);
        }
    }

    /// The guid that the ChromeOS build reads, and the Linux build does not.
    fn expected_generation_guid(platform: Platform) -> Option<&'static str> {
        match platform {
            Platform::ChromeOs => Some(K_GENERATION_GUID),
            Platform::Linux => None,
        }
    }

    /// The tests that the C++ runs on both builds.
    const BOTH_PLATFORMS: [Platform; 2] = [Platform::Linux, Platform::ChromeOs];

    /// The tests that the C++ runs only on ChromeOS (`#if BUILDFLAG(IS_CHROMEOS)`).
    const CHROME_OS_ONLY: [Platform; 1] = [Platform::ChromeOs];

    #[test]
    fn successful_upload() {
        for platform in BOTH_PLATFORMS {
            for_each_flags(|flags, features, mut builder| {
                builder.set_last_successful_record(compose_sequencing_info(
                    Some(K_PRIORITY),
                    true,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    Some(K_GENERATION_GUID),
                ));
                let response = UploadResponseParser::with_platform(platform, true, builder.build());
                common_expectation(&response, flags, features);
                let info = response
                    .last_successfully_uploaded_record_sequence_info()
                    .expect("sequence info");
                assert_eq!(info.priority, Some(K_PRIORITY));
                assert_eq!(info.sequencing_id, Some(K_SEQUENCING_ID));
                assert_eq!(info.generation_id, Some(K_GENERATION_ID));
                assert_eq!(
                    info.generation_guid.as_deref(),
                    expected_generation_guid(platform)
                );
            });
        }
    }

    #[test]
    fn priority_as_name_or_number() {
        for as_number in [true, false] {
            let mut builder = ResponseBuilder::default();
            builder.set_last_successful_record(compose_sequencing_info(
                Some(K_PRIORITY),
                as_number,
                Some(K_SEQUENCING_ID),
                Some(K_GENERATION_ID),
                None,
            ));
            let response = UploadResponseParser::new(false, builder.build());
            assert_eq!(
                response
                    .last_successfully_uploaded_record_sequence_info()
                    .expect("sequence info")
                    .priority,
                Some(K_PRIORITY)
            );
        }
    }

    #[test]
    fn missing_priority_field() {
        for platform in BOTH_PLATFORMS {
            for_each_flags(|flags, features, mut builder| {
                builder.set_last_successful_record(compose_sequencing_info(
                    None,
                    true,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    Some(K_GENERATION_GUID),
                ));
                let response = UploadResponseParser::with_platform(platform, true, builder.build());
                common_expectation(&response, flags, features);
                assert_eq!(
                    response
                        .last_successfully_uploaded_record_sequence_info()
                        .unwrap_err()
                        .error_code(),
                    error::INVALID_ARGUMENT
                );
            });
        }
    }

    #[test]
    fn invalid_priority_field() {
        for platform in BOTH_PLATFORMS {
            for_each_flags(|flags, features, mut builder| {
                let mut seq_info = compose_sequencing_info(
                    Some(K_PRIORITY),
                    false,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    Some(K_GENERATION_GUID),
                );
                seq_info.insert(
                    json_keys::PRIORITY.to_owned(),
                    Value::String("abc".to_owned()),
                );
                builder.set_last_successful_record(seq_info);
                let response = UploadResponseParser::with_platform(platform, true, builder.build());
                common_expectation(&response, flags, features);
                assert_eq!(
                    response
                        .last_successfully_uploaded_record_sequence_info()
                        .unwrap_err()
                        .error_code(),
                    error::INVALID_ARGUMENT
                );
            });
        }
    }

    #[test]
    fn missing_sequence_information() {
        for platform in BOTH_PLATFORMS {
            for_each_flags(|flags, features, mut builder| {
                let mut seq_info = compose_sequencing_info(
                    Some(K_PRIORITY),
                    true,
                    None,
                    Some(K_GENERATION_ID),
                    Some(K_GENERATION_GUID),
                );
                seq_info.insert(
                    json_keys::PRIORITY.to_owned(),
                    Value::String("abc".to_owned()),
                );
                builder.set_last_successful_record(seq_info);
                let response = UploadResponseParser::with_platform(platform, true, builder.build());
                common_expectation(&response, flags, features);
                assert_eq!(
                    response
                        .last_successfully_uploaded_record_sequence_info()
                        .unwrap_err()
                        .error_code(),
                    error::INVALID_ARGUMENT
                );
            });
        }
    }

    #[test]
    fn contains_generation_guid() {
        for platform in BOTH_PLATFORMS {
            for_each_flags(|flags, features, mut builder| {
                builder.set_last_successful_record(compose_sequencing_info(
                    Some(K_PRIORITY),
                    true,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    Some(K_GENERATION_GUID),
                ));
                let dict = builder.build();
                // The generation guid is in the response.
                assert_eq!(
                    dict::find_dict(&dict, json_keys::LAST_SUCCEED_UPLOADED_RECORD)
                        .and_then(|info| dict::find_string(info, json_keys::GENERATION_GUID)),
                    Some(K_GENERATION_GUID)
                );
                let response = UploadResponseParser::with_platform(platform, true, dict);
                common_expectation(&response, flags, features);
                let info = response
                    .last_successfully_uploaded_record_sequence_info()
                    .expect("sequence info");
                assert_eq!(info.priority, Some(K_PRIORITY));
                assert_eq!(info.sequencing_id, Some(K_SEQUENCING_ID));
                assert_eq!(info.generation_id, Some(K_GENERATION_ID));
                assert_eq!(
                    info.generation_guid.as_deref(),
                    expected_generation_guid(platform)
                );
            });
        }
    }

    #[test]
    fn invalid_generation_guid() {
        for platform in CHROME_OS_ONLY {
            for_each_flags(|flags, features, mut builder| {
                builder.set_last_successful_record(compose_sequencing_info(
                    Some(K_PRIORITY),
                    true,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    Some("invalid-generation-guid"),
                ));
                let response = UploadResponseParser::with_platform(platform, true, builder.build());
                common_expectation(&response, flags, features);
                assert_eq!(
                    response
                        .last_successfully_uploaded_record_sequence_info()
                        .unwrap_err()
                        .error_code(),
                    error::INVALID_ARGUMENT
                );
            });
        }
    }

    #[test]
    fn missing_generation_guid_fails_when_required() {
        for platform in CHROME_OS_ONLY {
            for_each_flags(|flags, features, mut builder| {
                builder.set_last_successful_record(compose_sequencing_info(
                    Some(K_PRIORITY),
                    true,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    None,
                ));
                let response = UploadResponseParser::with_platform(platform, true, builder.build());
                common_expectation(&response, flags, features);
                assert_eq!(
                    response
                        .last_successfully_uploaded_record_sequence_info()
                        .unwrap_err()
                        .error_code(),
                    error::INVALID_ARGUMENT
                );
            });
        }
    }

    #[test]
    fn missing_generation_guid_ok_when_not_required() {
        for platform in CHROME_OS_ONLY {
            for_each_flags(|flags, features, mut builder| {
                builder.set_last_successful_record(compose_sequencing_info(
                    Some(K_PRIORITY),
                    true,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    None,
                ));
                let response =
                    UploadResponseParser::with_platform(platform, false, builder.build());
                common_expectation(&response, flags, features);
                let info = response
                    .last_successfully_uploaded_record_sequence_info()
                    .expect("sequence info");
                assert_eq!(info.priority, Some(K_PRIORITY));
                assert_eq!(info.sequencing_id, Some(K_SEQUENCING_ID));
                assert_eq!(info.generation_id, Some(K_GENERATION_ID));
                assert_eq!(info.generation_guid.as_deref(), Some(""));
            });
        }
    }

    #[test]
    fn gap_upon_permanent_failure() {
        for platform in BOTH_PLATFORMS {
            for_each_flags(|_flags, _features, mut builder| {
                builder.set_last_successful_record(compose_sequencing_info(
                    Some(K_PRIORITY),
                    true,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    Some(K_GENERATION_GUID),
                ));
                // A matching failure: the next sequencing id.
                builder.set_first_failed_record(
                    compose_sequencing_info(
                        Some(K_PRIORITY),
                        true,
                        Some(K_SEQUENCING_ID + 1),
                        Some(K_GENERATION_ID),
                        Some(K_GENERATION_GUID),
                    ),
                    &Status::new(error::UNAUTHENTICATED, "Authentication failure"),
                );
                let response = UploadResponseParser::with_platform(platform, true, builder.build());
                let info = response
                    .last_successfully_uploaded_record_sequence_info()
                    .expect("sequence info");
                assert_eq!(info.priority, Some(K_PRIORITY));
                assert_eq!(info.sequencing_id, Some(K_SEQUENCING_ID));
                assert_eq!(
                    info.generation_guid.as_deref(),
                    expected_generation_guid(platform)
                );
                assert_eq!(info.generation_id, Some(K_GENERATION_ID));

                let histograms = Histograms::default();
                let gap = response
                    .gap_record_for_permanent_failure(&histograms)
                    .expect("gap record");
                let gap_info = gap.sequence_information.expect("sequence information");
                assert_eq!(gap_info.priority, Some(K_PRIORITY));
                assert_eq!(gap_info.sequencing_id, Some(K_SEQUENCING_ID + 1));
                assert_eq!(
                    gap_info.generation_guid.as_deref(),
                    expected_generation_guid(platform)
                );
                assert_eq!(gap_info.generation_id, Some(K_GENERATION_ID));
                assert!(histograms
                    .samples(UMA_DATA_LOSS_ERROR_REASON_HISTOGRAM)
                    .is_empty());
            });
        }
    }

    #[test]
    fn gap_upon_permanent_failure_loss() {
        for platform in BOTH_PLATFORMS {
            for_each_flags(|_flags, _features, mut builder| {
                builder.set_last_successful_record(compose_sequencing_info(
                    Some(K_PRIORITY),
                    true,
                    Some(K_SEQUENCING_ID),
                    Some(K_GENERATION_ID),
                    Some(K_GENERATION_GUID),
                ));
                // A mismatching failure: the same sequencing id as the last success.
                builder.set_first_failed_record(
                    compose_sequencing_info(
                        Some(K_PRIORITY),
                        true,
                        Some(K_SEQUENCING_ID),
                        Some(K_GENERATION_ID),
                        Some(K_GENERATION_GUID),
                    ),
                    &Status::new(error::UNAUTHENTICATED, "Authentication failure"),
                );
                let response = UploadResponseParser::with_platform(platform, true, builder.build());
                let info = response
                    .last_successfully_uploaded_record_sequence_info()
                    .expect("sequence info");
                assert_eq!(info.sequencing_id, Some(K_SEQUENCING_ID));
                let histograms = Histograms::default();
                assert_eq!(
                    response
                        .gap_record_for_permanent_failure(&histograms)
                        .unwrap_err()
                        .error_code(),
                    error::DATA_LOSS
                );
                assert_eq!(
                    histograms.count(
                        UMA_DATA_LOSS_ERROR_REASON_HISTOGRAM,
                        DataLossErrorReason::FailedUploadContainsInvalidSequenceInformation as i64
                    ),
                    1
                );
            });
        }
    }
}
