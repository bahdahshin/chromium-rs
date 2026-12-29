// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the model execution parts of Chromium's optimization guide, and of
//! two remoting host files for Linux.
//!
//! ## C++ files covered
//!
//! - `components/optimization_guide/core/model_execution/on_device_capability.h`,
//!   `.cc`: [`on_device_capability`].
//! - `components/optimization_guide/core/model_execution/on_device_model_access_controller.h`,
//!   `.cc`: [`on_device_model_access_controller`].
//! - `components/optimization_guide/core/model_execution/optimization_guide_model_execution_error.h`,
//!   `.cc`: [`optimization_guide_model_execution_error`].
//! - `components/optimization_guide/core/model_execution/remote_model_executor.h`,
//!   `.cc`: [`remote_model_executor`].
//! - `components/optimization_guide/core/model_execution/response_parser.h`,
//!   `.cc`: [`response_parser`].
//! - `components/optimization_guide/core/page_content_proto_serializer.h`,
//!   `.cc`: [`page_content_proto_serializer`].
//! - `remoting/host/linux/pulse_audio_capturer.h`, `.cc`: [`pulse_audio_capturer`].
//! - `remoting/host/native_messaging/native_messaging_helpers.h`, `.cc`:
//!   [`native_messaging_helpers`].
//!
//! ## Not ported
//!
//! - `RemoteModelExecutionSession::Create` (in `remote_model_executor.h`) is
//!   defined in a file outside this slice. It makes a WebSocket session on the
//!   network stack, so it is not ported.
//! - `components/optimization_guide/core/model_execution/multimodal_message.h`
//!   is not ported by `components-optimization-guide-s2`, so
//!   [`MultimodalMessage`] and [`MultimodalMessageReadView`] are markers here.
//!   The methods that the callers would use are not in this crate.
//! - The `base::PassKey` that limits `BindModelBrokerDebug` to
//!   `on_device_internals::PageHandler` is not ported. The method takes no key.
//! - `ModelQualityLogEntry` is not ported by any crate. The callbacks of
//!   [`remote_model_executor::RemoteModelExecutor`] take an associated type for it.
//! - `OptimizationGuideLogger` is used through its `Weak` handle, as the C++
//!   `base::WeakPtr` is.
//!
//! ## Tests not ported
//!
//! - `components/optimization_guide/core/model_execution/optimization_guide_model_execution_error_unittest.cc`:
//!   both tests are ported, in [`optimization_guide_model_execution_error`].
//! - `remoting/host/linux/pulse_audio_capturer_unittest.cc`: 1 of 4 tests is
//!   ported, `NotSupportedWithoutEnvVarOrSwitch`, in [`pulse_audio_capturer`].
//!   The other 3 are not ported: `InitializesFromEnvVar`,
//!   `FallsBackToLegacyCommandLineSwitch` and
//!   `EnvVarTakesPrecedenceOverCommandLineSwitch`. Each makes an
//!   `AudioPipeReader`, which needs a `SingleThreadTaskRunner` from
//!   `remoting-protocol-s1`. This crate may not depend on that crate, as it is
//!   planned and was not listed for it. The tests also need a running I/O thread
//!   that reads a named pipe, and an `AudioPipeEnvironment` with the OS file
//!   and timer watchers. No crate provides one.
//!
//! ## Differences from the C++
//!
//! - [`MessageLite`] is the common base of the protos that are sent. Every
//!   `wire::Message` has it, through a blanket implementation.
//! - [`native_messaging_helpers::create_native_message_response`] and the others
//!   take the message as bytes where C++ takes `std::string`. Bytes that are
//!   not UTF-8 are rejected.
//! - The version string of `STRINGIZE(VERSION)` and of
//!   `version_info::GetVersionNumber()` are arguments.
//! - [`on_device_model_access_controller`]: the feature list, the clock, the
//!   histograms and the version are passed in when the controller is made. The
//!   crash count plus one saturates at the maximum integer.
//! - [`on_device_capability`]: the methods of the session take `&self`, since
//!   the callbacks of a request can call back into the session. `BindAndPassRemoteBroker`
//!   takes the task queue that the pipe runs on.
//! - [`pulse_audio_capturer`]: the process-wide pipe reader is per thread, the
//!   environment variable is passed in as an `OsString`, and the pipe reader is
//!   made by a closure. The environment variable may be a path that is not UTF-8.
//! - [`page_content_proto_serializer`]: the nonce is read with
//!   `get_nonce_for_testing`, which returns the same token as C++
//!   `GetNonceForSerialization`, since `url-s3` does not export the other.
//!   A serialized origin that is not UTF-8 leaves the value unset.
//! - `NOTREACHED()` cases (in `optimization_guide_model_execution_error` and
//!   `on_device_capability`) are `debug_assert!`s. Without debug assertions
//!   they return the value shown in their documentation.
//! - `CHECK_NE` in `NotSupportedDetailedReasonFromEligibilityReason` is not
//!   ported, since its condition holds for each reason that reaches it.

pub mod native_messaging_helpers;
pub mod on_device_capability;
pub mod on_device_model_access_controller;
pub mod optimization_guide_model_execution_error;
pub mod page_content_proto_serializer;
pub mod pulse_audio_capturer;
pub mod remote_model_executor;
pub mod response_parser;

use chromium_proto::wire::Message;

/// `google::protobuf::MessageLite`: the common base of the protos that are sent
/// to the model. Every `wire::Message` has it.
pub trait MessageLite {
    /// `SerializeToString`: the encoded message.
    fn serialize_to_bytes(&self) -> Vec<u8>;
}

impl<M: Message> MessageLite for M {
    fn serialize_to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.encode_to(&mut bytes);
        bytes
    }
}

/// `MultimodalMessage`: the request of a session, with images and audio.
///
/// The class of `multimodal_message.h` is not ported, so this is a marker.
pub trait MultimodalMessage {}

/// `MultimodalMessageReadView`: a read-only view of a [`MultimodalMessage`].
///
/// The class of `multimodal_message.h` is not ported, so this is a marker.
pub trait MultimodalMessageReadView {}
