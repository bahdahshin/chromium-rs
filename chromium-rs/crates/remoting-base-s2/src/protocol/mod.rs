// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `remoting/protocol` headers and sources of this slice: the
//! interfaces of the protocol (stubs, capturers, transports and sessions),
//! network settings and the coordinate conversions.

pub mod audio_sample_info;
pub mod audio_source;
pub mod capability_names;
pub mod client_stub;
pub mod clipboard_stub;
pub mod coordinate_conversion;
pub mod cursor_shape_stub;
pub mod desktop_capturer;
pub mod errors;
pub mod file_transfer_helpers;
pub mod host_stub;
pub mod ice_config_fetcher;
pub mod input_stub;
pub mod keyboard_layout_stub;
pub mod message_pipe;
pub mod microphone_stub;
pub mod mouse_cursor_monitor;
pub mod network_settings;
pub mod peer_connection_controls;
pub mod session;
pub mod transport;
