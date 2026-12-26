// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `remoting/host` in slice 1: the host
//! configuration, the desktop environment interfaces, display geometry and
//! the host exit codes.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `remoting/host/action_executor.{h,cc}`: `action_executor.rs`.
//! - `remoting/host/active_display_monitor.{h,cc}`: `active_display_monitor.rs`.
//! - `remoting/host/audio_capturer.{h,cc}`: `audio_capturer.rs`. The static
//!   functions `IsSupported` and `Create` are not ported (see below).
//! - `remoting/host/base/desktop_environment_options.{h,cc}`: `base/desktop_environment_options.rs`.
//! - `remoting/host/base/host_exit_codes.{h,cc}`: `base/host_exit_codes.rs`.
//! - `remoting/host/base/screen_controls.h`: `base/screen_controls.rs`.
//! - `remoting/host/base/screen_resolution.{h,cc}`: `base/screen_resolution.rs`.
//! - `remoting/host/base/switches.{h,cc}`: `base/switches.rs`, for the names
//!   that are compiled for Linux and ChromeOS.
//! - `remoting/host/client_session_events.h`: `client_session_events.rs`.
//! - `remoting/host/config_watcher.h`: `config_watcher.rs`.
//! - `remoting/host/crash_process.{h,cc}`: `crash_process.rs`.
//! - `remoting/host/desktop_display_info.{h,cc}`: `desktop_display_info.rs`.
//! - `remoting/host/desktop_display_info_monitor.h`: `desktop_display_info_monitor.rs`.
//! - `remoting/host/desktop_environment.h`: `desktop_environment.rs`.
//! - `remoting/host/host_config.{h,cc}`: `host_config.rs`.
//! - `remoting/host/host_event_logger.h`: `host_event_logger.rs`, the trait only.
//! - `remoting/host/input_injector_metadata.h`: `input_injector_metadata.rs`.
//! - `remoting/host/input_injector.h`: `input_injector.rs`, the trait only.
//! - `remoting/host/remote_open_url/url_forwarder_configurator.{h,cc}`: `remote_open_url/url_forwarder_configurator.rs`.
//! - `remoting/host/webauthn/remote_webauthn_state_change_notifier.h`: `webauthn/remote_webauthn_state_change_notifier.rs`.
//! - `remoting/host/usage_stats_consent.h`: `usage_stats_consent.rs`. The three
//!   functions are ported from `usage_stats_consent_linux.cc`, which defines
//!   them for Linux.
//!
//! The webrtc types that these files use are in `webrtc_types`. webrtc is not
//! ported and its sources are not in the tree, so that module is a small
//! stand-in with the members this slice calls.
//!
//! ## Not ported
//!
//! - `remoting/host/audio_capturer.h`: `AudioCapturer::IsSupported` and
//!   `AudioCapturer::Create` are declared only, and are defined by the
//!   platforms. The trait and `is_valid_sample_rate` are ported.
//! - `remoting/host/input_injector.h`: `InputInjector::Create` and
//!   `InputInjector::SupportsTouchEvents` are declared only, and are defined by
//!   the platforms. The trait is ported.
//! - `remoting/host/host_event_logger.h`: `HostEventLogger::Create` is declared
//!   only, and needs `HostStatusMonitor`, which no crate has. The trait is
//!   ported.
//! - `remoting/host/remote_open_url/url_forwarder_configurator.h`:
//!   `UrlForwarderConfigurator::Create` is declared here and defined for Linux
//!   outside this slice, so the Linux `Create` is not ported. The `.cc` file
//!   has the other definition, which is compiled for every system except Linux
//!   and Windows, ChromeOS included. It is ported as
//!   `create_unsupported_platform`, and returns null as the C++ does.
//! - `remoting/host/base/switches.{h,cc}`: the Windows and Apple names.
//! - `remoting/host/desktop_environment.h`: the classes that no ported crate
//!   has (`KeyboardLayoutMonitor`, `FileOperations`,
//!   `AgentIntegrationConfigurator`, `AudioInjector`, `ClientSessionControl`).
//!   They are associated types of the traits. The C++ `CreateCallback` and
//!   the other callbacks are `Box<dyn FnOnce>` or `Rc<dyn Fn>`.
//!
//! ## Tests not ported
//!
//! - `base/desktop_environment_options_unittest.cc`: `DesktopEnvironmentOptionsTest.PrivacyOverlayImplicitlyEnablesSckCapturer`
//!   and `DesktopEnvironmentOptionsTest.ExplicitlyDisabledSckCapturerDisablesPrivacyOverlay`.
//!   Both check the ScreenCaptureKit behaviour that is set only in the Apple
//!   branch of `ApplySessionOptions`, which is not ported.
//!
//! ## Differences from the C++
//!
//! - The webrtc geometry and capture options are in `webrtc_types`. The
//!   webrtc `kFullDesktopScreenId` value -1 and the `is_empty` rule of
//!   `DesktopSize` (a width or height of zero or less) are taken from webrtc
//!   and not checked against its sources.
//! - `DesktopDisplayInfo::CalcSizeDips` computes in 64 bits and saturates to
//!   `i32`.
//! - `ScreenResolution::ScaleDimensionsToDpi` gives 0 for an axis whose
//!   resolution DPI is zero.
//! - `DesktopVector::subtract` saturates. `DesktopDisplayInfo::to_fractional_coordinate`
//!   wraps the coordinate difference (it is in range when a display contains
//!   the point).
//! - `CrashProcess` panics with the message of the C++ `NOTREACHED`, cut to
//!   1023 bytes at a character boundary.
//! - `HostConfigFromJson`: if `xmpp_login` or `host_owner_email` is not a
//!   string, the value is dropped and the key stays unset. The C++ `GetStr()`
//!   needs a string.
//! - `HostConfigToJsonFile` writes a temporary file next to the target and renames
//!   it. The C++ `ImportantFileWriter` also retries and flushes its own way.
//! - `ConfigWatcher::Watch` takes a `Weak` delegate. Delegate methods take
//!   `&self`.
//! - `InputInjectorMetadata` is generic over the portal session type, because
//!   the webrtc XDG session type is not in any crate. The PipeWire options
//!   (`WEBRTC_USE_PIPEWIRE`) are set as on a Linux build with PipeWire. The
//!   build flag is not checked.
//! - `DesktopCaptureOptions` has only the fields this slice uses.
//! - `DesktopEnvironmentOptions::capture_video_on_dedicated_thread` returns the
//!   stored value, as the Linux branch does. The ChromeOS branch, which returns
//!   false, is tested through a private helper.
//! - Logging (`LOG`, `HOST_LOG`, `NOTIMPLEMENTED`) is left out.
//! - `CreateCallback` gets `None` where the C++ passes a null `unique_ptr`.
//! - `DesktopEnvironment` returns its capturers, cursor monitor and input
//!   injector as associated types, not as trait objects, so an implementation
//!   names one concrete type for each.

pub mod action_executor;
pub mod active_display_monitor;
pub mod audio_capturer;
pub mod base;
pub mod client_session_events;
pub mod config_watcher;
pub mod crash_process;
pub mod desktop_display_info;
pub mod desktop_display_info_monitor;
pub mod desktop_environment;
pub mod host_config;
pub mod host_event_logger;
pub mod input_injector;
pub mod input_injector_metadata;
pub mod remote_open_url;
pub mod usage_stats_consent;
pub mod webauthn;
pub mod webrtc_types;
