// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/guest_view/common/guest_view_constants.h` and
//! `guest_view_constants.cc`.

pub const ATTRIBUTE_AUTO_SIZE: &str = "autosize";
pub const ATTRIBUTE_MAX_HEIGHT: &str = "maxheight";
pub const ATTRIBUTE_MAX_WIDTH: &str = "maxwidth";
pub const ATTRIBUTE_MIN_HEIGHT: &str = "minheight";
pub const ATTRIBUTE_MIN_WIDTH: &str = "minwidth";
pub const ELEMENT_WIDTH: &str = "elementWidth";
pub const ELEMENT_HEIGHT: &str = "elementHeight";
pub const EVENT_RESIZE: &str = "guestViewInternal.onResize";
pub const CODE: &str = "code";
pub const IS_TOP_LEVEL: &str = "isTopLevel";
pub const NEW_WIDTH: &str = "newWidth";
pub const NEW_HEIGHT: &str = "newHeight";
pub const OLD_WIDTH: &str = "oldWidth";
pub const OLD_HEIGHT: &str = "oldHeight";
pub const REASON: &str = "reason";
pub const URL: &str = "url";
pub const USER_GESTURE: &str = "userGesture";
pub const PARAMETER_INSTANCE_ID: &str = "instanceId";
pub const GUEST_VIEW_MANAGER_KEY_NAME: &str = "guest_view_manager";
pub const INSTANCE_ID_NONE: i32 = 0;
pub const DEFAULT_WIDTH: i32 = 300;
pub const DEFAULT_HEIGHT: i32 = 300;
