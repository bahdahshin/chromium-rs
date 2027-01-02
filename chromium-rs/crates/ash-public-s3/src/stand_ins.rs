// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-ins for types of other slices. The functions of this slice only
//! store these objects or pass them on, so the traits have no methods.

/// `ash::ScopedClipboardHistoryPause`, which pauses clipboard history while
/// it lives.
pub trait ScopedClipboardHistoryPause {}

/// `ash::ClipboardHistoryItem`, one item of the clipboard history.
pub trait ClipboardHistoryItem {}

/// `ash::ScopedToastPause`, which stops toasts from showing while it lives.
pub trait ScopedToastPause {}

/// `ash::ToastData`, the data of one toast.
pub trait ToastData {}

/// `ash::ProjectorClient`, the browser side of the projector controller.
pub trait ProjectorClient {}

/// `ash::ArcNotificationManagerBase`, which manages the ARC notifications.
pub trait ArcNotificationManagerBase {}
