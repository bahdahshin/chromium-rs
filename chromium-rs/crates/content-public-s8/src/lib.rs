//! Port of part of the public browser headers of `content/public/browser` and
//! `content/public/common`, and of two `net` headers of this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! Every file of the slice is ported, except for the functions listed under
//! "Not ported" below.
//!
//! - `content/public/browser/permission_status_subscription.h` and `.cc`:
//!   `permission_status_subscription`.
//! - `content/public/browser/permission_controller.h`: `permission_controller`.
//! - `content/public/browser/plugin_service.h`: `plugin_service`.
//! - `content/public/browser/process_selection_user_data.h` and `.cc`:
//!   `process_selection_user_data`.
//! - `content/public/browser/service_process_host_passkeys.h`:
//!   `service_process_host_passkeys`.
//! - `content/public/browser/service_process_info.h` and `.cc`:
//!   `service_process_info`.
//! - `content/public/browser/sms_fetcher.h`: `sms_fetcher`.
//! - `content/public/browser/speech_recognition_audio_forwarder_config.h` and
//!   `.cc`: `speech_recognition_audio_forwarder_config`.
//! - `content/public/browser/speech_recognition_manager.h`:
//!   `speech_recognition_manager`.
//! - `content/public/browser/touch_selection_controller_client_manager.h`:
//!   `touch_selection_controller_client_manager`.
//! - `content/public/browser/trust_token_access_details.h` and `.cc`:
//!   `trust_token_access_details`.
//! - `content/public/browser/tts_controller_delegate_chromeos.h` and `.cc`:
//!   `tts_controller_delegate_chromeos`.
//! - `content/public/browser/usb_delegate.h`: `usb_delegate`.
//! - `content/public/browser/web_ui_url_loader_factory.h`:
//!   `web_ui_url_loader_factory`.
//! - `content/public/browser/webrtc_diagnostics.h`: `webrtc_diagnostics`.
//! - `content/public/browser/webui_config.h` and `.cc`: `webui_config`.
//! - `content/public/common/profiling.h` and `.cc`: `profiling`.
//! - `net/http/http_no_vary_search_data.h` and `.cc`:
//!   `http_no_vary_search_data`.
//! - `net/device_bound_sessions/session_json_utils.h` and `.cc`:
//!   `session_json_utils`.
//!
//! ## Not ported
//!
//! These static accessors are process-wide objects of the C++ code. Their
//! implementations are in other slices, so they are not ported here:
//!
//! - `PluginService::GetInstance` and `PluginService::PurgePluginListCache`.
//! - `SpeechRecognitionManager::GetInstance`. The Rust port has only the
//!   manager set for testing in the current thread (`get_instance`).
//! - `SmsFetcher::Get`.
//! - `WebRtcDiagnostics::GetInstance`.
//! - `GetShapeDetectionService` of `service_process_host_passkeys.h`. The pass
//!   key of its friend class is ported.
//!
//! ## Tests not ported
//!
//! The tests of `net/http/http_no_vary_search_data_unittest.cc` are ported in
//! `http_no_vary_search_data_tests`. Some of the C++ tests are parameterized
//! tables, and the Rust tests run each table in one test function. The C++
//! tests of that file are `HttpNoVarySearchCreateTest`,
//! `HttpNoVarySearchDataTest` (parse, serialize, comparison operators, hash and
//! describe), the parameterized response-header and equivalence tests,
//! `HttpNoVarySearchTest.CanonicalizeQuery`, the histogram tests, and the
//! pickle tests.
//!
//! No other file of the slice has a C++ unit test.
//!
//! ## Differences from the C++
//!
//! - The feature list and the histograms are passed in as arguments, not read
//!   from globals.
//! - Virtual classes are traits. Their data members are fields of a struct.
//! - The pass keys of `WebUIURLLoaderFactoryPasskey` and of the service process
//!   host classes have a public constructor. The C++ friend classes are in
//!   other slices and cannot be named here, so the friend check is not kept.
//! - `PermissionResultSubscription::should_include_device_status` has no
//!   initializer in C++. The Rust port starts it as `false`.
//! - The `blink::mojom::PermissionDescriptorPtr` argument is an `Option`,
//!   because a mojom pointer may be null.
//! - `HttpNoVarySearchData::deserialize_from_pickle` refuses a parameter name
//!   that is not UTF-8. The C++ strings can hold any bytes.
//! - `session_json_utils` returns `Box<SessionError>` as its error, so that the
//!   `Result` stays small.
//! - `HttpNoVarySearchData::serialize_to_pickle` panics if the number of
//!   parameters does not fit in an `i32`, as the pickle format requires.
//! - The JSON depth limit of `session_json_utils` is checked after parsing.
//!   The C++ reader checks it while it parses.
//! - The flush thread of `profiling` is a process-wide `OnceLock`, as the C++
//!   `NoDestructor` is. `Profiling` itself holds only the backend.
//! - `SpeechRecognitionAudioForwarderConfig`'s copy constructor that passes
//!   the pipe is `take_from`, which leaves `None` in the source.
//! - `TrustTokenAccessDetails::from_mojom` takes a conversion function for the
//!   origins, because the mojom origin type is converted by the network crates.

pub mod permission_status_subscription;

pub mod http_no_vary_search_data;

#[cfg(test)]
mod http_no_vary_search_data_tests;
pub mod permission_controller;
pub mod plugin_service;
pub mod process_selection_user_data;
pub mod profiling;
pub mod service_process_host_passkeys;
pub mod service_process_info;
pub mod session_json_utils;
pub mod sms_fetcher;
pub mod speech_recognition_audio_forwarder_config;
pub mod speech_recognition_manager;
pub mod touch_selection_controller_client_manager;
pub mod trust_token_access_details;
pub mod tts_controller_delegate_chromeos;
pub mod usb_delegate;
pub mod web_ui_url_loader_factory;
pub mod webrtc_diagnostics;
pub mod webui_config;
