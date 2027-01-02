// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/notifications/notification_resources.h`.
//!
//! The header is not in the index of any other crate, so the struct is here.
//! The C++ constructors and the copy constructor are the `Default` and
//! `Clone` of the struct. The bitmaps are `SkBitmap`, which is
//! [`third_party_api::skia::Bitmap`]; an empty bitmap is the `Default` value.

use third_party_api::skia::Bitmap;

/// `blink::NotificationResources`: the images of a notification.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotificationResources {
    /// Image for the notification. The bitmap may be empty if the developer did
    /// not provide an image, or fetching of the image failed.
    pub image: Bitmap,
    /// Main icon for the notification.
    pub notification_icon: Bitmap,
    /// Badge for the notification.
    pub badge: Bitmap,
    /// Icons for the actions. A bitmap may be empty if the developer did not
    /// provide an icon, or fetching of the icon failed.
    pub action_icons: Vec<Bitmap>,
}
