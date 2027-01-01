// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/send_tab_to_self`,
//! `components/webrtc_logging/browser`, `components/gcm_driver` and
//! `components/feature_engagement/public`.
//!
//! Each C++ header and source pair is one module, named after the file.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/send_tab_to_self/page_context.h` and `.cc`, in `page_context`.
//! - `components/send_tab_to_self/proto_conversions.h` and `.cc`, in
//!   `proto_conversions`.
//! - `components/webrtc_logging/browser/text_log_list.h` and `.cc`, in
//!   `text_log_list`.
//! - `components/gcm_driver/common/gcm_message.h` and `.cc`, in `gcm_message`.
//! - `components/gcm_driver/gcm_client.h` and `.cc`, in `gcm_client`.
//! - `components/feature_engagement/public/configuration.h` and `.cc`, in
//!   `configuration`.
//!
//! ## Not ported
//!
//! - The Windows branch of `text_log_list.cc`: the file is opened with the
//!   POSIX flags only.
//! - The `DCHECK`s that a path is not empty are `debug_assert!`s.
//! - `configuration_provider.h`, which declares `ConfigurationProvider`. It is
//!   not ported, and `configuration` only passes a pointer to it. The trait
//!   `configuration::ConfigurationProvider` has no methods.
//! - `gcm_client`: the classes that the interface mentions and that no crate
//!   ports are associated types of the trait `GcmClient`: `gcm::Encryptor`,
//!   `fcm::CheckinInfo`, `GServicesSettings`, `GCMStatsRecorder`,
//!   `network::SharedURLLoaderFactory`, `network::NetworkConnectionTracker`,
//!   `base::SequencedTaskRunner` and the receiver of
//!   `network::mojom::ProxyResolvingSocketFactory`. The C++ constructors and
//!   destructors of the interface are the trait's defaults.
//!
//! ## Tests not ported
//!
//! - `components/feature_engagement/public/configuration_unittest.cc`:
//!   `FeatureConfigurationsTest.ClientSideConfigsSetTriggerAndUsed` and
//!   `FeatureConfigurationsTest.ClientSideConfigsDoNotUseDeviceStorageOnNonIOS`
//!   run over the registries of `GetAllFeatures()`, `GetAllGroups()`,
//!   `GetClientSideFeatureConfig()` and `GetClientSideGroupConfig()`. These
//!   are defined in `feature_configurations.cc` (3,933 lines) and
//!   `group_configurations.cc`, which no crate ports. The tests check the data
//!   of those files, not the interface in `configuration.h`, and a fake
//!   registry would check nothing. The other 13 tests are ported.
//! - `components/webrtc_logging/browser/text_log_list_unittest.cc`: all four
//!   tests are ported. The FIFO test makes its FIFO with the `mkfifo` program.
//! - `components/gcm_driver`: there is no `gcm_client_unittest.cc` in the C++
//!   tree, so `gcm_client` has no C++ tests.
//!
//! ## Differences from the C++
//!
//! - The C++ nested types `PageContext::FormField`, `PageContext::FormFieldInfo`
//!   and `PageContext::FormFieldAutofillSignature` are module-level types in
//!   `page_context`.
//! - `std::u16string` fields are `Vec<u16>`. Converting them to the proto
//!   `string` fields uses `String::from_utf16_lossy`, as `base::UTF16ToUTF8`
//!   does.
//! - `PageContextToProto` converts the canonical GURL spec with
//!   `String::from_utf8_lossy`. A canonical spec is ASCII.
//! - `gcm::MessageData` keys and values and `IncomingMessage::raw_data` are
//!   `Vec<u8>`, because the C++ strings can hold any bytes. The message ids and
//!   the collapse key and sender id are `String`.
//! - `TextLogList::ReadLogListFile` fills a `Vec<u8>` and rejects a file that
//!   is larger than `MAX_LOG_LIST_FILE_SIZE_BYTES` with `Error`.
//! - `TextLogList::WriteLogListFile` is not `base::ImportantFileWriter`. It
//!   writes a new file with mode 0600 in the same directory, syncs it, and
//!   renames it over the target.
//! - The `O_NONBLOCK` value of `text_log_list.cc` (0o4000) is not compared with
//!   a system header in this tree. The `O_NOFOLLOW` values follow the note in
//!   the porting instructions.
//! - `configuration`: `Configuration` is a trait. Its ChromeOS-only methods
//!   `UpdateConfig` and `GetRegisteredAllowedEventPrefixes` are in the trait
//!   `ChromeOsConfiguration`, which extends it. The nested C++ enums are
//!   module-level enums: `ComparatorType`, `SessionRateImpactType`,
//!   `BlockedByType` and `BlockingType`. The `operator<<` overloads are
//!   `Display`. A C++ `bool` prints as `1` or `0`, as in the C++ stream, and
//!   `FeatureConfig` has `PartialEq` with the comparison of the C++ function.
//!   `ConfigMap` and `GroupConfigMap` are `BTreeMap`, as `std::map` is
//!   ordered. `EventPrefixSet` is a `HashSet`.
//! - `gcm_client`: `GCMClient::Result` is `GcmResult`, so that it does not
//!   shadow `Result`. `GCMClient::Observer` is `GcmClientObserver`; its methods
//!   take `&self`, because observers are shared through `Rc`. The nested
//!   types are module-level: `SendErrorDetails` and `GcmStatistics`.
//! - The C++ `DVLOG`/`LOG` messages are not ported.

pub mod configuration;
pub mod gcm_client;
pub mod gcm_message;
pub mod page_context;
pub mod proto_conversions;
pub mod text_log_list;
