// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/encrypted_reporting_json_keys.h`.
//!
//! The keys of the JSON documents of the encrypted reporting protocol. The C++
//! names are `k` followed by the CamelCase name; here each is the upper snake
//! case name without the `k`, as in the table of the C++ file.

/// `reporting::json_keys::kEncryptedRecordList`.
pub const ENCRYPTED_RECORD_LIST: &str = "encryptedRecord";
/// `reporting::json_keys::kAttachEncryptionSettings`.
pub const ATTACH_ENCRYPTION_SETTINGS: &str = "attachEncryptionSettings";
/// `reporting::json_keys::kRequestId`.
pub const REQUEST_ID: &str = "requestId";
/// `reporting::json_keys::kConfigurationFileVersion`.
pub const CONFIGURATION_FILE_VERSION: &str = "configurationFileVersion";
/// `reporting::json_keys::kSource`.
pub const SOURCE: &str = "source";
/// `reporting::json_keys::kDevice`.
pub const DEVICE: &str = "device";
/// `reporting::json_keys::kBrowser`.
pub const BROWSER: &str = "browser";
/// `reporting::json_keys::kEncryptedWrappedRecord`.
pub const ENCRYPTED_WRAPPED_RECORD: &str = "encryptedWrappedRecord";
/// `reporting::json_keys::kEncryptionInfo`.
pub const ENCRYPTION_INFO: &str = "encryptionInfo";
/// `reporting::json_keys::kSequenceInformation`.
pub const SEQUENCE_INFORMATION: &str = "sequenceInformation";
/// `reporting::json_keys::kCompressionInformation`.
pub const COMPRESSION_INFORMATION: &str = "compressionInformation";
/// `reporting::json_keys::kEncryptionKey`.
pub const ENCRYPTION_KEY: &str = "encryptionKey";
/// `reporting::json_keys::kPublicKeyId`.
pub const PUBLIC_KEY_ID: &str = "publicKeyId";
/// `reporting::json_keys::kCompressionAlgorithm`.
pub const COMPRESSION_ALGORITHM: &str = "compressionAlgorithm";
/// `reporting::json_keys::kSequencingId`.
pub const SEQUENCING_ID: &str = "sequencingId";
/// `reporting::json_keys::kGenerationId`.
pub const GENERATION_ID: &str = "generationId";
/// `reporting::json_keys::kPriority`.
pub const PRIORITY: &str = "priority";
/// `reporting::json_keys::kGenerationGuid`.
pub const GENERATION_GUID: &str = "generationGuid";
/// `reporting::json_keys::kClientId`.
pub const CLIENT_ID: &str = "clientId";
/// `reporting::json_keys::kDmToken`.
pub const DM_TOKEN: &str = "dmToken";
/// `reporting::json_keys::kDeviceName`.
pub const DEVICE_NAME: &str = "name";
/// `reporting::json_keys::kOsPlatform`.
pub const OS_PLATFORM: &str = "osPlatform";
/// `reporting::json_keys::kOsVersion`.
pub const OS_VERSION: &str = "osVersion";
/// `reporting::json_keys::kBrowserId`.
pub const BROWSER_ID: &str = "browserId";
/// `reporting::json_keys::kChromeVersion`.
pub const CHROME_VERSION: &str = "chromeVersion";
/// `reporting::json_keys::kMachineUser`.
pub const MACHINE_USER: &str = "machineUser";
/// `reporting::json_keys::kUserAgent`.
pub const USER_AGENT: &str = "userAgent";
/// `reporting::json_keys::kLastSucceedUploadedRecord`.
pub const LAST_SUCCEED_UPLOADED_RECORD: &str = "lastSucceedUploadedRecord";
/// `reporting::json_keys::kFirstFailedUploadedRecord`.
pub const FIRST_FAILED_UPLOADED_RECORD: &str = "firstFailedUploadedRecord";
/// `reporting::json_keys::kFailedUploadedRecord`.
pub const FAILED_UPLOADED_RECORD: &str = "failedUploadedRecord";
/// `reporting::json_keys::kFailureStatus`.
pub const FAILURE_STATUS: &str = "failureStatus";
/// `reporting::json_keys::kErrorCode`.
pub const ERROR_CODE: &str = "code";
/// `reporting::json_keys::kErrorMessage`.
pub const ERROR_MESSAGE: &str = "message";
/// `reporting::json_keys::kEncryptionSettings`.
pub const ENCRYPTION_SETTINGS: &str = "encryptionSettings";
/// `reporting::json_keys::kForceConfirm`.
pub const FORCE_CONFIRM: &str = "forceConfirm";
/// `reporting::json_keys::kConfigurationFile`.
pub const CONFIGURATION_FILE: &str = "configurationFile";
/// `reporting::json_keys::kConfigurationFileSignature`.
pub const CONFIGURATION_FILE_SIGNATURE: &str = "configFileSignature";
/// `reporting::json_keys::kConfigurationFileMinimumReleaseVersion`.
pub const CONFIGURATION_FILE_MINIMUM_RELEASE_VERSION: &str = "minimumReleaseVersion";
/// `reporting::json_keys::kConfigurationFileMaximumReleaseVersion`.
pub const CONFIGURATION_FILE_MAXIMUM_RELEASE_VERSION: &str = "maximumReleaseVersion";
/// `reporting::json_keys::kConfigurationFileDestination`.
pub const CONFIGURATION_FILE_DESTINATION: &str = "destination";
/// `reporting::json_keys::kConfigurationFileVersionResponse`.
pub const CONFIGURATION_FILE_VERSION_RESPONSE: &str = "version";
/// `reporting::json_keys::kBlockedEventConfigs`.
pub const BLOCKED_EVENT_CONFIGS: &str = "blockedEventConfigs";
/// `reporting::json_keys::kPublicKey`.
pub const PUBLIC_KEY: &str = "publicKey";
/// `reporting::json_keys::kPublicKeySignature`.
pub const PUBLIC_KEY_SIGNATURE: &str = "publicKeySignature";
/// `reporting::json_keys::kEnableUploadSizeAdjustment`.
pub const ENABLE_UPLOAD_SIZE_ADJUSTMENT: &str = "enableUploadSizeAdjustment";

