// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `ash/webui/personalization_app/proto/backdrop_wallpaper.proto`
//! that the wallpaper code uses: `backdrop::Image` and `backdrop::Attribution`.
//!
//! The generated `.pb.h` is not in any crate, so the entries are written from
//! the `.proto` file. Proto2 fields are `Option`s, as the C++ `has_*` accessors
//! report them.

/// `backdrop::Image::ImageType`. This is an open proto enum: a value that this
/// list does not name is kept as it is, as C++ keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ImageType(pub i32);

impl ImageType {
    pub const IMAGE_TYPE_UNKNOWN: ImageType = ImageType(0);
    pub const IMAGE_TYPE_LIGHT_MODE: ImageType = ImageType(1);
    pub const IMAGE_TYPE_DARK_MODE: ImageType = ImageType(2);
    pub const IMAGE_TYPE_PREVIEW_MODE: ImageType = ImageType(3);
    pub const IMAGE_TYPE_MORNING_MODE: ImageType = ImageType(4);
    pub const IMAGE_TYPE_LATE_AFTERNOON_MODE: ImageType = ImageType(5);
}

/// `backdrop::Attribution`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attribution {
    pub text: Option<String>,
}

/// `backdrop::Image`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub asset_id: Option<u64>,
    pub image_url: Option<String>,
    pub action_url: Option<String>,
    pub attribution: Vec<Attribution>,
    pub unit_id: Option<u64>,
    pub image_type: Option<ImageType>,
    pub description_content: Option<String>,
    pub description_title: Option<String>,
}
