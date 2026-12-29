// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of the autofill AI data model and of some small
//! components of Chromium. Several files of this slice need data from
//! generated files that are not in the source tree; those functions are
//! marked `missing` in `PORTED.tsv` and listed below.
//!
//! ## State
//!
//! This crate has not been accepted, because the tables of the entity types
//! are generated from a file that is not in the source tree, so most of
//! `entity_type` and 15 C++ tests are not ported.
//!
//! ## Files covered
//!
//! - `components/autofill/core/browser/data_model/autofill_ai/entity_type.h`
//!   and `entity_type.cc`: partly. Ported: the enums, `AttributeType`'s
//!   `data_type()`, `field_type()`, `field_subtypes()`,
//!   `storable_field_types()`, `GetNameForI18n()`, `ImportOrder()`,
//!   `ListOrder()` and `ToSafeEntityTypeName()`.
//! - `components/autofill/core/browser/autofill_type.h` and `.cc`: partly.
//! - `components/privacy_sandbox/privacy_sandbox_features.h` and `.cc`.
//! - `components/cross_device/nearby/nearby_features.h` and `.cc`.
//! - `components/database_utils/upper_bound_string.h` and `.cc`.
//! - `components/database_utils/url_converter.h` and `.cc`.
//! - `components/enterprise/connectors/core/net_utils.h` and `.cc`.
//! - `components/session_manager/core/session.h` and `.cc`.
//! - `components/network_time/time_tracker/time_tracker.h` and `.cc`.
//! - `components/crx_file/id_util.h` and `.cc`, except the Windows branch of
//!   `MaybeNormalizePath()`.
//! - `components/base32/base32.h` and `.cc`: the wrapper. The encoder and the
//!   decoder are the trait [`base32::Base32Rs`].
//! - `components/facilitated_payments/core/features/features.h` and `.cc`,
//!   without the Android-only features.
//! - `components/saved_tab_groups/public/pref_names.h` and `.cc`, without the
//!   Android-only names and their registrations.
//! - `components/webrtc/net_address_utils.h` and `.cc`: the webrtc types are
//!   the trait [`net_address_utils::WebrtcAddressTypes`].
//! - `components/metrics/metrics_log_uploader.h`,
//!   `components/sync_device_info/device_info_tracker.h` and
//!   `components/session_proto_db/session_proto_storage.h`: interfaces, as
//!   traits.
//!
//! ## Not ported
//!
//! - `entity_type.h` and `entity_type.cc` do not port `name_as_string()`,
//!   `attributes()`, `required_fields()`, `import_constraints()`,
//!   `merge_constraints()`, `strike_keys()`, `enabled()`, `read_only()`,
//!   `suggestion_visibility()`, an attribute's `entity_type()`,
//!   `is_obfuscated()`, `is_disambiguation_type()`, `DisambiguationOrder()`,
//!   `StringToEntityType()`, `StringToAttributeType()` and the stream
//!   operators. Their code is in `entity_type_names.cc`, which is generated
//!   from a source file that is not in the source tree.
//! - `AutofillType::TestConstraints()` and `GetAutofillAiType()` need
//!   `EntityType::attributes()`. The DCHECK on `TestConstraints()` in the
//!   constructors is therefore not ported. `GetFormTypes()` is ported with
//!   `FormType` and `FieldTypeGroupToFormType()` from `form_types.h`, of which
//!   only those two parts are in `form_types.rs`.
//! - `components/base32/base32.rs`, the encoder and decoder that `base32.cc`
//!   calls, is not in the source tree.
//! - `components/cross_device/logging/logging.h` and `.cc`: they write to
//!   `CrossDeviceLogBuffer`, whose implementation,
//!   `components/cross_device/logging/log_buffer.cc`, is in no slice.
//! - `components/session_manager/core/session_manager_observer.h`: the
//!   observer is ported in `components-user-manager-s1`, which this crate does
//!   not repeat.
//! - `components/segmentation_platform/public/segmentation_platform_service.h`
//!   and `.cc`: not ported in this run.
//! - `components/dbus/thread_linux/dbus_thread_linux.h` and `.cc`: not ported
//!   in this run. They create the two buses on a thread of their own.
//! - The Android-only parts of `facilitated_payments/core/features` and
//!   `saved_tab_groups/public/pref_names` are marked `other-system Android` in
//!   `PORTED.tsv`.
//!
//! ## Tests not ported
//!
//! Ported: `AutofillAttributeTypeTest_FieldTypeRelations.FieldType` and
//! `.FieldSubtypes` of `entity_type_unittest.cc`, as `entity_type::tests`.
//! `time_tracker_unittest.cc` (all 5 tests), as `time_tracker::tests`.
//! `AutofillEntityTypeTest` `EntityGetNameForI18n`, `AttributeGetNameForI18n`
//!   and `DataType`, as `entity_type::tests`. The English texts come from a
//!   test table, because the strings `.grd` file is not in the source tree.
//! `id_util_unittest.cc` (all 5 tests), as `id_util::tests`.
//! `autofill_type_unittest.cc`: `GetTypes`, `GetGroups`, `GetFormTypes`,
//!   `SurprisingMappings_UpdateDocumentationIfThisTestFails`, `GetAddressType`,
//!   `GetCreditCardType`, `GetIdentityCredentialType`, `GetLoyaltyCardType`
//!   and `GetPasswordManagerType`, as `autofill_type::tests`.
//! The Rust modules `base32`, `net_address_utils` and `url_converter` have
//!   their own tests, with fakes for the traits they take. They are not
//!   ports of C++ tests.
//!
//! Not ported, with the reason:
//!
//! - `entity_type_unittest.cc`, `StorableFieldTypes`: it needs
//!   `NameInfo::kDatabaseStoredTypes`, which this crate does not have;
//!   `storable_field_types()` takes that set as a parameter.
//! - `entity_type_unittest.cc`, `Relationships_PassportName`, `IsObfuscated`,
//!   `Attributes`, `ImportConstraints`, `MergeConstraints`, `StrikeKeys`,
//!   `NameAsString`, `DisambiguationOrder`, `Disabled`, `EnabledWithCountryCode`,
//!   `ReadOnly`, `SuggestionVisibility`, `SameEtldPlusOneVisibilityAttributeIsValid`,
//!   `CanBeUsedInAbslFlatHashMap`: need the generated tables of
//!   `entity_type_names.cc`.
//! - `autofill_type_unittest.cc`, `TestConstraints`: needs
//!   `EntityType::attributes()`, which is in the generated
//!   `entity_type_names.cc`.
//! - `autofill_type_unittest.cc`, `GetAutofillAiType` and
//!   `AlmostAllFieldTypesAreCovered`: need `EntityType::attributes()` too.
//! - `base32_unittest.cc` (3 tests): they check the encoder and decoder of
//!   `components/base32/base32.rs`, which is not in the source tree.
//! - `logging_unittest.cc` (3 tests, `NearbyShareInternalsLoggingTest`): they
//!   run `CrossDeviceLogBuffer`, whose implementation `log_buffer.h` and
//!   `components/cross_device/logging/log_buffer.cc` is in no slice.
//!
//! ## Differences from the C++
//!
//! - `AttributeTypeName` is declared in the order of the cases of
//!   `AttributeType::field_type()`. The generated header is not in the source
//!   tree, so the numeric values are an assumption.
//! - `base::FeatureList::IsEnabled()` reads the `FeatureList` passed in. There
//!   is no global feature list.
//! - `GetNameForI18n()` returns a [`i18n::StringId`]. The text comes from an
//!   [`i18n::L10nStrings`] implementation.
//! - `NameInfo::kDatabaseStoredTypes` is a parameter of
//!   `storable_field_types()`.
//! - `SessionId` is a type parameter of [`session::Session`].
//! - `LOG(ERROR)` in `GetLocalIpAddresses()` and the `DVLOG` calls of
//!   `TimeTracker::GetTime()` are not logged.
//! - `UpperBoundString()` works on bytes, because a C++ string can hold any
//!   bytes. `GurlToDatabaseUrl()` returns bytes for the same reason.
//! - `TimeTracker::GetTime()` records the uncertainty in milliseconds into
//!   [`chromium_base::metrics::Histograms`], as the raw value. The C++
//!   `UmaHistogramMediumTimes` also buckets the sample; that is not modelled.
//!   The C++ out-parameters may be null; the Rust method always returns both
//!   values.
//! - `DenseSetTraits::is_valid` is not a function: every value of these enums
//!   is valid.
//! - `GenerateId()`, `GenerateIdFromHash()` and the hash functions of
//!   `id_util` take the hash as a parameter, because this crate does not
//!   implement SHA-256 or SHA-1. `GenerateIdFromHash()` panics if the hash is
//!   shorter than `ID_SIZE` bytes, as the C++ CHECK does.
//! - `MaybeNormalizePath()` returns the path as it is. The Windows branch,
//!   which upper-cases a drive letter, is compiled only for Windows and is not
//!   ported.
//! - The hexadecimal ids of `id_util` are built from bytes, so an input that is
//!   not hexadecimal maps to 'a' for each of its bytes.
//! - `base32` takes the Rust encoder as the trait [`base32::Base32Rs`]. The
//!   `Base32EncodePolicy` default is `IncludePadding`, as in the C++ header.
//! - The webrtc address conversions take the webrtc types as the trait
//!   [`net_address_utils::WebrtcAddressTypes`].
//! - `SessionProtoStorage<T>` keys are `Vec<u8>`. `UpdateEntries()` takes
//!   `Option` where the C++ takes a `unique_ptr` that may be null.
//! - `MetricsLogUploader::UploadLog()` takes the strings as bytes, and the
//!   `LogMetadata` type is an associated type of the trait.
//! - `DeviceInfoTracker::AddObserver()` takes the observer by reference, and
//!   the tracker must not use it after `RemoveObserver()`.

pub mod autofill_type;
pub mod base32;
pub mod device_info_tracker;
pub mod entity_type;
pub mod facilitated_features;
pub mod form_types;
pub mod i18n;
pub mod id_util;
pub mod metrics_log_uploader;
pub mod nearby_features;
pub mod net_address_utils;
pub mod net_utils;
pub mod pref_names;
pub mod privacy_sandbox_features;
pub mod session;
pub mod session_proto_storage;
pub mod time_tracker;
pub mod upper_bound_string;
pub mod url_converter;
