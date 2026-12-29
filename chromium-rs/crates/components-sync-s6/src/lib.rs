// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync/nigori` and
//! `components/sync/service`, and of some `remoting` Linux and signaling files.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/sync/nigori/nigori_state.h` and `.cc`, ported to
//!   [`nigori::nigori_state`]
//! - `remoting/signaling/ftl_client_uuid_device_id_provider.h` and `.cc`,
//!   ported to [`signaling::ftl_client_uuid_device_id_provider`]
//! - `remoting/signaling/jingle_data_structures.h` and `.cc`, ported to
//!   [`signaling::jingle_data_structures`]: the data structures, the action
//!   names and the defaults. The proto conversions are not in this crate, see
//!   "Not ported".
//! - `remoting/signaling/jingle_message_xml_converter.h` and `.cc`, ported to
//!   [`signaling::jingle_message_xml_converter`], with the XML element type
//!   and parser that the C++ takes from libjingle.
//! - `remoting/host/linux/x11_character_injector.h` and `.cc`, ported to
//!   [`linux::x11_character_injector`]
//! - `components/sync/nigori/pending_local_nigori_commit.h` and `.cc`, ported to
//!   [`nigori::pending_local_nigori_commit`]
//! - `components/sync/service/sync_service.h` and `.cc`, ported to
//!   [`service::sync_service`]. The types of the header that no crate has are
//!   ported in [`service::sync_service`] too: `Location` and the data types
//!   of `components/sync/service/local_data_description.h` are in
//!   [`service::local_data_description`].
//!
//! ## Not ported
//!
//! - `components/sync/service/sync_service.h`: `SyncService::GetJavaObject`
//!   and `SyncService::SetInvalidationsForSessionsEnabled` are compiled only
//!   for Android, and are not ported.
//! - `components/sync/service/local_data_description.h` and `.cc`: only the
//!   data types that `SyncService` names are ported, in
//!   [`service::local_data_description`]. The constructor of
//!   `LocalDataDescription` from a list of URLs and `GetDomainsDisplayText` are
//!   in the `.cc` file, which is not in this slice, and are not ported.
//! - `components/sync/nigori/nigori_state.cc`: the `DCHECK` and `NOTREACHED`
//!   of the C++ are not logged.
//! - The proto conversions of the Jingle messages, `JingleMessageToProto` and
//!   `JingleMessageReplyToProto`, from `jingle_message_proto_converter.h`. No
//!   crate has a Rust version of them. The caller supplies them as the trait
//!   [`signaling::jingle_data_structures::JingleMessageConverter`].
//! - `remoting/signaling/content_description.h` and `.cc`: no Rust version of
//!   the class in `remoting-base-s4`. The trait
//!   [`signaling::jingle_data_structures::ContentDescription`] has its `Clone()`
//!   and `authentication()`. The parser builds
//!   [`signaling::jingle_message_xml_converter::ChromotingContentDescription`].
//! - `webrtc::Candidate` and `webrtc::IceCandidate`: no Rust version. The SDP
//!   syntax of a candidate is the trait
//!   [`signaling::jingle_message_xml_converter::WebrtcCandidateCodec`], which the
//!   caller supplies. `NamedCandidate` takes the candidate type as a parameter.
//!
//! ## Tests not ported
//!
//! - `remoting/signaling/jingle_data_structures_unittest.cc`: the 9 tests that
//!   parse or write XML are ported in
//!   `signaling::jingle_message_xml_converter::tests`: `SessionInitiateWebrtc`,
//!   `SessionAcceptWebrtc`, `SessionTerminate`, `SessionInfo`, `MessageId`,
//!   `JingleMessageReplyTest.ToXml` (as `reply_to_xml`), `RemotingErrorCode`,
//!   `Attachment` and `AttachmentsMessage`. The other four are ported in
//!   `signaling::jingle_data_structures::tests`: `ActionHelpers`,
//!   `CopyAndAssign`, `JingleAuthenticationTest.IsEmpty` and
//!   `IceTransportInfoTest.NamedCandidate_Constructor`.
//! - `remoting/signaling/jingle_message_xml_converter_unittest.cc` is not in
//!   the files of this slice, and its 26 tests are not ported here. The crate
//!   `remoting-signaling-4` also lists them as not ported.
//!
//! The 12 tests of `components/sync/nigori/nigori_state_unittest.cc` are
//! ported in `nigori::nigori_state::tests`.
//!
//! ## Differences from the C++
//!
//! - `NigoriState` keeps the key library `Rc<L>`, so that its constructors
//!   take it. The C++ default constructor needs no argument.
//! - A `string` field of the protos is a Rust `String`, and the wire decoder
//!   rejects bytes that are not UTF-8. The keystore keys and the scrypt salt of
//!   the local proto hold binary data, so `NigoriState::to_local_proto` returns
//!   an error for them. See the module documentation of [`nigori::nigori_state`].
//! - A key derivation method that this version does not know is derived with
//!   PBKDF2. The C++ reaches `NOTREACHED()`.
//! - `NigoriState::needs_implicit_passphrase_migration` takes the
//!   `FeatureList` as an argument. The C++ reads the global feature list.
//! - The C++ `CHECK` in `IsValidKeyPairState` is a panic in this port, as is
//!   the `CHECK` in `CreateFromLocalProto`.
//! - The C++ `CHECK`s with `base::NotFatalUntil::M162` in `CreateFromLocalProto`
//!   and `KeystoreKeysCryptographer::FromKeystoreKeys` do not abort the C++
//!   build yet. Here a keystore key that cannot be derived panics in
//!   `KeystoreKeysCryptographer::from_keystore_keys`.
//! - `FtlClientUuidDeviceIdProvider` wraps the provider of `remoting-host-s3`,
//!   which takes its random source as an argument. This port uses the system
//!   random source, as the C++ `base::Uuid::GenerateRandomV4()` does.
//! - `X11CharacterInjector` runs its injection timer as a task of a
//!   [`chromium_base::task::TaskQueue`], which the caller gives. The keyboard
//!   interface is [`remoting_host_s7::linux::x11_keyboard::X11Keyboard`].
//!   Key codes that are not mapped are listed in ascending order, while the C++
//!   fake keyboard of the test uses an unordered map.
//! - The C++ `ThreadChecker` is replaced by the type system: the injector is
//!   not `Send`.
//! - The X11 character injector's tests run on virtual time from the task
//!   queue, not on the wall clock.
//! - The commit tests of `nigori::pending_local_nigori_commit` and the tests of
//!   `service::sync_service` are written from the C++ code. The C++ tree has
//!   no unit test file for these two files.
//! - The Nigori state tests use `TestLib` in `nigori::nigori_state::tests`, a
//!   copy of the test library of `components-sync-s5`, which is private to that
//!   crate. Its X25519 keys are not X25519 values, and its HPKE seals the
//!   plaintext unchanged. The tests therefore check what this crate does with
//!   the keys and the HPKE calls, not the secrecy of the encryption.
//! - `JingleMessage` is generic over the type `C` of `webrtc::Candidate`. The
//!   C++ class has no type parameter.
//! - The converter has no libjingle `XmlElement`. Its
//!   [`signaling::jingle_message_xml_converter::XmlElement`] has qualified names
//!   and attributes, a parser for well-formed XML with ASCII names, the five
//!   predefined entities and character references, and a depth limit of 256.
//!   It does not keep the order of text and child elements, and it does not
//!   write XML text (`Str()`), since the C++ uses that only in log messages.
//! - The converter functions take the webrtc candidate codec as an argument,
//!   `&dyn WebrtcCandidateCodec<C>`. The C++ functions use `webrtc::IceCandidate`
//!   directly.
//! - The test codec of the converter tests keeps the candidate text unchanged.
//!   The tests check the XML around each candidate, not the candidate syntax.
//! - `JingleMessageToXml` with a reason that has no name, which the protocol
//!   does not define, writes no reason element. The C++ code passes a null name.
//!   `FormatWebrtcCandidate` skips a candidate without an SDP m-line index.
//! - `JingleMessageToXml` panics for the action `UnknownAction`, like the
//!   `LOG(FATAL)` of the C++ code.
//! - `TestClock` gives the time that the Nigori tests use in place of
//!   `base::Time::Now()`. The tests only compare times with each other.
//! - The pending commits take the key library as `Rc<L>`, the clock as
//!   `Rc<dyn Clock>` and the random source of the scrypt salt as
//!   `&dyn SecureRandom`. The C++ code reads `base::Time::Now()`, the global
//!   `base::FeatureList` and `RandBytes`. The feature list is an argument of
//!   [`nigori::pending_local_nigori_commit::PendingLocalNigoriCommit::try_apply`].
//!   The factories are free functions, such as
//!   [`nigori::pending_local_nigori_commit::for_set_custom_passphrase`], which
//!   return a `Box` of the trait.
//! - The commits need `L: 'static`, since the observer list holds
//!   `dyn Cryptographer`, which is `'static`.
//! - `on_success` and `on_failure` of the commits take `&mut self`. The done
//!   callback of the trusted vault commit is a `Box<dyn FnOnce(bool)>` that is
//!   taken when it runs. The C++ `CHECK(done_cb_)` is an `assert!`, so a second
//!   result panics, as in C++. The callback cannot be null in this port.
//! - The `DVLOG` messages of the commits are not logged.
//! - `SyncService` is the trait [`service::sync_service::SyncService`]. Its
//!   observers are `Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>`.
//!   The two `GetUserSettings` overloads are `get_user_settings` (const) and
//!   `get_user_settings_mut`.
//! - `GetTypesWithUnsyncedData` gives a `HashMap`, as `flat_hash_map` does, and
//!   `GetCurrentDeviceCacheGuidsForAllGaiaIds` a `BTreeSet`, as `flat_set` does.
//!   The C++ `std::map` is a `BTreeMap`.
//! - `DisableReasonSet` is a bit set of [`service::sync_service::DisableReason`].
//! - `IS_CHROMEOS` in [`service::sync_service::IS_CHROMEOS`] is false in this
//!   port. The check of the ChromeOS dashboard in `CanSyncFeatureStart` runs
//!   only when it is true.
//! - `UserActionableError` has the values of the Linux build.
//! - The `CHECK`s of the commits are `assert!`s, the `DCHECK`s are
//!   `debug_assert!`s.

pub mod linux;
pub mod nigori;
pub mod service;
pub mod signaling;
