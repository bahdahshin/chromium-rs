// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/scheduler/public/icon_bundle.{h,cc}`.

use third_party_api::skia::Bitmap;

/// `notifications::IconBundle`: an icon bitmap and an Android resource id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconBundle {
    /// The icon bitmap.
    pub bitmap: Bitmap,
    /// Android resource id. Do not set it until `BeforeShowNotification`.
    /// Zero means no resource id.
    pub resource_id: i32,
}

impl IconBundle {
    /// `IconBundle(SkBitmap skbitmap)`.
    pub fn from_bitmap(bitmap: Bitmap) -> IconBundle {
        IconBundle {
            bitmap,
            resource_id: 0,
        }
    }

    /// `IconBundle(int resource_id)`.
    pub fn from_resource_id(resource_id: i32) -> IconBundle {
        IconBundle {
            bitmap: Bitmap::default(),
            resource_id,
        }
    }
}
