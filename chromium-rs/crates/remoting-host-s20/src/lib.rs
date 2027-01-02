// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `remoting/host`, and of the other files of this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `remoting/host/heartbeat_sender.{h,cc}`: `heartbeat_sender`, with its 12
//!   unit tests.
//! - `remoting/host/zombie_host_detector.{h,cc}`: `zombie_host_detector`, with
//!   its 9 unit tests.
//! - `remoting/host/register_support_host_request.h`:
//!   `register_support_host_request`.
//! - `remoting/host/passthrough_register_support_host_request.{h,cc}`:
//!   `passthrough_register_support_host_request`.
//! - `ash/login/ui/lock_contents_view_constants.h`:
//!   `lock_contents_view_constants`.
//! - `ash/public/cpp/annotator/annotator_tool.{h,cc}`: `annotator_tool`.
//! - `ash/scanner/scanner_text.{h,cc}`: `scanner_text`, with its 4 unit tests.
//! - `ash/webui/boca_receiver_app_ui/audio_packet_converter.{h,cc}`:
//!   `audio_packet_converter`, with its 6 unit tests.
//! - `ash/scanner/scanner_command_delegate.{h,cc}`: `scanner_command_delegate`,
//!   with `get_weak_ptr`.
//! - `ash/webui/shortcut_customization_ui/backend/text_accelerator_part.{h,cc}`:
//!   `text_accelerator_part`, with all of its unit tests. The parameterized
//!   tests are loops over their values: the 4 modifiers and the 12 key codes.
//! - `ash/quick_pair/common/logging.{h,cc}`: `quick_pair_logging`, with its 3
//!   unit tests (one of them partly, see "Tests not ported").
//! - `ash/webui/eche_app_ui/apps_launch_info_provider.{h,cc}`:
//!   `apps_launch_info_provider`, with its 1 unit test.
//! - `ash/webui/eche_app_ui/eche_connection_metrics_recorder.{h,cc}`:
//!   `eche_connection_metrics_recorder`.
//! - `ash/webui/annotator/untrusted_annotator_page_handler_impl.{h,cc}`:
//!   `untrusted_annotator_page_handler_impl`. The C++ has no unit test.
//! - `ash/calendar/calendar_controller.{h,cc}`: `calendar_controller`. The C++
//!   has no unit test.
//! - `services/viz/public/cpp/compositing/frame_deadline_mojom_traits.{h,cc}`:
//!   `frame_deadline_mojom_traits`.
//! - `services/viz/public/cpp/compositing/frame_timing_details_mojom_traits.{h,cc}`:
//!   `frame_timing_details_mojom_traits`.
//! - `services/audio/log_adapter.{h,cc}`: `log_adapter`.
//! - `services/audio/public/cpp/debug_recording_mojom_traits.{h,cc}`:
//!   `debug_recording_mojom_traits`.
//!
//! ## Not ported
//!
//! Nothing of the files above is left out. Each function of them has a row in
//! PORTED.tsv.
//!
//! ## Tests not ported
//!
//! - `ash/quick_pair/common/logging_unittest.cc`, `LogsSavedToBuffer`: the fourth
//!   check, of a VERBOSE message in the log buffer, is not ported. The log buffer
//!   of `ash-system-s3` has no VERBOSE level, so it cannot hold that message.
//! - Every other test of the files above is ported. The fixture of
//!   `ash/webui/eche_app_ui/apps_launch_info_provider_unittest.cc` has a
//!   `ScopedFeatureList` with no feature in it. It is not ported, since the
//!   test does not use it.
//!
//! ## Differences from the C++
//!
//! - `HeartbeatSender` is generic over the signal strategy, and it is shared as
//!   `Rc<RefCell<...>>`. Its timers are tasks of the `TaskQueue` it is given.
//! - The delegate, observer and OAuth token getter are held as `Weak` pointers.
//!   The caller keeps them alive, as the C++ caller keeps the raw pointers
//!   alive.
//! - The `SharedURLLoaderFactory` and the `set_fqdn` flag of the C++ constructor
//!   are not taken, and `host_id` is accepted but not stored: the C++ never
//!   reads them.
//! - `HeartbeatSender` logs nothing: `HOST_LOG`, `LOG` and `VLOG` are left out.
//! - `ZombieHostDetector` takes the connection type as a function, where the C++
//!   calls `net::NetworkChangeNotifier::GetConnectionType()`. Its check timer
//!   and its clock are the `TaskQueue` it is given.
//! - `ConvertAudioPacketToMojom` copies only whole 16-bit samples. A trailing
//!   odd byte is not copied.
//! - `scanner_text` keeps its text as UTF-16 code units (`Vec<u16>`), so that
//!   unpaired surrogates are kept.
//! - `DecodedAudioPacket` stands in for the `boca_receiver.mojom` struct, which
//!   no crate has.
//! - `scanner_command_delegate`: `GetWeakPtr` is `base::WeakPtr`, which is a
//!   `std::rc::Weak` here. It is a method with `where Self: Sized`, so the trait
//!   is still usable as a trait object for the other methods.
//! - `text_accelerator_part`: `mojom::TextAcceleratorPart` and its type enum are
//!   ported here, since `accelerator_info.mojom` has no crate. The text is UTF-16
//!   (`Vec<u16>`), and the field `type` is `type_`. A modifier that is not one of
//!   the four flags panics, as the C++ `NOTREACHED()` does.
//! - `quick_pair_logging`: the standard logging system is
//!   `chromeos_ash_s1::logging`, and the log buffer is `ash_system_s3`'s. The
//!   macro is `qp_log!(INFO, "...")` instead of `QP_LOG(INFO) << ...`. Logging is
//!   turned off per thread, not per process, as the tests run on several threads.
//!   A VERBOSE message is not added to the log buffer (see "Tests not ported").
//!   A FATAL message panics after it is logged. Without an installed standard
//!   logging system, the messages go only to the log buffer.
//! - `frame_deadline_mojom_traits` and `frame_timing_details_mojom_traits`: the
//!   reads of the generated data views are the traits `FrameDeadlineDataView`
//!   and `FrameTimingDetailsDataView`. `frame_deadline` `read` returns a
//!   `Result`, and does not change `out` when it fails. `frame_timing_details`
//!   `read` returns a bool and keeps the fields read before the failure, as the
//!   C++ does. `viz::FrameTimingDetails` is ported here with its fields, since
//!   `components/viz/common/frame_timing_details.h` is not in a ported crate.
//! - `log_adapter`: the calls are posted to the `TaskQueue`, and arrive in order.
//!   The C++ `mojo::Remote` is bound when the adapter is made. The conversion of
//!   the `media::AudioParameters` is `services_network_s18`'s.
//! - `debug_recording_mojom_traits`: the two matches are exhaustive, so they do
//!   not need a `NOTREACHED()`.
//! - `untrusted_annotator_page_handler_impl`: the annotator Mojo interfaces are
//!   the traits `UntrustedAnnotatorPage` and `UntrustedAnnotatorPageHandler`.
//!   The receiver target holds a `Weak`, so the receiver does not keep the
//!   handler alive. The WebUI is an `Option<Weak<dyn WebUI>>`, since the C++
//!   pointer may be null. Without an `AnnotatorControllerBase` the callbacks from
//!   the page panic.
//! - `apps_launch_info_provider`: the provider borrows the connection status
//!   handler, where the C++ keeps a raw pointer to it.
//! - `eche_connection_metrics_recorder`: the base class
//!   `secure_channel::NearbyMetricsRecorder` is the trait `NearbyMetricsRecorder`
//!   here, since its crate does not build yet. The histograms are the `Histograms`
//!   given to the constructor. A duration or latency is recorded in milliseconds,
//!   as `UmaHistogramTimes` and `UmaHistogramLongTimes100` do.
//! - `calendar_controller`: the constructor takes the session controller as a
//!   `SessionObserverRegistry`, in place of `SessionController::Get()`. The
//!   calendar client is the marker trait `CalendarClient`, and the controller
//!   keeps it as a `Weak`, so a client that is gone is not found. The clients are
//!   kept in the order of registration, and a client registered again replaces the
//!   old one.

pub mod annotator_tool;
pub mod apps_launch_info_provider;
pub mod audio_packet_converter;
pub mod calendar_controller;
pub mod debug_recording_mojom_traits;
pub mod eche_connection_metrics_recorder;
pub mod frame_deadline_mojom_traits;
pub mod frame_timing_details_mojom_traits;
pub mod heartbeat_sender;
pub mod lock_contents_view_constants;
pub mod log_adapter;
pub mod passthrough_register_support_host_request;
pub mod quick_pair_logging;
pub mod register_support_host_request;
pub mod scanner_command_delegate;
pub mod scanner_text;
pub mod text_accelerator_part;
pub mod untrusted_annotator_page_handler_impl;
pub mod zombie_host_detector;
