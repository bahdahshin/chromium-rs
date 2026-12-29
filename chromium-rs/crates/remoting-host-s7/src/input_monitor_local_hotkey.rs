// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/input_monitor/local_hotkey_input_monitor.h`.
//!
//! `LocalHotkeyInputMonitor::Create` is declared here and defined in the
//! platform files, which are not in this slice, so it is not ported. Its
//! parameters need task runners and an input monitor that the port does not
//! have yet. Implementations of this trait catch the Ctrl-Alt-Esc shortcut,
//! and call their disconnect callback when it is pressed.

/// Monitors the local input for keyboard hotkeys.
pub trait LocalHotkeyInputMonitor {}
