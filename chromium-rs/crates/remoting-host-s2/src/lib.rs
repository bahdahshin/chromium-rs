// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `remoting/host` in slice 2.
//!
//! Each module is named after its C++ file. `(file)` rows in `PORTED.tsv`
//! cover constants and types declared at file scope.
//!
//! ## C++ files
//!
//! Each file below has a module here. `PORTED.tsv` says, for each C++ function,
//! what became of it, including the functions that are missing.
//!
//! - `agent_integration_configurator.{h,cc}`
//! - `audio_silence_detector.{h,cc}`
//! - `base/pointer_utils.h`
//! - `chromoting_host_services_provider.h`
//! - `clipboard.h`
//! - `cursor_visibility_notifier.{h,cc}`
//! - `desktop_resizer.h`
//! - `desktop_session_connector.h`
//! - `file_transfer/file_operations.h`
//! - `heartbeat_service_client.{h,cc}`
//! - `host_status_monitor.{h,cc}`
//! - `host_status_observer.h`
//! - `host_window.{h,cc}`
//! - `ipc_constants.{h,cc}`
//! - `ipc_host_event_logger.{h,cc}`
//! - `it2me/it2me_confirmation_dialog.h`
//! - `it2me/it2me_constants.{h,cc}`
//! - `it2me/it2me_helpers.{h,cc}`
//! - `it2me/reconnect_params.{h,cc}`
//! - `linux/audio_pipe_reader.{h,cc}`
//! - `linux/capture_stream_manager.h`
//! - `linux/dbus_interfaces/org_freedesktop_DBus_Properties.h`
//! - `linux/remote_user_desktop_session_creator.h`
//! - `linux/session_routing_config.{h,cc}`
//! - `native_messaging/native_messaging_constants.{h,cc}`
//! - `pairing_registry_delegate.{h,cc}`
//!
//! ## Not ported
//!
//! These functions are missing. Each is declared in a header of this slice,
//! and on Linux it is defined in a file that no crate has:
//!
//! - `AgentIntegrationConfigurator::IsSupported` and `::Create`, in
//!   `agent_integration_configurator_linux.cc`.
//! - `Clipboard::Create`, in `clipboard_x11.cc` (Linux) and
//!   `chromeos/clipboard_aura.cc` (ChromeOS).
//! - `DesktopResizer::Create`, in `linux/desktop_resizer_linux.cc`.
//! - `HostWindow::CreateContinueWindow` and `HostWindow::CreateDisconnectWindow`,
//!   in `continue_window_linux.cc` and `disconnect_window_linux.cc`.
//! - `It2MeConfirmationDialogFactory::Create`, in
//!   `it2me/it2me_confirmation_dialog_linux.cc`.
//! - `CreatePairingRegistryDelegate`, in `pairing_registry_delegate_linux.cc`.
//!
//! These are defined only for Windows or Apple systems, so they are not ported:
//!
//! - `HostWindow::CreateAutoHidingDisconnectWindow` and
//!   `HostWindow::CreatePrivacyOverlay` (Windows).
//! - `GetInstalledBinaryPath` (Windows), and `GetAgentProcessBrokerServerName`
//!   and `GetDesktopSessionServerName` (Apple), in `ipc_constants.cc`.
//!
//! `CRefCounted::operator*` and `CRefCounted::operator->` are not ported. They
//! dereference a raw pointer, which needs `unsafe` in Rust. `CRefCounted::get`
//! returns the pointer instead.
//!
//! `AudioPipeReaderTraits::Destruct` is ported as
//! `AudioPipeReaderTraits::destruct`. It posts the deletion to the reader's task
//! runner when the last `AudioPipeReaderRef` is dropped.
//!
//! ## Tests not ported
//!
//! - The Windows and macOS tests in `host_window_unittest.cc` are compiled only
//!   for those platforms, so they are not ported. The Linux test is ported.
//!
//! All other C++ `TEST` and `TEST_F` cases in this slice are ported, with the
//! same inputs and expected values. The `AudioPipeReader` tests use a regular
//! file in place of the FIFO, and a fake environment in place of the file
//! watcher, the timer and the I/O thread.
//!
//! ## Differences from the C++
//!
//! - Callbacks are `Box<dyn FnOnce(..)>`, and interfaces are traits.
//! - Raw pointers and `scoped_refptr` are replaced by `Rc`, `Weak` and `RefCell`.
//!   `AssociatedRemote` is replaced by `Remote`.
//! - `ObserverList` is `chromium_base::observers::ObserverList`, which holds
//!   `Rc` observers.
//! - `AudioPipeReader` calls its observers synchronously, from the timer
//!   callback, on the reader's thread. The C++ posts each notification to the
//!   thread that registered the observer.
//! - `SessionRoutingConfig::write_to_file` and `load_and_validate` take the
//!   owner UID as a parameter, because `std` has no `geteuid`. The written JSON
//!   is compact, not pretty-printed. The warning for unknown keys is not ported.
//! - `AudioPipeReader` uses an `AudioPipeEnvironment` trait for the directory
//!   watcher, the readable watch, the timer, the pipe buffer size and the clock.
//!   `fpathconf` failures fall back to 4096 bytes.
//! - `AudioSilenceDetector` uses wrapping arithmetic where the C++ overflows.
//! - `IpcServerName` is a `PathBuf`. Debug names use `cfg!(debug_assertions)`
//!   where the C++ uses `NDEBUG`.
//! - `HostWindow` capture-exclusion support is a thread-local override, which
//!   `CaptureExclusionSupportedOverride` restores when dropped.
//! - `CaptureStreamManager::Subscription` is defined in this crate, because the
//!   chromium-base version has a private constructor.
//! - `GetXDGDirectory` falls back to `HOME`, then `TMPDIR`, then `/tmp`, as
//!   `base::GetHomeDir` does on Linux.
//! - `std::list` is `Vec`, and `std::map` is `BTreeMap`.

pub mod agent_integration_configurator;
pub mod audio_silence_detector;
pub mod base;
pub mod chromoting_host_services_provider;
pub mod clipboard;
pub mod cursor_visibility_notifier;
pub mod desktop_resizer;
pub mod desktop_session_connector;
pub mod file_transfer;
pub mod heartbeat_service_client;
pub mod host_status_monitor;
pub mod host_status_observer;
pub mod host_window;
pub mod ipc_constants;
pub mod ipc_host_event_logger;
pub mod it2me;
pub mod linux;
pub mod native_messaging;
pub mod pairing_registry_delegate;
