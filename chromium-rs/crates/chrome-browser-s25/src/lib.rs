// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of `chrome/browser` that this slice covers: the image
//! decoder, the Launchpad task types and their mojom traits, the DIAL device
//! description, the supported image type validator, the MTP object enumerator,
//! the pressure metrics, the navigation predictor features, the Nearby Share
//! attachment, power client and WebRTC request builder, and the network probe
//! message. See `PORTED.tsv` for the function by function status.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Tracing output. The counters that the C++ `TRACE_COUNTER1` emits go to the
//!   [`pressure_metrics_reporter::TraceSession`] trait, which the caller
//!   implements. Nothing in this crate writes to the tracing system.
//! - Decoding real images. The C++ decodes with Skia in a separate process. The
//!   port takes the decoder as the [`image_decoder::IsolatedDataDecoder`] trait,
//!   and the tests use a fixture decoder.
//! - Generated code. The mojom and protobuf messages used here are not in the
//!   workspace as generated code for these files, so they are stood in by
//!   traits and local models. See the next section.
//!
//! ## Tests not ported
//!
//! None. Each `TEST`, `TEST_F` and `TEST_P` of the seven unit test files has a
//! Rust test with the same name in snake case. Five Rust names end in `_test`,
//! where the C++ name would clash with a function of the crate:
//! `get_task_expiration_time_test`, `get_earliest_active_deadline_time_test`,
//! `filter_tasks_for_surface_test`, `build_send_request_test` and
//! `build_receive_request_test`. The death test is `#[should_panic]`.
//!
//! The image decoder fixtures are the 1x1 PNG and JPEG bytes of the C++ tests.
//! The Launchpad mojom tests use fake data views in place of mojo serialization,
//! so the checks that the C++ makes on the serialized message are made on the
//! result of the reader. The Launchpad DST test uses a New York time zone from
//! this crate, not the libc time zone override.
//!
//! ## Differences from the C++
//!
//! - Singleton: `ImageDecoder::GetInstance` is [`image_decoder::ImageDecoder::get_instance`].
//!   It is a `thread_local`, so each thread has one decoder, made on its first
//!   call with the isolated decoder that the caller passes in. The requests and
//!   their task queues are single-threaded, so a request is always used with the
//!   decoder of its thread. The `Start` and `Cancel` functions are methods of
//!   that decoder.
//! - Pressure metrics: the C++ `SequenceBound` is
//!   [`pressure_metrics_reporter::SequenceBound`] on a
//!   [`chromium_base::task::TaskQueue`] that the caller runs, and the two
//!   repeating timers are [`pressure_metrics_reporter::TaskQueueTimer`]. The
//!   trace session observer list is the `ObserverList` of `chromium_base`. An
//!   observer that has been dropped is no longer called, which replaces the
//!   removal in the C++ destructor. The reporter's destructor is the drop of its
//!   `SequenceBound`, which posts the destruction of the worker to the queue.
//! - File reads: the pressure metrics and the validator read files on the
//!   calling thread, not on a thread pool, because the result callback is not
//!   `Send`. The validator reports a read error through the task queue, so its
//!   callback never runs inside the call that starts the validation.
//! - Validator: a second validation may start once the first has its result, as
//!   in C++, where the callback moves into the decode. Dropping the validator
//!   while a decode is in progress cancels the decode, so the callback does not
//!   run. `supports_file_type` uses a port of the Linux `FilePath::Extension`,
//!   which also handles a name that starts with a dot.
//! - Mojom stand-ins: the `*DataView` traits in
//!   [`launchpad_types_mojom_traits`] stand in for the generated mojom traits.
//!   The Read functions return `Option`, where the C++ returns `bool` and fills
//!   an out-parameter. The mojom enums for `Nearby Share` share types are
//!   associated types of [`attachment::AttachmentKind`].
//! - Power client: `PowerClient::Observer` is the trait
//!   [`power_client::PowerObserver`], and `set_suspended` is public, where the C++
//!   method is protected.
//! - Protobuf stand-ins: [`instantmessaging_proto`] and
//!   [`probe_message_proto`] are local models of the messages that these files
//!   use, with the same field numbers and encoding through
//!   `chromium_proto::wire`. The probe packet key is copied from
//!   `probe_message.h` as [`probe_message_proto::ENCODING_STRING`].
//! - Time zones: the Launchpad deadline logic takes a
//!   [`launchpad_task::LocalTimeZone`]. The default [`launchpad_task::UtcLocalTime`]
//!   uses UTC, because this crate has no access to the system time zone.
//! - Strings: `std::string` holding binary data is `Vec<u8>`, and `std::optional`
//!   is `Option`. Getters that return a `std::variant` member return `Option`.
//! - Features: `navigation_predictor_features` gives the Linux and ChromeOS
//!   defaults, which is the platform this crate builds for.
//! - Enumerator names: `MTPDeviceObjectEnumerator` is
//!   [`mtp_device_object_enumerator::MtpDeviceObjectEnumerator`], and its
//!   `GetEntryId` returns an `Option<u32>`.
//! - Histograms: `UmaHistogramPercentage` records into
//!   [`chromium_base::metrics::Histograms`], which tests can check.
//! - Probe packet: `MakeEncodedPacket` and `ParseInput` use the model, and on a
//!   parse failure `ParseInput` leaves the output packet unchanged.

pub mod attachment;
pub mod image_decoder;
pub mod instantmessaging_proto;
pub mod launchpad_task;
pub mod launchpad_types_mojom_traits;
pub mod mtp_device_object_enumerator;
pub mod navigation_predictor_features;
pub mod parsed_dial_device_description;
pub mod power_client;
pub mod pressure_metrics;
pub mod pressure_metrics_reporter;
pub mod probe_message;
#[allow(non_camel_case_types)]
pub mod probe_message_proto;
pub mod supported_image_type_validator;
pub mod webrtc_request_builder;
