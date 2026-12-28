// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of five files of Chromium's `remoting/base`, `remoting/protocol`
//! and `remoting/signaling`, with some of their unit tests.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported files
//!
//! - `remoting/base/environment_details.h` and `.cc`: [`environment_details`].
//! - `remoting/base/cloud_session_authz_service_client_factory.h` and `.cc`:
//!   [`cloud_session_authz_service_client_factory`].
//! - `remoting/base/perfetto_trace_producer.h` and `.cc`:
//!   [`perfetto_trace_producer`].
//! - `remoting/protocol/named_message_pipe_handler.h` and `.cc`:
//!   [`named_message_pipe_handler`].
//! - `remoting/signaling/jingle_message_struct_converter.h` and `.cc`:
//!   [`jingle_message_struct_converter`], partly (see below).
//!
//! ## Not ported
//!
//! - `remoting/signaling/jingle_message_struct_converter.cc`: the functions
//!   `SessionDescriptionToStruct`, `SessionDescriptionFromStruct`,
//!   `TransportInfoToStruct`, `TransportInfoFromStruct`,
//!   `AuthenticationToStruct`, `AuthenticationFromStruct`,
//!   `SessionInitiateToStruct`, `SessionInitiateFromStruct`,
//!   `SessionAcceptToStruct`, `SessionAcceptFromStruct`,
//!   `SessionInfoToStruct`, `SessionInfoFromStruct`, `JingleMessageToStruct`
//!   and `JingleMessageFromStruct` are missing. The C++ carries the signature
//!   of a session description, and the SPAKE message and the verification hash
//!   of the authentication, as bytes (`std::vector<uint8_t>`). The structs of
//!   `remoting-protocol-s3` keep them as `String`, and binary data cannot be
//!   stored in a `String` without changing it. The fix belongs to those
//!   structs, which should keep `Vec<u8>`.
//! - `remoting/base/environment_details.cc`: `GetBuildVersion()` returns the
//!   build's `VERSION` macro, and `remoting/base/version.h` is generated and is
//!   not in the tree. The caller passes the version in.
//! - `base/linux_util.cc` (`base::GetLinuxDistro()`) is in no crate. The caller
//!   passes its result to `get_operating_system_version()`.
//!
//! ## Tests not ported
//!
//! - `remoting/base/perfetto_trace_producer_unittest.cc`:
//!   `WildcardCategoriesExcludeDebugTaggedCategoryByDefault` and
//!   `ExplicitDebugCategoryAndNegativeCategoryExclusions` are not ported. They
//!   read Perfetto's track-event category registries, including WebRTC's, and
//!   no crate has them. The other tests are in `perfetto_trace_producer::tests`
//!   with a fake backend. They check the state machine, not the decoded trace
//!   events, and `SessionErrorInvokesCallback` uses the fake's error callback
//!   instead of a preempting Perfetto session.
//! - `remoting/signaling/jingle_message_struct_converter_unittest.cc`: ported
//!   are the JID tests (`JidConversionTest`, both directions, and the two
//!   `_Empty` tests), `JingleMessageReplyConversion` and
//!   `JingleMessageReplyConversion_Error`, and `HostAttributesAttachmentConversion`,
//!   which calls the attachment functions without a `JingleMessage`. Not ported:
//!   `JingleMessageConversion`, `JingleMessageConversion_WithNestedFields`,
//!   `SessionInitiateConversion`, `SessionAcceptConversion`,
//!   `JingleTransportInfoConversion`, `ConvertMissingHeaders`,
//!   `InboundContentDescriptionInitialization` and
//!   `InboundUnknownActionReturnsFalse` call `JingleMessageToStruct`,
//!   `JingleMessageFromStruct` or the `Session*ToStruct` functions, which are
//!   missing (see above). `ConvertUnknownTerminateReason` also needs
//!   `JingleMessageFromStruct`. `JingleMessageReplyConversion_UnknownError` and
//!   `JingleMessageReplyConversion_InvalidErrorConditionStruct` use the enum
//!   value 999, which none of the Rust enums can hold. Each variant is tested
//!   in `terminate_reason_round_trips_each_value` and
//!   `error_condition_round_trips_each_value`.
//!
//! ## Differences from the C++
//!
//! - The C++ `CloudServiceClient::CreateForChromotingRobotAccount()` takes the
//!   current task runner and the build version from the sequence and the build.
//!   The Rust factory takes them as arguments.
//! - The C++ `OnGenerateHostTokenResponse()` and the other response handlers
//!   read the response without checking it. The Rust handlers give no response
//!   struct when there is none.
//! - `GetOperatingSystemName()` gives "Linux" or "ChromeOS", as the caller says
//!   with `is_chromeos`. The C++ also has Windows, Apple and Android branches,
//!   which are not ported.
//! - The Perfetto SDK is behind [`perfetto_trace_producer::PerfettoBackend`]
//!   and [`perfetto_trace_producer::PerfettoTracingSession`]. The conversion
//!   of `PerfettoTraceConfig` to a `perfetto::TraceConfig` is the backend's job.
//! - `webrtc::Candidate` is the type parameter of the Jingle converter, and its
//!   two calls are the trait [`jingle_message_struct_converter::CandidateCodec`].
//! - A C++ `NamedMessagePipeHandler` deletes itself in `Close()`. In Rust the
//!   pipe is released by `close()`, and the handler lives until its last `Rc`
//!   is dropped. A `done` callback that the pipe calls during `send()` runs
//!   after the pipe is no longer borrowed, so it may call back into the handler.
//! - A C++ `ContentDescription` and `webrtc::Candidate` are default-constructed
//!   on a parse failure. The Rust converter needs `C: Default` for that.

pub mod cloud_session_authz_service_client_factory;
pub mod environment_details;
pub mod jingle_message_struct_converter;
pub mod named_message_pipe_handler;
pub mod perfetto_trace_producer;
