// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/mojo/mojom`, `media/mojo/services`,
//! `media/audio` and `media/midi`.
//!
//! ## State
//!
//! This crate has not been accepted, because two readers of the capability
//! traits and their tests are not ported.
//!
//! ## Files ported
//!
//! - `media/midi/ump_message_util.h` and `.cc`: module [`ump_message_util`].
//! - `media/audio/audio_logging.h`: module [`audio_logging`].
//! - `media/audio/audio_trace_utils.h` and `.cc`: module [`audio_trace_utils`].
//! - `media/audio/clockless_audio_sink.h` and `.cc`: module
//!   [`clockless_audio_sink`].
//! - `media/mojo/services/deferred_destroy_unique_receiver_set.h`: module
//!   [`deferred_destroy_unique_receiver_set`].
//! - `media/mojo/services/mojo_audio_encoder_service.h` and `.cc`: module
//!   [`mojo_audio_encoder_service`].
//! - `media/mojo/mojom/speech_recognition_result_mojom_traits.h` and `.cc`:
//!   module [`speech_recognition_result_mojom_traits`].
//! - `media/mojo/mojom/pipeline_status_mojom_traits.h`: module
//!   [`pipeline_status_mojom_traits`].
//! - `media/mojo/mojom/picture_in_picture_events_info_mojom_traits.h` and
//!   `.cc`: module [`picture_in_picture_events_info_mojom_traits`].
//! - `media/mojo/mojom/cdm_key_information_mojom_traits.h` and `.cc`: module
//!   [`cdm_key_information_mojom_traits`].
//! - `media/mojo/mojom/cdm_capability_mojom_traits.h` and `.cc`: module
//!   [`cdm_capability_mojom_traits`], except the `Read` of `CdmCapability`,
//!   which is not ported (see below).
//! - `media/mojo/mojom/key_system_capability_mojom_traits.h` and `.cc`: module
//!   [`key_system_capability_mojom_traits`], except its `Read`, which is not
//!   ported (see below).
//!
//! ## Not ported
//!
//! - `media/mojo/mojom/cdm_capability_mojom_traits.cc`: `StructTraits<
//!   CdmCapabilityDataView, CdmCapability>::Read`, except its encryption-scheme
//!   loop, which is `read_encryption_schemes`. `Read` builds a
//!   `BTreeSet<CdmSessionType>`, and
//!   `media_base_s11::content_decryption_module::CdmSessionType` has no `Ord`
//!   in its crate. This crate cannot add it, and cannot implement `Ord` for
//!   that foreign type. `missing_from_dependencies`: `PartialOrd` and `Ord`
//!   on `media_base_s11::content_decryption_module::CdmSessionType`, derived
//!   in `media-base-s11`. The helper `AreUnique` is ported as `are_unique`.
//! - `media/mojo/mojom/key_system_capability_mojom_traits.cc`: `Read`. It
//!   returns the `CdmCapability` of each side, so it waits for the same
//!   `CdmCapability` read. Its both-or-neither checks on each side wait too.
//! - `media/mojo/services/deferred_destroy_unique_receiver_set.h`:
//!   `Deleter::operator()`. The C++ deleter hands the implementation to the set
//!   when its receiver is removed, and deletes it at once when the callback is
//!   cancelled. Here `on_receiver_removed` does the first part, and
//!   `close_all_receivers` and `Drop` do the second. No deleter object exists.
//! - The wire encoding of mojo, for every `*_mojom_traits` file. The traits
//!   work on data views, which hold the fields that the generated reader gives
//!   to `Read`. The reader's checks of the wire data are not here.
//! - `mojo::ReportBadMessage` in `mojo_audio_encoder_service.cc`. No
//!   counterpart exists: the bad buffer is answered with its status and dropped.
//! - `AudioRendererSink` is not implemented for `ClocklessAudioSink`. See the
//!   differences below.
//! - `perfetto::Flow` and `perfetto::TerminatingFlow` are not in any crate.
//!   `audio_trace_utils` returns the flow IDs in their place.
//!
//! ## Tests not ported
//!
//! - `media/mojo/mojom/cdm_capability_mojom_traits_unittest.cc`: `RoundTrip`
//!   needs the `CdmCapability` read above, and is not ported.
//!   `EmptyEncryptionSchemes`, `AllEncryptionSchemes` and
//!   `DuplicateEncryptionSchemes` are ported only for their encryption-scheme
//!   part, through `read_encryption_schemes`. They do not go through `Read`.
//! - The other C++ tests of this slice are ported, with the same inputs and
//!   expected values. Where the C++ round trips through `Serialize` and
//!   `Deserialize`, the Rust test round trips through the data view instead:
//!   - `speech_recognition_result_mojom_traits_unittest.cc`: all seven tests.
//!   - `cdm_key_information_mojom_traits_unittest.cc`: one test.
//!   - `picture_in_picture_events_info_mojom_traits_unittest.cc`: two tests.
//!   - `deferred_destroy_unique_receiver_set_unittest.cc`: three tests. Its
//!     `PingService` is a test-only interface of the C++ tests, and a trait
//!     with no methods stands in for it.
//!   - `audio_trace_utils_unittest.cc`: one test. The C++ test takes the GUID
//!     from a shared memory region and from its duplicate. The region of
//!     `chromium-base` has a `Token` as its GUID, and the function takes an
//!     `UnguessableToken`, so the Rust test uses two tokens, equal for the same
//!     region and different for another one. It does not check the handles.
//! - `media/mojo/services/mojo_audio_encoder_service.cc` and
//!   `media/audio/clockless_audio_sink.cc` have no unit test file in the
//!   source tree. The Rust tests of the encoder service cover its error replies
//!   and the second `Initialize`. The tests of the sink cover the render loop,
//!   the audio hash, and the posting of the device info.
//!
//! ## Differences from the C++
//!
//! - `MidiMessage::data` is a borrowed slice, with the lifetime of the parsed
//!   buffer, where the C++ uses `base::raw_span`.
//! - `FunctionRef` is a `&mut dyn FnMut`.
//! - `AudioComponent` keeps the C++ spelling of two of its variants,
//!   `AudioOuputController` and `AudiocomponentMax`.
//! - The C++ fuzz tests check only that the functions do not crash. Their Rust
//!   counterparts run the same functions on a fixed set of inputs.
//! - `get_audio_shared_memory_trace_id` hashes the dump name with the SHA-256 that the caller
//!   supplies through the `Sha256` trait. The hash is the one that
//!   `trace_event::MemoryAllocatorDumpGuid` takes: the first eight bytes of the
//!   digest, read as a little-endian number.
//! - `ClocklessAudioSink`: the callback is an `Arc<dyn RenderCallback + Send +
//!   Sync>`, so that the rendering thread can own it. The `Rc` of the
//!   `AudioRendererSink` trait cannot go to another thread, so the sink does
//!   not implement that trait. The methods have the names of the trait, except
//!   `GetOutputDeviceInfo`, which is `output_device_info`.
//!   `get_output_device_info_async` posts to the `TaskQueue` that the caller
//!   names. The time of `TimeTicks::now()` is measured from the first call in
//!   the process, and the playback time with `std::time::Instant`, because
//!   `chromium-base` has no system clock. `get_audio_hash_for_testing` returns
//!   a copy, or `None` when hashing is off. If the thread cannot start, `play`
//!   leaves the sink paused.
//! - `DeferredDestroyUniqueReceiverSet::add` takes the implementation twice: as
//!   `Rc<T>` of the interface, and as `Rc<dyn DeferredDestroy>` of the same
//!   object. The C++ template derives the second from the first.
//! - `MojoAudioEncoderService` takes the conversions between the mojom and
//!   `media` values as the trait `EncoderConversions`. No crate has these
//!   conversions. The service is built with `new`, which returns an `Rc`,
//!   because its callbacks hold a `Weak` to it.
//! - `SpeechRecognitionResult` and the other speech types are read from data
//!   views whose nested structs are themselves data views, so that the read of
//!   a nested struct that fails makes the outer read fail, as in C++.
//! - The enum fields of the data views are typed values. The reader has
//!   already checked the wire numbers, so `Read` does not check them again.

pub mod audio_logging;
pub mod audio_trace_utils;
pub mod cdm_capability_mojom_traits;
pub mod cdm_key_information_mojom_traits;
pub mod clockless_audio_sink;
pub mod deferred_destroy_unique_receiver_set;
pub mod key_system_capability_mojom_traits;
pub mod mojo_audio_encoder_service;
pub mod picture_in_picture_events_info_mojom_traits;
pub mod pipeline_status_mojom_traits;
pub mod speech_recognition_result_mojom_traits;
pub mod ump_message_util;