/// Every key of the header, in the order of the C++ file.
pub const ALL_KEYS: [&str; 45] = [
    ENCRYPTED_RECORD_LIST,
    ATTACH_ENCRYPTION_SETTINGS,
    REQUEST_ID,
    CONFIGURATION_FILE_VERSION,
    SOURCE,
    DEVICE,
    BROWSER,
    ENCRYPTED_WRAPPED_RECORD,
    ENCRYPTION_INFO,
    SEQUENCE_INFORMATION,
    COMPRESSION_INFORMATION,
    ENCRYPTION_KEY,
    PUBLIC_KEY_ID,
    COMPRESSION_ALGORITHM,
    SEQUENCING_ID,
    GENERATION_ID,
    PRIORITY,
    GENERATION_GUID,
    CLIENT_ID,
    DM_TOKEN,
    DEVICE_NAME,
    OS_PLATFORM,
    OS_VERSION,
    BROWSER_ID,
    CHROME_VERSION,
    MACHINE_USER,
    USER_AGENT,
    LAST_SUCCEED_UPLOADED_RECORD,
    FIRST_FAILED_UPLOADED_RECORD,
    FAILED_UPLOADED_RECORD,
    FAILURE_STATUS,
    ERROR_CODE,
    ERROR_MESSAGE,
    ENCRYPTION_SETTINGS,
    FORCE_CONFIRM,
    CONFIGURATION_FILE,
    CONFIGURATION_FILE_SIGNATURE,
    CONFIGURATION_FILE_MINIMUM_RELEASE_VERSION,
    CONFIGURATION_FILE_MAXIMUM_RELEASE_VERSION,
    CONFIGURATION_FILE_DESTINATION,
    CONFIGURATION_FILE_VERSION_RESPONSE,
    BLOCKED_EVENT_CONFIGS,
    PUBLIC_KEY,
    PUBLIC_KEY_SIGNATURE,
    ENABLE_UPLOAD_SIZE_ADJUSTMENT,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_header() {
        assert_eq!(45, ALL_KEYS.len());
        assert_eq!("encryptedRecord", ENCRYPTED_RECORD_LIST);
        assert_eq!("enableUploadSizeAdjustment", ENABLE_UPLOAD_SIZE_ADJUSTMENT);
        assert_eq!("name", DEVICE_NAME);
    }
}
