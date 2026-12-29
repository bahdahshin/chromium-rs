// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants of the remoting code. Ports `remoting/base/constants.{h,cc}`.

/// Namespace used for chromoting XMPP stanzas.
pub const CHROMOTING_XML_NAMESPACE: &str = "google:remoting";

/// Channel names.
pub const AUDIO_CHANNEL_NAME: &str = "audio";
pub const CONTROL_CHANNEL_NAME: &str = "control";
pub const EVENT_CHANNEL_NAME: &str = "event";
pub const VIDEO_CHANNEL_NAME: &str = "video";
pub const VIDEO_STATS_CHANNEL_NAME_PREFIX: &str = "video_stats:";

/// MIME type for the clipboard.
pub const MIME_TYPE_TEXT_UTF8: &str = "text/plain; charset=UTF-8";

/// The default DPI.
pub const DEFAULT_DPI: i32 = 96;

/// The video frame rate.
pub const TARGET_FRAME_RATE: i32 = 30;

/// Environment variable that names the session type (Linux).
pub const CHROME_REMOTE_DESKTOP_SESSION_ENV_VAR: &str = "CHROME_REMOTE_DESKTOP_SESSION";

/// MIME types claimed by Wayland and XWayland apps that put text on the
/// clipboard, in order of priority (Linux).
pub const TEXT_MIME_TYPES: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];
