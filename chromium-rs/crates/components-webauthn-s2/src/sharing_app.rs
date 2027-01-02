// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sharing_message/sharing_app.{h,cc}`.

use ui_base_s1::image_model::VectorIcon;
use ui_gfx_s1::image::Image;

/// `SharingApp`: an external app that is shown in the sharing dialogs.
///
/// The name is UTF-16 in C++ (`std::u16string`), so it is kept as `u16` units.
/// The identifier is a `std::string`, so it is kept as bytes.
pub struct SharingApp {
    /// The vector icon of the app, if it has one. The icon is compared by
    /// reference, as the C++ pointer is.
    pub vector_icon: Option<&'static VectorIcon>,
    /// The image of the app.
    pub image: Image,
    /// The name of the app.
    pub name: Vec<u16>,
    /// The identifier of the app.
    pub identifier: Vec<u8>,
}

impl SharingApp {
    /// `SharingApp(vector_icon, image, name, identifier)`.
    pub fn new(
        vector_icon: Option<&'static VectorIcon>,
        image: Image,
        name: Vec<u16>,
        identifier: Vec<u8>,
    ) -> Self {
        Self {
            vector_icon,
            image,
            name,
            identifier,
        }
    }
}
