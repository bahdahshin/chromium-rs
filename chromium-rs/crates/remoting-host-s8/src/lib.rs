// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Linux host files of `remoting/host/linux` that are in slice
//! `remoting-host-s8`, and some files of `remoting/host` and
//! `remoting/client/common`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `remoting/host/linux/keyboard_layout_monitor_utils.h` and `.cc`, in
//!   [`keyboard_layout_monitor_utils`].
//! - `remoting/host/linux/systemd_utils.h` and `.cc`, in [`systemd_utils`].
//! - `remoting/host/setup/pin_validator.h` and `.cc`, in [`pin_validator`].
//! - `remoting/host/terminal_process_monitor_linux.h` and `.cc`, in
//!   [`terminal_process_monitor_linux`].
//! - `remoting/host/linux/pipewire_mouse_cursor_capturer.h` and `.cc`, in
//!   [`pipewire_mouse_cursor_capturer`].
//! - `remoting/client/common/frame_consumer_wrapper.h` and `.cc`, in
//!   [`frame_consumer_wrapper`].
//!
//! ## Not ported
//!
//! - `remoting/host/linux/pipewire_capture_stream.h` and `.cc`: the
//!   `DefaultScreenCastStream` wrapper of the webrtc `SharedScreenCastStream`,
//!   which is not in any crate, and the default constructor without a stream.
//!   The rest is ported, with the `ScreenCastStream` trait as the seam.
//!   `GetWeakPtr()` is not ported, since Rust has no such pointer. Removing a
//!   cursor observer has no function of its own: dropping the subscription that
//!   `add_cursor_observer()` returns removes it.
//! - `IsRunningInHeadlessSystemdSession()` without arguments in
//!   [`systemd_utils`]: it calls the `sd_*` functions of libsystemd, which are
//!   not in any crate. The version with the three function pointers is ported.
//! - The subscriptions and weak pointers of [`pipewire_mouse_cursor_capturer`]:
//!   `AddObserver()` returns no subscription, the stream manager and the display
//!   callback are not connected, and `GetWeakPtr()` is not ported. Each of these
//!   needs a shared handle to the capturer, which the C++ gets from a `WeakPtr`.
//! - `FrameConsumerWrapper` does not implement `VideoRenderer`, see
//!   [`frame_consumer_wrapper`].
//!
//! ## Tests not ported
//!
//! - `remoting/host/linux/pipewire_capture_stream_unittest.cc`: every test is
//!   ported in `pipewire_capture_stream/tests.rs`, with the same inputs and
//!   expected values, against a mock `ScreenCastStream` in place of the
//!   `FakeCaptureStream` and gmock. The C++ `MockCallback` and `StrictMock`
//!   checks are approximated by recorded calls and by asserting the calls in
//!   order.
//!
//! ## Differences from the C++
//!
//! - [`terminal_process_monitor_linux`] reads `/proc` on the thread that runs
//!   the task queue, not on a thread pool, and the callback runs in the reply
//!   task.
//! - [`pipewire_mouse_cursor_capturer::PipewireMouseCursorCapturer::on_cursor_shape_changed`]
//!   and the other event methods take the stream as an argument. The
//!   `CursorObserver` trait of `remoting-host-s5` passes `&S`, but the cursor
//!   is taken with `capture_cursor(&mut self)`, so the event methods cannot be
//!   wired to it yet.
//! - The shared `webrtc::DesktopFrame`, `SharedDesktopFrame` and `MouseCursor`
//!   of [`pipewire_mouse_cursor_capturer`] are small local types, generic over
//!   the pixel type. They are not the webrtc classes.
//! - The multi-process tests of [`terminal_process_monitor_linux`] run `sh`
//!   with `read` and `sleep` children, instead of the `TerminalChildProcess`
//!   helper of the C++ test. A test thread's children are not listed under the
//!   process ID, so each shell is started as its own process.
//! - The X11 keysym values of [`keyboard_layout_monitor_utils`] are the numbers
//!   of `keysymdef.h`, typed in. They were not compared with the header, which
//!   is not in the source tree.
//!
//! ## Tests ported with a different setup
//!
//! - The `pipewire_mouse_cursor_capturer` tests call the event methods directly
//!   with a fake `CaptureStream`, since the observer wiring is not ported.
//! - `PipewireMouseCursorCapturerTest.SubscriptionDestroyed_NoLongerNotified` is
//!   ported as `removed_observer_is_not_notified`, with `remove_observer()` in
//!   place of dropping the subscription.
//! - `PipewireMouseCursorCapturerTest.CaptureStreamRemoved_Unsubscribe` is
//!   ported as `capture_stream_removed_unsubscribes`, which calls
//!   `on_pipewire_capture_stream_added()` and `on_pipewire_capture_stream_removed()`
//!   directly, in place of the stream manager.
//! - The `terminal_process_monitor_linux` tests run the polling on a
//!   `TaskQueue` with mock time. Their real child processes are waited for by
//!   a short bounded loop in real time.

pub mod frame_consumer_wrapper;
pub mod keyboard_layout_monitor_utils;
pub mod pin_validator;
pub mod pipewire_capture_stream;
pub mod pipewire_mouse_cursor_capturer;
pub mod systemd_utils;
pub mod terminal_process_monitor_linux;
