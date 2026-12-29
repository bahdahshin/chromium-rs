// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Linux, desktop and file transfer parts of `remoting/host/`.
//!
//! The C++ files covered are `crash/crashpad_tester.h`, `curtain_mode.h`,
//! `delegating_desktop_display_info_monitor.{h,cc}`,
//! `desktop_display_info_loader.h`, `file_transfer/ensure_user.h` (with the
//! Linux implementation, `ensure_user_no_op.cc`), `file_transfer/file_chooser.h`,
//! `file_transfer/rtc_log_file_operations.{h,cc}`, `host_event_reporter.h`,
//! `host_secret.{h,cc}`, `it2me/it2me_confirmation_dialog_proxy.{h,cc}`,
//! `linux/capture_stream.h`, `linux/certificate_watcher.{h,cc}`,
//! `linux/dbus_interfaces/org_freedesktop_portal_Clipboard.h`,
//! `linux/dbus_interfaces/org_gnome_Mutter_ScreenCast.h`,
//! `linux/fd_string_reader.{h,cc}`, `linux/gnome_display_config.{h,cc}`,
//! `linux/input_injector_constants_linux.h`, `linux/lock_state_tracker.h`,
//! `linux/portal_desktop_resizer.{h,cc}`, `mojo_video_capturer_list.{h,cc}` and
//! `resources.h`. The per-function status is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `linux/capture_stream.h`: `GetWeakPtr()`. The interface is the trait
//!   `CaptureStream`, which has the webrtc types as associated types. Its
//!   PipeWire implementation is not in this slice.
//! - `linux/scoped_glib.{h,cc}`: `ScopedGVariant` and `TakeGVariant()`. They
//!   own a raw `GVariant*` and sink its floating reference. A `GVariantRef` of
//!   `remoting-host-s4` owns its value through an `Arc`, and no `GVariant*`
//!   exists, so there is nothing to take over.
//! - `linux/dbus_interfaces/*.h`: the generated D-Bus proxy classes, which need
//!   a D-Bus library. The names and types of the interfaces are ported.
//! - `resources.h`: `LoadResources()` is defined in `resources_linux.cc`, which
//!   is not in this slice. It needs `dladdr()` to find the module, and the
//!   shared `ResourceBundle` with its locale directory.
//! - The `Create` factories of `curtain_mode`, `host_event_reporter`,
//!   `file_transfer/file_chooser` and `desktop_display_info_loader`, which are
//!   defined per platform outside this slice. `ensure_user.h` has its Windows and
//!   macOS implementations outside this slice as well.
//! - `crash/crashpad_tester.h`: the functions it declares are defined in
//!   `crashpad_tester_main.cc`, outside this slice. Its constants are ported.
//! - `DelegatingDesktopDisplayInfoMonitor::GetLatestDisplayInfo`: the trait
//!   method returns a reference into a `RefCell`, which cannot be returned.
//!   `with_latest_display_info` gives the same value to a closure.
//! - `PortalDesktopResizer::GetWeakPtr` and `CaptureStream::GetWeakPtr`: a Rust
//!   value has no weak pointer to itself. The callers hold the values in an
//!   `Rc` and make the `Weak` from it.
//!
//! ## Tests not ported
//!
//! - `mojo_video_capturer_list_unittest.cc`, `ExerciseOneCapturer`: it delivers
//!   frames through the Mojo endpoints of `MojoVideoCapturer`, which is planned
//!   for `remoting-host-s6`. The other two tests are ported.
//! - `resources_unittest.cc`, `ResourcesTest.ProductName`: it needs
//!   `LoadResources()`, which is not in this slice.
//!
//! ## Differences from the C++
//!
//! - `linux/certificate_watcher_unittest.cc`: the five tests have the names and
//!   the expected restart counts of the C++ tests. A fake file watcher, which the
//!   test fires, takes the place of inotify, and temporary directories hold the
//!   files.
//! - `RtcLogFileReader` names the file in UTC, not in local time. The task queue
//!   is passed to `RtcLogFileOperations::new` instead of being taken from the
//!   current thread. `read_partially` with a negative maximum returns no data.
//!   A second `open` keeps the file name of the first.
//!   The home directory is passed in, and logging is left out.
//! - `GnomeDisplayConfig::AddMonitorFromVariant` and
//!   `AddLogicalMonitorFromVariant` ignore a value of the wrong type without
//!   logging it. The GVariant values are `GVariantRef` of `remoting-host-s4`.
//! - The D-Bus interface constants keep their type strings as `&str`, not as
//!   `gvariant::Type`, since the type cannot be built in a `const`.
//! - `GnomeDisplayConfig::PackVertically` sorts stably. The C++ uses
//!   `std::ranges::sort`, which is not stable. The layout arithmetic saturates
//!   instead of overflowing. `GnomeDisplayConfig` transposes by choosing the
//!   axis, not by a `const_cast`.
//! - `It2MeConfirmationDialogProxy` does not check the thread it runs on. The
//!   queues are given to the constructor. A result that arrives when no callback
//!   is waiting is ignored. The event draining test uses a plain posted task in
//!   place of the C++ blocker.
//! - `FdStringReader` reads a pipe through the trait `FileDescriptorWatcher`,
//!   not `base::FileDescriptorWatcher`. A file is read on the calling thread,
//!   with `read`, not a memory map. The data is bytes, since a C++ `std::string`
//!   may hold any bytes. A read error carries the `io::Error` text, not
//!   `strerror()`.
//! - `host_secret` takes its random source as a parameter. The C++ uses
//!   `CryptoRandomInt`.
//! - `MojoVideoCapturerList` is generic over the capturer type, which implements
//!   the trait `MojoCapturer`. The caller creates the capturer, and passes a
//!   function that does it to `create_video_capturer`; the function returning no
//!   capturer gives no result. A disconnect handler removes its capturer only
//!   while that capturer is still in the list.
//! - `PortalDesktopResizer` does not log.
//! - `CaptureStream::set_pipewire_stream_default` passes -1 for
//!   `kInvalidPipeWireFd`. The value is not compared with the webrtc header,
//!   which is not in the source tree.
//! - `LoadResources()` is not ported, so the locale strings of `resources.h`
//!   are not available here.

pub mod crash;
pub mod curtain_mode;
pub mod delegating_desktop_display_info_monitor;
pub mod desktop_display_info_loader;
pub mod file_transfer;
pub mod host_event_reporter;
pub mod host_secret;
pub mod it2me;
pub mod linux;
pub mod mojo_video_capturer_list;
mod persistent_hash;
