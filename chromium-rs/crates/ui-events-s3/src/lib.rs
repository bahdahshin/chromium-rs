// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ui/events`: the ash top row keys, the
//! event switches and ids, the event targeter, device helpers, the ozone evdev,
//! gamepad, keyboard and XKB code, and the Wayland event watcher.
//!
//! Covered C++ files:
//!
//! - `ui/events/ash/top_row_action_keys.h` and `.cc`: `top_row_action_keys`.
//! - `ui/events/event_switches.h` and `.cc`: `event_switches`.
//! - `ui/events/base_event_utils.h` and `.cc`: `base_event_utils`.
//! - `ui/events/devices/device_util_linux.h` and `.cc`: `device_util_linux`.
//! - `ui/events/devices/keyboard_device.h` and `.cc`: `keyboard_device`.
//! - `ui/events/devices/microphone_mute_switch_monitor.h` and `.cc`:
//!   `microphone_mute_switch_monitor`.
//! - `ui/events/event_target_iterator.h`: `event_target_iterator`.
//! - `ui/events/event_targeter.h` and `.cc`: `event_targeter`.
//! - `ui/events/gesture_detection/scale_gesture_listeners.h` and `.cc`:
//!   `scale_gesture_listeners`.
//! - `ui/events/ozone/device/device_event.h` and `.cc`: `device_event`.
//! - `ui/events/ozone/evdev/heatmap_palm_detector.h` and `.cc`:
//!   `heatmap_palm_detector`.
//! - `ui/events/ozone/evdev/microphone_mute_key_metrics.h` and `.cc`:
//!   `microphone_mute_key_metrics`.
//! - `ui/events/ozone/evdev/touch_evdev_types.h` and `.cc`: `touch_evdev_types`.
//! - `ui/events/ozone/gamepad/gamepad_event.h` and `.cc`: `gamepad_event`.
//! - `ui/events/ozone/keyboard/event_auto_repeat_handler.h` and `.cc`:
//!   `event_auto_repeat_handler`.
//! - `ui/events/ozone/layout/xkb/xkb_modifier_converter.h` and `.cc`:
//!   `xkb_modifier_converter`.
//! - `ui/events/platform/wayland/wayland_event_watcher.h` and `.cc`:
//!   `wayland_event_watcher`, with the threaded watcher
//!   `ThreadedWaylandEventWatcher` for `use_threaded_polling`.
//! - `ui/events/platform/wayland/wayland_event_watcher_glib.h` and `.cc`:
//!   `wayland_event_watcher_glib`.
//! - `ui/events/pointer_details.h` and `.cc`: `pointer_details`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `LOG` calls of `wayland_event_watcher.cc` are not written, except that
//!   the message of libwayland is kept for the error, as the C++ does. Crash
//!   keys are written with `components-crash-s1`.
//! - `WaylandEventWatcher::start_processing_events`, `stop_processing_events`
//!   and `wl_display_dispatch_pending_queue` panic when `use_threaded_polling`
//!   is on, because the display of that watcher is an `Rc`. The entry point
//!   `wayland_event_watcher_glib::create_wayland_event_watcher_for_mode` never
//!   makes that case: it returns `AnyWaylandEventWatcher`, whose threaded arm
//!   is `ThreadedWaylandEventWatcher`, which takes a display that is
//!   `Send + Sync`. The threaded branch of those three functions is that type's
//!   `start_processing_events`, `stop_processing_events` and
//!   `wl_display_dispatch_pending_queue`.
//! - The threaded watcher does not run a GLib main loop or a message pump on
//!   its thread. The thread polls the fd with the trait `FdReadiness`, which
//!   the caller supplies with `set_fd_readiness`, and then runs the steps of the
//!   GLib watch source (prepare, poll, check, dispatch) in the order of the C++
//!   code. The factory gives the threaded watcher `ThreadFdWatch`, which only
//!   accepts the fd and attaches no GLib source, so no main context is used. No
//!   std call polls a fd, so a real build needs a
//!   `poll(2)` binding of `FdReadiness`, which no crate in the tree provides.
//!
//! ## Tests not ported
//!
//! - `ui/events/ash/top_row_action_keys_unittest.cc`, `TopRowActionKeysTest.
//!   CheckHistogramEnum`: it reads the enum `KeyboardTopRowActionKeys` from
//!   `tools/metrics/histograms/enums.xml`, and that file is not in the source
//!   tree. The names and values of every entry are tested in
//!   `top_row_action_keys` instead, against the C++ list.
//!
//! The other test of the slice, `XkbModifierConverterTest.FromKeymap`, is
//! ported with a fake keymap. See "Differences from the C++".
//!
//! ## Differences from the C++
//!
//! - `ui::Event`, `ui::EventTarget` and `ui::EventSink` are in no crate.
//!   `event_targeter` is generic over the target and the event, and the sink is
//!   the trait `EventSink`.
//! - `ui::ScaleGestureDetector` is in no crate, so it is a marker trait in
//!   `scale_gesture_listeners`. The motion event is the marker trait of
//!   `ui-events-s1`.
//! - `ui::HeatmapPalmDetector` is a trait. `start`, `add_touch_record` and
//!   `remove_touch` take `&mut self`, and `is_palm` and `is_ready` take `&self`.
//!   The C++ base class registers itself in its constructor. Here the owner
//!   creates a `HeatmapPalmDetectorRegistration`, which holds a weak handle, and
//!   the registration is the live detector of the thread.
//! - `ui::EventAutoRepeatHandler` posts its timers to a `chromium_base` task
//!   queue, and uses the `Delegate` trait with `&self` methods. The delegate is
//!   an `Rc`.
//! - `ui::SetEventTickClockForTesting` keeps a share of the clock (`Rc`), not a
//!   pointer that the caller owns. The clock is per thread here, while the C++
//!   `g_tick_clock` is one for the whole process. The id counter of
//!   `base_event_utils` is per process, as in C++.
//!   `EventTimeForNow` reads the system time from the start of the process,
//!   because `chromium-base` has no system clock. The origin of the ticks
//!   differs from the C++ origin.
//! - `ui::MicrophoneMuteSwitchMonitor::Get()` returns a singleton of the thread,
//!   leaked on first use like a `base::NoDestructor`. Its observers are
//!   `chromium_base::observers::ObserverList` of `Rc`s.
//! - `MicrophoneMuteKeyMetrics` records into a `chromium_base::metrics::
//!   Histograms`, which stands in for the UMA functions.
//! - libwayland is the trait `WaylandDisplay`. `wl_log_set_handler_client`
//!   gives the handler a formatted message, not a `va_list`. The error text of
//!   `strerror` comes from the text of `std::io::Error`, without the error
//!   number. The GLib main loop is the trait `GlibMainContext`. The main loop
//!   calls the `watch_source_*` methods, in the order prepare, check and
//!   dispatch, and the GLib priority 190 is the one of the C++ code.
//! - The threaded watcher is a second type, `ThreadedWaylandEventWatcher`. The C++
//!   class has one type for both modes. `create_wayland_event_watcher_for_mode`
//!   returns one of the two, as `AnyWaylandEventWatcher`, and the single thread
//!   arm is the `Rc` display of `WaylandEventWatcherGlib`: an `Arc` display
//!   implements `WaylandDisplay`, so both arms take one `SharedWaylandDisplay`.
//!   Here the display and the watch state are
//!   shared with the watch thread, so the display must be `Send + Sync`, and the
//!   watch must be `Send`. The shutdown callback is not `Send`: it is kept per
//!   thread, by watcher key, and runs on the UI thread. Its methods that the watch
//!   thread calls take `&self`.
//! - The destructor `CHECK(!watching_)` of `WaylandEventWatcher` is not written.
//!   The Rust `Drop` stops a watch that is still running, on the calling
//!   thread, so `watching` is false after it. The threaded watcher has its own
//!   `Drop`.
//! - The `ui::KeyboardDevice` keeps the base `InputDevice` as the field
//!   `input_device`, and derefs to it.
//! - `PointerDetails::ToString()` is the `Display` trait. It writes the C++ stream
//!   format of floating point numbers, which is `%g` with six digits.
//! - `XkbModifierConverter` takes the modifiers of the keymap through the trait
//!   `XkbKeymap`, because libxkbcommon is not in the tree. The test
//!   `FromKeymap` uses a fake keymap with the modifier names in the bit order of
//!   the X protocol. That order was not compared with libxkbcommon, and the real
//!   keymap is not loaded. The names `XKB_MOD_NAME_*` are not compared with
//!   `xkbcommon-names.h`, which is not on this machine or in the tree.
//! - `KEY_MICMUTE` is 248. It was compared with `/usr/include/linux/
//!   input-event-codes.h` of the system, not with a header of the tree.
//! - `G_PRIORITY_DEFAULT_IDLE` is 200. It was compared with
//!   `/usr/include/glib-2.0/glib/gmain.h` of the system, not with the tree. The
//!   `G_IO_IN`, `G_IO_ERR` and `G_IO_HUP` values are those of the `POLLIN`,
//!   `POLLERR` and `POLLHUP` flags of `/usr/include/x86_64-linux-gnu/bits/poll.h`.
//!   The `GIOCondition` header is not on this machine.
//! - `EPIPE` (32), `EPROTO` (71) and `ECONNRESET` (104) are the values of the
//!   generic Linux errno headers (`asm-generic`), which are used on x86, Arm and
//!   RISC-V. Other architectures, such as PowerPC, MIPS, SPARC and Alpha, have
//!   other values, and were not compared.
//! - `XDG_CURRENT_DESKTOP` is checked against `base/nix/xdg_util.h` of the tree.
//! - The `#if` branches of Linux, ChromeOS and Ozone are all compiled, because
//!   this port is built for Linux. The Apple system key modifier is a constant,
//!   and the Linux one is used by `is_system_key_modifier`.

pub mod base_event_utils;
pub mod device_event;
pub mod device_util_linux;
pub mod event_auto_repeat_handler;
pub mod event_switches;
pub mod event_target_iterator;
pub mod event_targeter;
pub mod gamepad_event;
pub mod heatmap_palm_detector;
pub mod keyboard_device;
pub mod microphone_mute_key_metrics;
pub mod microphone_mute_switch_monitor;
pub mod pointer_details;
pub mod scale_gesture_listeners;
pub mod top_row_action_keys;
pub mod touch_evdev_types;
pub mod wayland_event_watcher;
pub mod wayland_event_watcher_glib;
pub mod xkb_modifier_converter;
