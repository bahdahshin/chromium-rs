// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/guest_view/browser/slim_web_view/slim_web_view_constants.h`
//! and `.cc`. The C++ namespace `guest_view::slim_web_view` is this module.

pub const EVENT_CONTENT_LOAD: &str = "contentload";
pub const EVENT_EXIT: &str = "exit";
pub const EVENT_LOAD_ABORT: &str = "loadabort";
pub const EVENT_LOAD_COMMIT: &str = "loadcommit";
pub const EVENT_LOAD_START: &str = "loadstart";
pub const EVENT_LOAD_STOP: &str = "loadstop";
pub const EVENT_NEW_WINDOW: &str = "newwindow";
pub const EVENT_PERMISSION: &str = "permission";
pub const EVENT_SIZE_CHANGED: &str = "sizechanged";
pub const EVENT_UNRESPONSIVE: &str = "unresponsive";
pub const EVENT_ZOOM_CHANGE: &str = "zoomchange";
pub const INITIAL_HEIGHT: &str = "initialHeight";
pub const INITIAL_WIDTH: &str = "initialWidth";
pub const NEW_HEIGHT: &str = "newHeight";
pub const NEW_WIDTH: &str = "newWidth";
pub const NEW_ZOOM_FACTOR: &str = "newZoomFactor";
pub const OLD_HEIGHT: &str = "oldHeight";
pub const OLD_WIDTH: &str = "oldWidth";
pub const OLD_ZOOM_FACTOR: &str = "oldZoomFactor";
pub const PERMISSION: &str = "permission";
pub const PROCESS_ID: &str = "processId";
pub const REASON: &str = "reason";
pub const REQUEST_ID: &str = "requestId";
pub const REQUEST_INFO: &str = "requestInfo";
pub const TARGET_URL: &str = "targetUrl";
pub const USER_AGENT_OVERRIDE: &str = "userAgentOverride";
pub const WINDOW_OPEN_DISPOSITION: &str = "windowOpenDisposition";
